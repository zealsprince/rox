use std::collections::HashSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use rox_library::rusqlite::Connection;
use rox_library::{embeddings, listens, medley, song, store};

use crate::engine::{reservoir, shuffle_head, shuffle_slice};

pub const BATCH: usize = 20;

/// One track of slack for the query, one for the gapless boundary already opened.
pub const FLOOR: usize = 2;

const BAND: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Off,

    #[default]
    Continue,
    Weighted,
}

/// Unknown words read as the default: a settings shard that won't parse is reset whole,
/// taking the volume and saved queue with it. By hand because `serde(other)` only covers tagged enums.
impl<'de> Deserialize<'de> for Mode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Mode, D::Error> {
        let raw = serde_json::Value::deserialize(deserializer)?;
        Ok(match raw.as_str() {
            Some("off") => Mode::Off,
            Some("weighted") => Mode::Weighted,
            _ => Mode::Continue,
        })
    }
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Mode::Off => "Off",
            Mode::Continue => "Continue",
            Mode::Weighted => "Weighted",
        }
    }

    pub const ALL: [Mode; 3] = [Mode::Off, Mode::Continue, Mode::Weighted];
}

#[derive(Clone, Default)]
pub enum Scope {
    #[default]
    Library,
    View(Arc<Vec<i64>>),
    Provided(Arc<dyn Provider + Sync>),
}

pub struct Seed {
    pub track: Option<i64>,
    pub scope: Scope,
    pub recent: Vec<i64>,
    pub count: usize,
    pub model: String,
}

impl Seed {
    fn seen(&self) -> HashSet<i64> {
        self.recent.iter().copied().collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    pub id: i64,
    pub group: Option<u64>,
}

impl Pick {
    fn ungrouped(id: i64) -> Pick {
        Pick { id, group: None }
    }
}

pub trait Provider: Send {
    fn next(&self, conn: &Connection, seed: &Seed) -> Vec<Pick>;

    fn saved(&self) -> Option<String> {
        None
    }

    fn before(&self, _conn: &Connection, _seed: &Seed) -> Option<Pick> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Browse,
    Random,
    Similar,
    Albums,
}

pub fn provider(mode: Mode, order: Order) -> Option<Box<dyn Provider>> {
    match (mode, order) {
        (Mode::Off, _) => None,
        (_, Order::Similar) => Some(Box::new(Radio)),
        (Mode::Continue, Order::Random) => Some(Box::new(Shuffled)),
        (Mode::Continue, Order::Albums) => Some(Box::new(Albums)),
        (Mode::Continue, Order::Browse) => Some(Box::new(Browse)),
        (Mode::Weighted, _) => Some(Box::new(Weighted)),
    }
}

pub fn draw(mode: Mode, order: Order, conn: &Connection, seed: &Seed) -> Vec<Pick> {
    if mode == Mode::Off {
        return Vec::new();
    }

    if let Scope::Provided(provided) = &seed.scope {
        return provided.next(conn, seed);
    }

    provider(mode, order)
        .map(|provider| provider.next(conn, seed))
        .unwrap_or_default()
}

/// `picks` with every medley one of them is in whole, less what the session already holds. One
/// drawn from a list brings only what that list has.
pub fn keep_medleys(conn: &Connection, seed: &Seed, picks: &[Pick]) -> Vec<Pick> {
    let seen = seed.seen();
    let view: HashSet<i64> = match &seed.scope {
        Scope::View(order) => order.iter().copied().collect(),
        _ => HashSet::new(),
    };
    let drawn: Vec<i64> = picks.iter().map(|pick| pick.id).collect();

    medley::fill(conn, &drawn, |id, member| {
        // A library that's been through once goes round again.
        let unheard = seen.contains(&id) || !seen.contains(&member);
        unheard && (!view.contains(&id) || view.contains(&member))
    })
    .into_iter()
    .map(Pick::ungrouped)
    .collect()
}

pub fn draw_before(mode: Mode, order: Order, conn: &Connection, seed: &Seed) -> Option<Pick> {
    if mode == Mode::Off {
        return None;
    }

    if let Scope::Provided(provided) = &seed.scope {
        return provided.before(conn, seed);
    }

    provider(mode, order)?.before(conn, seed)
}

fn rewind(order: &[i64], head: i64, seen: &HashSet<i64>) -> Option<i64> {
    let at = order.iter().position(|&id| id == head)?;
    order[..at]
        .iter()
        .rev()
        .copied()
        .find(|id| !seen.contains(id))
}

fn resume(order: &[i64], seen: &HashSet<i64>, count: usize) -> Vec<i64> {
    let from = order
        .iter()
        .rposition(|id| seen.contains(id))
        .map(|at| at + 1)
        .unwrap_or(0);
    order[from.min(order.len())..]
        .iter()
        .copied()
        .filter(|id| !seen.contains(id))
        .take(count)
        .collect()
}

struct Browse;

impl Provider for Browse {
    fn next(&self, conn: &Connection, seed: &Seed) -> Vec<Pick> {
        let seen = seed.seen();
        let mut out = Vec::new();
        if let Scope::View(order) = &seed.scope {
            out.extend(resume(order, &seen, seed.count));
        }
        if out.len() >= seed.count {
            return out.into_iter().map(Pick::ungrouped).collect();
        }
        let Ok(all) = store::all_ids(conn) else {
            return out.into_iter().map(Pick::ungrouped).collect();
        };

        let mut seen = seen;
        seen.extend(out.iter().copied());
        out.extend(resume(&all, &seen, seed.count - out.len()));

        if out.is_empty() {
            out.extend(all.into_iter().take(seed.count));
        }
        out.into_iter().map(Pick::ungrouped).collect()
    }

    /// It never goes round: at the very first track Previous restarts it.
    fn before(&self, conn: &Connection, seed: &Seed) -> Option<Pick> {
        let head = seed.track?;
        let seen = seed.seen();
        if let Scope::View(order) = &seed.scope
            && let Some(id) = rewind(order, head, &seen)
        {
            return Some(Pick::ungrouped(id));
        }

        let all = store::all_ids(conn).ok()?;
        rewind(&all, head, &seen).map(Pick::ungrouped)
    }
}

struct Shuffled;

impl Provider for Shuffled {
    fn next(&self, conn: &Connection, seed: &Seed) -> Vec<Pick> {
        let mut seen = seed.seen();
        let mut out = Vec::new();
        if let Scope::View(order) = &seed.scope {
            out = reservoir(
                order.iter().copied().filter(|id| !seen.contains(id)),
                seed.count,
            );
        }
        if out.len() >= seed.count {
            return out.into_iter().map(Pick::ungrouped).collect();
        }
        let Ok(all) = store::all_ids(conn) else {
            return out.into_iter().map(Pick::ungrouped).collect();
        };
        seen.extend(out.iter().copied());
        out.extend(reservoir(
            all.iter().copied().filter(|id| !seen.contains(id)),
            seed.count - out.len(),
        ));

        if out.is_empty() {
            out = reservoir(all, seed.count);
        }
        out.into_iter().map(Pick::ungrouped).collect()
    }
}

struct Albums;

impl Provider for Albums {
    fn next(&self, conn: &Connection, seed: &Seed) -> Vec<Pick> {
        let Ok(runs) = store::album_runs(conn) else {
            return Vec::new();
        };
        let seen = seed.seen();
        let unheard = |keep: &dyn Fn(i64) -> bool| -> Vec<Vec<i64>> {
            runs.iter()
                .map(|run| {
                    run.iter()
                        .copied()
                        .filter(|id| !seen.contains(id) && keep(*id))
                        .collect::<Vec<i64>>()
                })
                .filter(|run| !run.is_empty())
                .collect()
        };

        let mut out = Vec::new();
        if let Scope::View(order) = &seed.scope {
            let view: HashSet<i64> = order.iter().copied().collect();
            out = whole_albums(unheard(&|id| view.contains(&id)), seed.count);
        }
        if out.is_empty() {
            out = whole_albums(unheard(&|_| true), seed.count);
        }

        if out.is_empty() {
            out = whole_albums(runs, seed.count);
        }

        out.into_iter().map(Pick::ungrouped).collect()
    }
}

fn whole_albums(mut albums: Vec<Vec<i64>>, count: usize) -> Vec<i64> {
    shuffle_slice(&mut albums);

    let mut out = Vec::new();
    for album in albums {
        if out.len() >= count {
            break;
        }
        out.extend(album);
    }
    out
}

struct Weighted;

impl Provider for Weighted {
    fn next(&self, conn: &Connection, seed: &Seed) -> Vec<Pick> {
        weighted_ids(conn, &seed.seen(), seed.count)
            .into_iter()
            .map(Pick::ungrouped)
            .collect()
    }
}

fn weighted_ids(conn: &Connection, seen: &HashSet<i64>, count: usize) -> Vec<i64> {
    let Ok(all) = store::all_ids(conn) else {
        return Vec::new();
    };
    let mut counts = listens::counts(conn).unwrap_or_default();
    let mut last = listens::last_played(conn).unwrap_or_default();

    let _ = rox_library::links::fold_counts(conn, &mut counts);
    let _ = rox_library::links::fold_last_played(conn, &mut last);
    let mut pool: Vec<i64> = all
        .iter()
        .copied()
        .filter(|id| !seen.contains(id))
        .collect();

    if pool.is_empty() {
        pool = all;
    }
    let mut fresh: Vec<i64> = Vec::new();
    let mut played: Vec<i64> = Vec::new();
    for id in pool {
        if last.contains_key(&id) {
            played.push(id);
        } else {
            fresh.push(id);
        }
    }

    shuffle_slice(&mut fresh);

    played.sort_by_key(|id| {
        (
            last.get(id).copied().unwrap_or(0),
            counts.get(id).copied().unwrap_or(0),
        )
    });
    fresh.truncate(count.max(1) * BAND);
    let mut out = fresh;
    if out.len() < count {
        let want = (count - out.len()) * BAND;
        let mut rest: Vec<i64> = played.into_iter().take(want.max(1)).collect();
        shuffle_slice(&mut rest);
        out.extend(rest);
    }
    out.truncate(count);
    out
}

struct Radio;

impl Provider for Radio {
    fn next(&self, conn: &Connection, seed: &Seed) -> Vec<Pick> {
        let seen = seed.seen();
        let mut out = radio_ids(conn, seed, &seen);
        if out.len() < seed.count {
            let mut seen = seen;
            seen.extend(out.iter().copied());
            out.extend(weighted_ids(conn, &seen, seed.count - out.len()));
        }
        out.into_iter().map(Pick::ungrouped).collect()
    }
}

const LOOKAHEAD: usize = 8;

fn radio_ids(conn: &Connection, seed: &Seed, seen: &HashSet<i64>) -> Vec<i64> {
    let Some(track) = seed.track else {
        return Vec::new();
    };
    let Ok(mut scored) = embeddings::ranked(conn, track, &seed.model) else {
        return Vec::new();
    };

    scored.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut ids: Vec<i64> = scored
        .into_iter()
        .map(|(id, _)| id)
        .filter(|id| !seen.contains(id))
        .collect();
    let band = seed.count * BAND;
    let mut band_ids = one_per_song(conn, seed, &ids[..ids.len().min(band * LOOKAHEAD)], band);

    if band_ids.is_empty() {
        ids.truncate(band);
        band_ids = ids;
    }
    shuffle_head(&mut band_ids, band);
    band_ids.truncate(seed.count);
    band_ids
}

fn one_per_song(conn: &Connection, seed: &Seed, candidates: &[i64], want: usize) -> Vec<i64> {
    let mut lookup: Vec<i64> = candidates.to_vec();
    // The seed can be a track the session never played, picked for its neighbours.
    let held = || seed.recent.iter().copied().chain(seed.track);
    lookup.extend(held());
    let Ok(keys) = song::keys_for(conn, &lookup) else {
        return candidates.to_vec();
    };
    let blocked = song::keys_of(&keys, held());
    song::distinct(candidates, &keys, &blocked, want)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "test-vectors-1";

    const OTHER_MODEL: &str = "test-vectors-2";

    fn library(n: usize) -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        listens::init_schema(&conn).unwrap();
        embeddings::init_schema(&conn).unwrap();
        for i in 0..n {
            conn.execute(
                "INSERT INTO tracks (path, title, artist, album, album_artist, genre, year,
                    track_no, disc_no, duration_ms, size, mtime)
                 VALUES (?1, ?2, 'A', ?3, 'A', 'g', 0, 1, 1, 200000, 0, 0)",
                rox_library::rusqlite::params![
                    format!("/m/{i:03}.flac"),
                    format!("t{i:03}"),
                    format!("al{i:03}"),
                ],
            )
            .unwrap();
        }
        conn
    }

    fn ids(conn: &Connection) -> Vec<i64> {
        store::all_ids(conn).unwrap()
    }

    fn seed(scope: Scope, recent: Vec<i64>, count: usize) -> Seed {
        Seed {
            track: recent.last().copied(),
            scope,
            recent,
            count,
            model: MODEL.to_string(),
        }
    }

    fn picked(picks: Vec<Pick>) -> Vec<i64> {
        picks.into_iter().map(|p| p.id).collect()
    }

    #[test]
    fn browse_resumes_the_view_below_the_window_that_played() {
        let conn = library(10);
        let all = ids(&conn);
        let view = Arc::new(all.clone());
        let played = all[2..6].to_vec();
        let batch = Browse.next(&conn, &seed(Scope::View(view), played, 3));
        assert_eq!(picked(batch), all[6..9].to_vec());
    }

    /// Under Group By Composer a track shows under each composer, and the library hands the
    /// scope over with each track at its first place. So a track started under its second
    /// composer resumes beside its first one.
    #[test]
    fn browse_resumes_a_repeated_track_from_its_first_place() {
        let conn = library(10);
        let all = ids(&conn);
        let (a, shared, c, d, e) = (all[0], all[1], all[2], all[3], all[4]);
        let shown = [a, shared, c, d, shared, e];
        let mut seen = HashSet::new();
        let scope: Vec<i64> = shown.into_iter().filter(|id| seen.insert(*id)).collect();
        assert_eq!(scope, [a, shared, c, d, e]);

        let batch = Browse.next(&conn, &seed(Scope::View(Arc::new(scope)), vec![shared], 2));
        assert_eq!(
            picked(batch),
            [c, d],
            "not e, its neighbour under the second composer"
        );
    }

    #[test]
    fn browse_widens_past_a_view_it_has_finished() {
        let conn = library(10);
        let all = ids(&conn);
        let view = Arc::new(all[..4].to_vec());
        let batch = Browse.next(&conn, &seed(Scope::View(view), all[..4].to_vec(), 3));
        assert_eq!(picked(batch), all[4..7].to_vec());
    }

    #[test]
    fn browse_with_no_view_walks_the_library() {
        let conn = library(6);
        let all = ids(&conn);
        let batch = Browse.next(&conn, &seed(Scope::Library, vec![all[1]], 2));
        assert_eq!(picked(batch), all[2..4].to_vec());
    }

    #[test]
    fn browse_goes_round_again_once_the_library_is_exhausted() {
        let conn = library(3);
        let all = ids(&conn);
        let batch = Browse.next(&conn, &seed(Scope::Library, all.clone(), 2));
        assert_eq!(picked(batch), all[..2].to_vec());
    }

    #[test]
    fn browse_on_an_empty_library_returns_nothing() {
        let conn = library(0);
        assert!(
            Browse
                .next(&conn, &seed(Scope::Library, Vec::new(), 5))
                .is_empty()
        );
    }

    #[test]
    fn weighted_draws_the_unheard_before_the_heard() {
        let conn = library(8);
        let all = ids(&conn);
        for id in &all[..6] {
            conn.execute(
                "INSERT INTO listens (track_id, played_at, title, artist, album, genre, path)
                 VALUES (?1, 1000, 't', 'A', 'al', 'g', '/m/x.flac')",
                rox_library::rusqlite::params![id],
            )
            .unwrap();
        }
        let batch = picked(Weighted.next(&conn, &seed(Scope::Library, Vec::new(), 2)));
        assert_eq!(batch.len(), 2);
        for id in batch {
            assert!(all[6..].contains(&id), "a played track jumped the queue");
        }
    }

    #[test]
    fn weighted_with_no_history_still_fills_a_batch() {
        let conn = library(12);
        let batch = picked(Weighted.next(&conn, &seed(Scope::Library, Vec::new(), 5)));
        assert_eq!(batch.len(), 5);
        let unique: HashSet<i64> = batch.iter().copied().collect();
        assert_eq!(unique.len(), 5, "a batch never repeats a track");
    }

    #[test]
    fn weighted_skips_what_the_session_already_holds() {
        let conn = library(6);
        let all = ids(&conn);
        let held = all[..4].to_vec();
        let batch = picked(Weighted.next(&conn, &seed(Scope::Library, held.clone(), 2)));
        for id in batch {
            assert!(!held.contains(&id), "the session's own tracks came back");
        }
    }

    #[test]
    fn radio_falls_through_to_the_weighted_draw_unanalyzed() {
        let conn = library(8);
        let all = ids(&conn);
        let batch = picked(Radio.next(&conn, &seed(Scope::Library, vec![all[0]], 3)));
        assert_eq!(batch.len(), 3);
        assert!(!batch.contains(&all[0]));
    }

    #[test]
    fn radio_picks_out_of_the_band_nearest_the_seed() {
        const N: usize = 40;
        let conn = library(N);
        let all = ids(&conn);

        for (step, id) in all.iter().enumerate() {
            let angle = step as f32 / N as f32 * std::f32::consts::TAU;
            embeddings::upsert(&conn, *id, MODEL, &[angle.cos(), angle.sin()]).unwrap();

            let angle = (step * 7 % N) as f32 / N as f32 * std::f32::consts::TAU;
            embeddings::upsert(&conn, *id, OTHER_MODEL, &[angle.cos(), angle.sin()]).unwrap();
        }
        let count = 2;
        let batch = picked(Radio.next(&conn, &seed(Scope::Library, vec![all[0]], count)));
        assert_eq!(batch.len(), count);
        assert!(
            !batch.contains(&all[0]),
            "the seed came back as its own neighbour"
        );
        let band = count * BAND;
        let near: HashSet<i64> = all[1..=band / 2]
            .iter()
            .chain(&all[N - band / 2..])
            .copied()
            .collect();
        for id in batch {
            assert!(near.contains(&id), "a pick came from outside the band");
        }
    }

    #[test]
    fn radio_passes_over_the_nearest_track_at_the_wrong_tempo() {
        const N: usize = 40;
        let conn = library(N);
        let all = ids(&conn);
        for (step, id) in all.iter().enumerate() {
            let angle = step as f32 / N as f32 * std::f32::consts::TAU;
            embeddings::upsert(&conn, *id, MODEL, &[angle.cos(), angle.sin()]).unwrap();
        }
        let bpm = |id: i64, bpm: f32| {
            conn.execute(
                "UPDATE tracks SET bpm = ?2 WHERE id = ?1",
                rox_library::rusqlite::params![id, bpm],
            )
            .unwrap();
        };
        bpm(all[0], 140.0);
        bpm(all[1], 198.0);
        bpm(all[N - 1], 198.0);

        for id in [all[2], all[3], all[N - 2], all[N - 3]] {
            bpm(id, 140.0);
        }

        let nearest = [all[1], all[N - 1]];
        let compatible: HashSet<i64> = [all[2], all[3], all[N - 2], all[N - 3]]
            .into_iter()
            .collect();
        for _ in 0..8 {
            let batch = picked(Radio.next(&conn, &seed(Scope::Library, vec![all[0]], 1)));
            assert_eq!(batch.len(), 1);
            assert!(
                !nearest.contains(&batch[0]),
                "the draw took the nearest track despite its tempo"
            );
            assert!(
                compatible.contains(&batch[0]),
                "the draw wandered past the tracks that share the tempo"
            );
        }
    }

    #[test]
    fn radio_takes_one_copy_of_a_song_the_library_holds_many_times() {
        const N: usize = 40;
        const COPIES: usize = 12;
        let conn = library(N);
        let all = ids(&conn);
        let versions = [
            "Barracuda",
            "Barracuda (Live)",
            "Barracuda (Live In Japan)",
            "Barracuda - Live",
            "Barracuda [2010 Remaster]",
        ];
        for (step, id) in all.iter().enumerate().take(COPIES) {
            conn.execute(
                "UPDATE tracks SET artist = 'Heart', title = ?2 WHERE id = ?1",
                rox_library::rusqlite::params![id, versions[step % versions.len()]],
            )
            .unwrap();
        }
        for (step, id) in all.iter().enumerate() {
            let vec = match step < COPIES {
                true => [1.0, step as f32 / 1000.0],
                false => {
                    let angle = step as f32 / N as f32 * std::f32::consts::TAU;
                    [angle.cos(), angle.sin()]
                }
            };
            embeddings::upsert(&conn, *id, MODEL, &vec).unwrap();
        }
        let count = 6;
        let batch = picked(Radio.next(&conn, &seed(Scope::Library, vec![all[0]], count)));
        assert_eq!(batch.len(), count);
        let copies = batch.iter().filter(|id| all[..COPIES].contains(id)).count();
        assert_eq!(copies, 0, "the draw came back with the seed's own song");
    }

    #[test]
    fn radio_seeded_on_one_track_stays_near_it_batch_after_batch() {
        const N: usize = 120;
        const COUNT: usize = 5;
        let conn = library(N);
        let all = ids(&conn);
        for (step, id) in all.iter().enumerate() {
            let angle = step as f32 / N as f32 * std::f32::consts::TAU;
            embeddings::upsert(&conn, *id, MODEL, &[angle.cos(), angle.sin()]).unwrap();
        }

        let mut played = vec![all[0]];
        for _ in 0..4 {
            let mut asked = seed(Scope::Library, played.clone(), COUNT);
            asked.track = Some(all[0]);

            let batch = picked(Radio.next(&conn, &asked));
            assert_eq!(batch.len(), COUNT);
            for id in batch {
                assert!(!played.contains(&id), "the station repeated a track");
                played.push(id);
            }
        }

        // Every draw is from the nearest COUNT * BAND left over, on both sides of the seed.
        let reach = (COUNT * BAND + 3 * COUNT).div_ceil(2) + 1;
        for id in &played {
            let step = all.iter().position(|a| a == id).unwrap();
            assert!(step.min(N - step) <= reach, "drew {step} steps out");
        }
    }

    #[test]
    fn radio_passes_over_other_takes_of_a_seed_it_never_played() {
        const N: usize = 40;
        let conn = library(N);
        let all = ids(&conn);
        for (step, id) in all.iter().enumerate() {
            let angle = step as f32 / N as f32 * std::f32::consts::TAU;
            embeddings::upsert(&conn, *id, MODEL, &[angle.cos(), angle.sin()]).unwrap();
        }
        for (id, title) in [(all[0], "Barracuda"), (all[1], "Barracuda (Live)")] {
            conn.execute(
                "UPDATE tracks SET artist = 'Heart', title = ?2 WHERE id = ?1",
                rox_library::rusqlite::params![id, title],
            )
            .unwrap();
        }

        let mut asked = seed(Scope::Library, vec![all[5]], 6);
        asked.track = Some(all[0]);
        for _ in 0..16 {
            let batch = picked(Radio.next(&conn, &asked));
            assert!(!batch.contains(&all[0]) && !batch.contains(&all[1]));
        }
    }

    #[test]
    fn radio_plays_a_library_of_one_song_rather_than_falling_silent() {
        let conn = library(6);
        let all = ids(&conn);
        for id in &all {
            conn.execute(
                "UPDATE tracks SET artist = 'Heart', title = 'Barracuda' WHERE id = ?1",
                rox_library::rusqlite::params![id],
            )
            .unwrap();
            embeddings::upsert(&conn, *id, MODEL, &[1.0, 0.0]).unwrap();
        }
        let batch = picked(Radio.next(&conn, &seed(Scope::Library, vec![all[0]], 3)));
        assert_eq!(batch.len(), 3);
        assert!(!batch.contains(&all[0]));
    }

    #[test]
    fn a_mode_the_build_doesnt_know_reads_as_the_default() {
        for mode in Mode::ALL {
            let wire = serde_json::to_value(mode).unwrap();
            assert_eq!(serde_json::from_value::<Mode>(wire).unwrap(), mode);
        }
        for junk in [r#""shoutcast""#, "17", "null", "{}"] {
            assert_eq!(
                serde_json::from_str::<Mode>(junk).unwrap(),
                Mode::default(),
                "{junk} should have degraded rather than failed"
            );
        }
    }

    #[test]
    fn similar_order_takes_the_draw_rather_than_a_mode_of_its_own() {
        assert_eq!(
            serde_json::from_str::<Mode>(r#""radio""#).unwrap(),
            Mode::default()
        );
        assert!(provider(Mode::Off, Order::Similar).is_none());

        let conn = library(10);
        let all = ids(&conn);
        let view = Arc::new(all.clone());
        let played = all[2..6].to_vec();
        let ordered = provider(Mode::Continue, Order::Browse)
            .expect("continuation is on")
            .next(&conn, &seed(Scope::View(view.clone()), played.clone(), 3));
        assert_eq!(picked(ordered), all[6..9].to_vec(), "the browse resume");
        let by_sound = provider(Mode::Continue, Order::Similar)
            .expect("continuation is on")
            .next(&conn, &seed(Scope::View(view), played.clone(), 3));
        for id in picked(by_sound) {
            assert!(!played.contains(&id), "radio replayed the session");
        }
    }

    struct Fixed(Vec<i64>);

    impl Provider for Fixed {
        fn next(&self, _: &Connection, _: &Seed) -> Vec<Pick> {
            self.0.iter().copied().map(Pick::ungrouped).collect()
        }
    }

    #[test]
    fn a_provided_scope_takes_the_draw_but_off_still_ends_it() {
        let conn = library(6);
        let provided = Scope::Provided(Arc::new(Fixed(vec![900, 901])));

        for order in [Order::Browse, Order::Random, Order::Similar, Order::Albums] {
            let batch = draw(
                Mode::Continue,
                order,
                &conn,
                &seed(provided.clone(), Vec::new(), 3),
            );
            assert_eq!(picked(batch), vec![900, 901], "{order:?}");
        }

        let off = draw(
            Mode::Off,
            Order::Browse,
            &conn,
            &seed(provided, Vec::new(), 3),
        );
        assert!(off.is_empty());

        let plain = draw(
            Mode::Continue,
            Order::Browse,
            &conn,
            &seed(Scope::Library, Vec::new(), 3),
        );
        assert_eq!(plain.len(), 3, "without one, the mode's provider draws");
    }

    fn album_library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        listens::init_schema(&conn).unwrap();
        embeddings::init_schema(&conn).unwrap();
        for album in 0..4 {
            for track in 1..=3 {
                conn.execute(
                    "INSERT INTO tracks (path, title, artist, album, album_artist, genre, year,
                        track_no, disc_no, duration_ms, size, mtime)
                     VALUES (?1, ?2, 'A', ?3, 'A', 'g', 0, ?4, 1, 200000, 0, 0)",
                    rox_library::rusqlite::params![
                        format!("/m/{album}/{track}.flac"),
                        format!("t{track}"),
                        format!("al{album}"),
                        track,
                    ],
                )
                .unwrap();
            }
        }
        conn
    }

    #[test]
    fn album_shuffle_draws_whole_albums_in_track_order() {
        let conn = album_library();
        let all = ids(&conn);
        let albums: Vec<&[i64]> = all.chunks(3).collect();
        let draw = provider(Mode::Continue, Order::Albums).expect("continuation is on");

        let mut played = albums[0].to_vec();
        played.push(albums[1][0]);
        let batch = picked(draw.next(&conn, &seed(Scope::Library, played.clone(), 4)));

        assert!(batch.len() >= 4, "albums are taken whole, past the count");
        for id in &batch {
            assert!(!played.contains(id), "replayed the session");
        }

        for album in &albums[1..] {
            let unheard: Vec<i64> = album
                .iter()
                .copied()
                .filter(|id| !played.contains(id))
                .collect();
            let drawn: Vec<i64> = batch
                .iter()
                .copied()
                .filter(|id| album.contains(id))
                .collect();
            assert!(
                drawn.is_empty() || drawn == unheard,
                "{drawn:?} of {unheard:?}"
            );
        }
        let starts: Vec<usize> = batch
            .iter()
            .map(|id| all.iter().position(|a| a == id).unwrap() / 3)
            .collect();
        let mut runs = starts.clone();
        runs.dedup();
        let distinct: HashSet<usize> = starts.into_iter().collect();
        assert_eq!(
            runs.len(),
            distinct.len(),
            "an album's tracks stay together"
        );
    }

    #[test]
    fn album_shuffle_stays_in_the_view_until_it_is_spent() {
        let conn = album_library();
        let all = ids(&conn);
        let view = Arc::new(all[..6].to_vec());
        let draw = provider(Mode::Continue, Order::Albums).expect("continuation is on");

        let batch = picked(draw.next(
            &conn,
            &seed(Scope::View(view.clone()), all[..3].to_vec(), 2),
        ));
        assert_eq!(batch, all[3..6].to_vec(), "the view's one unheard album");

        let widened = picked(draw.next(&conn, &seed(Scope::View(view), all[..6].to_vec(), 2)));
        assert_eq!(widened.len(), 3);
        assert!(
            widened.iter().all(|id| all[6..].contains(id)),
            "then the library"
        );

        let again = picked(draw.next(&conn, &seed(Scope::Library, all.clone(), 2)));
        assert_eq!(again.len(), 3, "everything heard goes round again");
    }

    #[test]
    fn random_shuffle_draws_from_everything_unheard() {
        let conn = library(12);
        let all = ids(&conn);
        let view = Arc::new(all[..6].to_vec());
        let played = all[..4].to_vec();
        let shuffled = provider(Mode::Continue, Order::Random).expect("continuation is on");
        let batch =
            picked(shuffled.next(&conn, &seed(Scope::View(view.clone()), played.clone(), 5)));
        assert_eq!(batch.len(), 5);
        assert!(
            batch.contains(&all[4]) && batch.contains(&all[5]),
            "the view's remainder"
        );
        for id in &batch {
            assert!(!played.contains(id), "replayed the session");
        }
        let distinct: HashSet<i64> = batch.iter().copied().collect();
        assert_eq!(distinct.len(), batch.len(), "a pick came back twice");

        let mut landed: HashSet<i64> = HashSet::new();
        for _ in 0..64 {
            landed.extend(picked(
                shuffled.next(&conn, &seed(Scope::View(view.clone()), played.clone(), 1)),
            ));
        }
        assert_eq!(landed, [all[4], all[5]].into_iter().collect());
        let again = picked(shuffled.next(&conn, &seed(Scope::Library, all.clone(), 3)));
        assert_eq!(again.len(), 3);
    }

    fn front(scope: Scope, head: Option<i64>, held: Vec<i64>) -> Seed {
        Seed {
            track: head,
            scope,
            recent: held,
            count: 1,
            model: MODEL.to_string(),
        }
    }

    fn before(conn: &Connection, seed: &Seed) -> Option<i64> {
        draw_before(Mode::Continue, Order::Browse, conn, seed).map(|pick| pick.id)
    }

    #[test]
    fn previous_walks_back_up_the_view_from_the_middle_to_its_first_track() {
        let conn = library(10);
        let all = ids(&conn);
        let view = Scope::View(Arc::new(all.clone()));

        let mut held = all[5..].to_vec();
        let mut head = all[5];
        let mut walked = Vec::new();
        while let Some(id) = before(&conn, &front(view.clone(), Some(head), held.clone())) {
            walked.push(id);
            held.push(id);
            head = id;
        }

        let expected: Vec<i64> = all[..5].iter().rev().copied().collect();
        assert_eq!(walked, expected, "back one track a press, to the first");
    }

    #[test]
    fn at_the_start_of_the_view_previous_widens_into_the_library() {
        let conn = album_library();
        let all = ids(&conn);

        let second_album = Scope::View(Arc::new(all[3..6].to_vec()));
        let seed = front(second_album, Some(all[3]), all[3..6].to_vec());
        assert_eq!(before(&conn, &seed), Some(all[2]), "the album before it");

        let one_row = Scope::View(Arc::new(vec![all[4]]));
        let seed = front(one_row, Some(all[4]), vec![all[4]]);
        assert_eq!(before(&conn, &seed), Some(all[3]), "the track before it");

        let everything = Scope::View(Arc::new(all.clone()));
        let seed = front(everything, Some(all[0]), vec![all[0]]);
        assert_eq!(before(&conn, &seed), None, "the very first track");
    }

    #[test]
    fn with_no_view_previous_walks_the_library_order() {
        let conn = library(6);
        let all = ids(&conn);
        let seed = front(Scope::Library, Some(all[3]), all[3..].to_vec());
        assert_eq!(before(&conn, &seed), Some(all[2]));
    }

    #[test]
    fn previous_passes_over_a_track_the_queue_already_holds() {
        let conn = library(8);
        let all = ids(&conn);
        let view = Scope::View(Arc::new(all.clone()));
        let held = vec![all[5], all[6], all[4]];
        let seed = front(view, Some(all[5]), held);
        assert_eq!(before(&conn, &seed), Some(all[3]));
    }

    #[test]
    fn only_the_browse_order_fills_backward() {
        let conn = library(8);
        let all = ids(&conn);
        let view = Scope::View(Arc::new(all.clone()));
        let seed = front(view.clone(), Some(all[4]), vec![all[4]]);

        for order in [Order::Browse, Order::Random, Order::Similar, Order::Albums] {
            assert_eq!(
                draw_before(Mode::Off, order, &conn, &seed),
                None,
                "{order:?}"
            );
            assert_eq!(
                draw_before(Mode::Weighted, order, &conn, &seed),
                None,
                "{order:?}"
            );
        }
        for order in [Order::Random, Order::Similar, Order::Albums] {
            assert_eq!(
                draw_before(Mode::Continue, order, &conn, &seed),
                None,
                "{order:?}"
            );
        }

        let provided = Scope::Provided(Arc::new(Fixed(vec![900])));
        let station = front(provided, Some(all[4]), vec![all[4]]);
        assert_eq!(before(&conn, &station), None, "a station");

        let unknown = front(view, None, Vec::new());
        assert_eq!(before(&conn, &unknown), None, "no library id");

        assert_eq!(
            before(&conn, &seed),
            Some(all[3]),
            "Continue in browse order"
        );
    }

    #[test]
    fn resume_walks_from_the_last_seen_position() {
        let order = vec![1, 2, 3, 4, 5];
        let none = HashSet::new();
        assert_eq!(resume(&order, &none, 2), vec![1, 2]);
        let mid: HashSet<i64> = [2, 3].into_iter().collect();
        assert_eq!(resume(&order, &mid, 9), vec![4, 5]);
        let last: HashSet<i64> = [5].into_iter().collect();
        assert!(resume(&order, &last, 3).is_empty());

        let gappy: HashSet<i64> = [1, 4].into_iter().collect();
        assert_eq!(resume(&order, &gappy, 9), vec![5]);
    }

    #[test]
    fn a_drawn_track_brings_its_medley_from_where_it_was_drawn() {
        let conn = library(8);
        conn.execute_batch(
            "UPDATE tracks SET album = 'x', grouping = 'g', track_no = id WHERE id IN (3, 4, 5, 6)",
        )
        .unwrap();
        let all = ids(&conn);
        assert_eq!(all.len(), 8);
        let picks =
            |drawn: &[i64]| -> Vec<Pick> { drawn.iter().copied().map(Pick::ungrouped).collect() };
        let kept = |scope, held: &[i64], drawn: &[i64]| {
            let seed = seed(scope, held.to_vec(), 2);
            picked(keep_medleys(&conn, &seed, &picks(drawn)))
        };

        assert_eq!(kept(Scope::Library, &[], &[1, 5, 8]), [1, 3, 4, 5, 6, 8]);
        assert_eq!(
            kept(Scope::Library, &[], &[6, 3]),
            [3, 4, 5, 6],
            "once each"
        );
        assert_eq!(
            kept(Scope::Library, &[3, 4], &[6]),
            [5, 6],
            "not what's queued"
        );
        assert_eq!(
            kept(Scope::Library, &all, &[4]),
            [3, 4, 5, 6],
            "a library gone round once starts over"
        );

        let list = Scope::View(Arc::new(vec![1, 4, 5]));
        assert_eq!(
            kept(list.clone(), &[], &[5]),
            [4, 5],
            "a list isn't added to"
        );
        assert_eq!(kept(list, &[], &[6]), [3, 4, 5, 6], "drawn past the list");
    }
}
