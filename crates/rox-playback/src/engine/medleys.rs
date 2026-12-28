//! Keeping medleys together in a shuffled order.

use std::collections::HashMap;

use rox_library::medley::{self, Medley};

use super::{Engine, OrderEntry};

impl Engine {
    /// Brings each medley in the tail together, in album order, where its first track stood. The
    /// one going on before the tail comes first. The tracks of it that were passed over stay on
    /// their own and never come straight after it.
    pub(super) fn gather_medleys(&mut self, start: usize, end: usize) {
        // What was queued by hand keeps its own order, so it's in no medley.
        let tracks: Vec<Option<Medley>> = self
            .order
            .iter()
            .map(|e| self.medleys[e.idx].filter(|_| !e.explicit))
            .collect();
        let units = medley::units(&tracks);
        if units[start..end].iter().all(Option::is_none) {
            return;
        }
        let member = |at: usize| Some((units[at]?, tracks[at]?.place));

        let mut heard: HashMap<u32, u64> = HashMap::new();
        for (unit, place) in (0..start).filter_map(member) {
            let last = heard.entry(unit).or_insert(place);
            *last = place.max(*last);
        }

        // Under Repeat the tail leads round to the track playing, which stands right after it.
        let playing = (end < self.order.len()).then(|| member(end)).flatten();
        let before = match start {
            0 => {
                heard.extend(playing);
                playing
            }
            _ => (0..start)
                .rev()
                .find(|&at| !self.order[at].explicit)
                .and_then(member),
        };
        let going = before.map(|(unit, _)| unit);

        #[derive(Clone, Copy, PartialEq)]
        enum Part {
            GoesOn,
            Whole,
            PassedOver,
            Lone,
            /// Played on into the track playing, the next time round.
            LeadsBack,
        }
        let part = |at: usize| {
            let Some((unit, place)) = member(at) else {
                return Part::Lone;
            };
            if playing.is_some_and(|(own, now)| own == unit && place < now) {
                return Part::LeadsBack;
            }

            match heard.get(&unit) {
                Some(&last) if place < last => Part::PassedOver,
                Some(_) if going == Some(unit) => Part::GoesOn,
                _ => Part::Whole,
            }
        };

        // A medley stands where its first track was shuffled to.
        let mut leads: HashMap<u32, (u64, usize)> = HashMap::new();
        for at in (start..end).filter(|&at| part(at) == Part::Whole) {
            if let Some((unit, place)) = member(at) {
                let lead = leads.entry(unit).or_insert((place, at));
                *lead = (place, at).min(*lead);
            }
        }
        let stands = |at: usize| match member(at).filter(|_| part(at) == Part::Whole) {
            Some((unit, _)) => leads[&unit].1,
            None => at,
        };
        let first = (start..end)
            .filter(|&at| matches!(part(at), Part::Whole | Part::Lone))
            .map(stands)
            .min()
            .unwrap_or(start);

        let keys: Vec<(u8, usize, bool, u64)> = (start..end)
            .map(|at| {
                let place = member(at).map_or(0, |(_, place)| place);
                match part(at) {
                    Part::GoesOn => (0, 0, false, place),
                    Part::Whole | Part::Lone => (1, stands(at), false, place),
                    Part::PassedOver => {
                        let after = match member(at).is_some_and(|(unit, _)| going == Some(unit)) {
                            true => first.max(at),
                            false => at,
                        };
                        (1, after, true, at as u64)
                    }
                    Part::LeadsBack => (2, 0, false, place),
                }
            })
            .collect();

        let mut tail: Vec<_> = keys.into_iter().zip(self.order.drain(start..end)).collect();
        tail.sort_by_key(|(key, _)| *key);
        self.order
            .splice(start..start, tail.into_iter().map(|(_, entry)| entry));
    }
}

/// Moves what's listed before `start` of its medley to after it, and gives back where `start` is
/// then.
pub(super) fn gather_start(
    order: &mut Vec<OrderEntry>,
    start: usize,
    medleys: &[Option<Medley>],
) -> usize {
    let tracks: Vec<Option<Medley>> = order
        .iter()
        .map(|e| medleys[e.idx].filter(|_| !e.explicit))
        .collect();
    let units = medley::units(&tracks);
    let Some(own) = units[start] else {
        return start;
    };

    let mut at = 0;
    let (rest, mut listed): (Vec<OrderEntry>, Vec<OrderEntry>) =
        order.drain(..start).partition(|_| {
            at += 1;
            units[at - 1] == Some(own)
        });
    let start = listed.len();
    listed.push(order.remove(0));
    listed.extend(rest);
    order.splice(0..0, listed);

    start
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, mpsc};
    use std::time::{Duration, Instant};

    use rox_library::locator::Locator;

    use super::super::{Cmd, LoopMode, StartQueue};
    use super::*;
    use crate::shared::{Segment, Shared};

    /// Shuffles take a new seed each time, so what holds has to hold for all of these.
    const SEEDS: usize = 300;

    fn part(key: u64, track: u16) -> Option<Medley> {
        Medley::of(("A", &key.to_string()), "g", (1, track), i64::from(track))
    }

    /// An engine as a play from `start` leaves it, before its first shuffle.
    fn playing(medleys: Vec<Option<Medley>>, start: usize) -> Engine {
        let locators: Vec<Locator> = (0..medleys.len())
            .map(|ix| Locator::Local(PathBuf::from(format!("t{ix}"))))
            .collect();
        let (producer, _) = rtrb::RingBuffer::new(16);
        let (_, rx) = mpsc::channel::<Cmd>();
        let shared = Arc::new(Shared::new(locators.len()));
        let queue = StartQueue {
            locators,
            start,
            medleys,
            keep_medleys: true,
            gathers: true,
            ..StartQueue::default()
        };

        let mut engine = Engine::new(queue, shared, producer, 48_000, rx);
        engine.pos = engine.start;
        engine
    }

    /// Twelve tracks, the ones at 4 to 7 a medley.
    fn dozen() -> Vec<Option<Medley>> {
        let mut out = vec![None; 12];
        for (at, medley) in out.iter_mut().enumerate().take(8).skip(4) {
            *medley = part(1, at as u16);
        }
        out
    }

    fn order(e: &Engine) -> Vec<usize> {
        e.order.iter().map(|entry| entry.idx).collect()
    }

    fn at(order: &[usize], idx: usize) -> usize {
        order.iter().position(|&held| held == idx).unwrap()
    }

    fn sorted(e: &Engine) -> Vec<usize> {
        let mut order = order(e);
        order.sort_unstable();
        order
    }

    /// The order as track numbers from 1, the one playing marked and the medley in brackets.
    fn shown(e: &Engine) -> String {
        let shown: Vec<String> = e
            .order
            .iter()
            .enumerate()
            .map(|(at, entry)| {
                let mark = if at == e.pos { ">" } else { "" };
                match e.medleys[entry.idx] {
                    Some(_) => format!("{mark}[{}]", entry.idx + 1),
                    None => format!("{mark}{}", entry.idx + 1),
                }
            })
            .collect();
        shown.join(" ")
    }

    #[test]
    fn a_dozen_tracks_with_one_medley() {
        for (from, start) in [("outside it", 1), ("its first track", 4), ("its middle", 6)] {
            for _ in 0..3 {
                let mut e = playing(dozen(), start);
                e.set_shuffle(true);
                println!("from {from:<15} {}", shown(&e));
            }
        }
    }

    #[test]
    fn a_medley_reached_by_a_shuffle_plays_whole() {
        let mut places = std::collections::HashSet::new();
        for _ in 0..SEEDS {
            let mut e = playing(dozen(), 0);
            e.set_shuffle(true);

            let order = order(&e);
            let lead = at(&order, 4);
            assert_eq!(order[0], 0);
            assert_eq!(order[lead..lead + 4], [4, 5, 6, 7], "{order:?}");
            assert_eq!(sorted(&e), (0..12).collect::<Vec<_>>());
            places.insert(lead);
        }
        assert_eq!(
            places.len(),
            8,
            "it can stand anywhere, the queue's end too"
        );
    }

    #[test]
    fn a_play_from_the_middle_goes_on_and_shuffles_the_skipped_ones_in_later() {
        let mut apart = 0;
        for _ in 0..SEEDS {
            let mut e = playing(dozen(), 6);
            e.set_shuffle(true);

            let order = order(&e);
            let now = e.pos;
            assert_eq!(order[..now], [0, 1, 2, 3], "still behind it");
            assert_eq!(order[now..now + 2], [6, 7], "{order:?}");
            assert!(
                order[now + 2] > 7,
                "no skipped one straight after: {order:?}"
            );

            let (fifth, sixth) = (at(&order, 4), at(&order, 5));
            assert!(fifth > now && sixth > now, "{order:?}");
            apart += usize::from(sixth != fifth + 1);
        }
        assert!(apart > SEEDS / 4, "each on its own");
    }

    #[test]
    fn with_only_skipped_tracks_left_they_play() {
        let mut e = playing((0..4).map(|at| part(1, at + 1)).collect(), 2);
        e.set_shuffle(true);

        assert_eq!(order(&e)[..2], [2, 3]);
        assert_eq!(sorted(&e), [0, 1, 2, 3]);
    }

    #[test]
    fn tracks_play_in_album_order_whatever_the_list_had() {
        for _ in 0..SEEDS {
            let mut e = playing(vec![None, part(1, 3), part(1, 1), None, part(1, 2)], 0);
            e.set_shuffle(true);

            let order = order(&e);
            let lead = at(&order, 2);
            assert_eq!(order[lead..lead + 3], [2, 4, 1]);
        }

        // Started from its second track, which the list had last.
        let mut e = playing(vec![part(1, 3), part(1, 1), None, part(1, 2)], 3);
        e.set_shuffle(true);
        assert_eq!(order(&e), [2, 3, 0, 1]);
    }

    #[test]
    fn off_or_with_shuffle_off_nothing_is_gathered() {
        let mut split = 0;
        for _ in 0..SEEDS {
            let mut e = playing(dozen(), 0);
            e.keep_medleys = false;
            e.set_shuffle(true);
            let order = order(&e);
            split += usize::from(at(&order, 5) != at(&order, 4) + 1);
        }
        assert!(split > SEEDS / 2);

        let mut e = playing(vec![None, part(1, 2), None, part(1, 1)], 0);
        e.set_shuffle(false);
        assert_eq!(order(&e), [0, 1, 2, 3]);
    }

    #[test]
    fn a_reorder_while_one_plays_lets_it_finish() {
        for _ in 0..SEEDS {
            let mut e = playing(dozen(), 0);
            e.set_shuffle(true);
            e.pos = at(&order(&e), 5);
            let behind = order(&e)[..=e.pos].to_vec();

            e.keep_medleys = false;
            e.set_shuffle(true);
            assert_eq!(order(&e)[..=e.pos], behind, "off");

            e.keep_medleys = true;
            let next = e.order[e.pos + 1].idx;
            let moved = e.set_shuffle(true);
            assert!(!moved, "nothing was open ahead, whatever was next ({next})");
            assert_eq!(order(&e)[..=e.pos], behind, "on");
            assert_eq!(order(&e)[e.pos + 1..][..2], [6, 7]);
        }
    }

    #[test]
    fn one_whose_first_track_is_ringed_goes_on_from_there() {
        for _ in 0..SEEDS {
            let mut e = playing(dozen(), 0);
            e.set_shuffle(true);
            let lead = at(&order(&e), 4);
            let before = e.order[lead - 1].idx;

            // The track before it is heard while the first of it is on its way to the speakers.
            e.pos = lead;
            for (track, at_frame) in [(before, 0), (4, 48_000)] {
                e.shared.segments.lock().unwrap().push(Segment {
                    at_frame,
                    track,
                    track_frame: 0,
                    speed: 1.0,
                });
            }
            e.pushed_playable = 96_000;

            assert!(!e.set_shuffle(true), "the open track stays open");
            assert_eq!(order(&e)[lead..lead + 4], [4, 5, 6, 7]);
        }
    }

    #[test]
    fn the_nearest_by_sound_brings_its_medley() {
        let mut e = playing(dozen(), 0);
        e.order_tail(&[8, 4, 9, 7, 1, 5]);
        assert_eq!(order(&e), [0, 8, 4, 5, 6, 7, 9, 1, 2, 3, 10, 11]);

        // The next reorder, on its second track.
        e.pos = 3;
        e.order_tail(&[9, 1, 7, 6]);
        assert_eq!(order(&e), [0, 8, 4, 5, 6, 7, 9, 1, 2, 3, 10, 11]);

        let mut e = playing(dozen(), 6);
        e.order_tail(&[5, 4, 8, 9]);
        assert_eq!(order(&e)[e.pos..], [6, 7, 8, 5, 4, 9, 10, 11]);

        // Heard to its end, it isn't one again: what was skipped stays apart.
        e.pos += 2;
        e.order_tail(&[5, 9, 4]);
        assert_eq!(order(&e)[e.pos..], [8, 5, 9, 4, 10, 11]);
    }

    #[test]
    fn what_was_queued_by_hand_goes_first_and_in_its_order() {
        for _ in 0..SEEDS {
            let mut e = playing(dozen(), 4);
            e.set_shuffle(true);

            // The medley's last track and one more, behind its first.
            for (slot, idx) in [(1, 7), (2, 0)] {
                let mut entry = e.order.remove(at(&order(&e), idx));
                entry.explicit = true;
                e.pos = at(&order(&e), 4);
                e.order.insert(e.pos + slot, entry);
            }
            e.set_shuffle(true);

            let order = order(&e);
            assert_eq!(order[e.pos..e.pos + 5], [4, 7, 0, 5, 6], "{order:?}");
        }
    }

    #[test]
    fn two_medleys_stay_apart_and_a_lone_grouping_is_a_track() {
        let queue = vec![
            None,
            part(1, 1),
            part(2, 1),
            part(1, 2),
            part(2, 2),
            part(3, 1),
            None,
        ];
        for _ in 0..SEEDS {
            let mut e = playing(queue.clone(), 0);
            e.set_shuffle(true);
            let order = order(&e);
            assert_eq!(at(&order, 3), at(&order, 1) + 1);
            assert_eq!(at(&order, 4), at(&order, 2) + 1);
        }
    }

    #[test]
    fn under_repeat_all_a_medley_goes_round_whole() {
        for _ in 0..SEEDS {
            // On its second track, at the queue's end.
            let mut e = playing(dozen(), 0);
            e.loop_mode = LoopMode::All;
            e.order.sort_by_key(|entry| (entry.idx == 5, entry.idx));
            e.pos = 11;

            e.set_shuffle(true);
            let order = order(&e);
            assert_eq!(order[11], 5, "the track playing stays");
            assert_eq!(order[..2], [6, 7]);
            assert_eq!(order[10], 4, "{order:?}");
            assert_eq!(e.next_pos(), Some(0));
        }
    }

    #[test]
    fn no_fade_inside_a_medley_even_with_albums_fading() {
        let mut e = playing(vec![part(1, 1), part(1, 2), part(2, 1), None], 0);
        e.groups = vec![Some(9); 4];
        e.fade_albums = true;

        assert!(!e.fades_between(0, 1));
        assert!(e.fades_between(1, 0), "not one track into the next");
        assert!(e.fades_between(1, 2));
        assert!(e.fades_between(2, 3));

        e.keep_medleys = false;
        assert!(e.fades_between(0, 1));
    }

    #[test]
    fn an_insert_keeps_every_track_beside_its_medley() {
        let mut e = playing(vec![None; 2], 0);
        e.medleys.extend([part(1, 1), part(1, 2)]);
        let path = |name: &str| Locator::Local(PathBuf::from(name));
        e.insert(
            None,
            vec![path("a"), path("b"), path("c")],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            false,
        );

        assert_eq!(e.medleys, [None, None, part(1, 1), part(1, 2), None]);
    }

    #[test]
    fn a_big_queue_reorders_in_no_time() {
        const TRACKS: usize = 60_000;
        let medleys = (0..TRACKS)
            .map(|at| {
                (at % 10 < 3)
                    .then(|| part(at as u64 / 10, (at % 10) as u16 + 1))
                    .flatten()
            })
            .collect();
        let mut e = playing(medleys, 0);

        let begun = Instant::now();
        e.set_shuffle(true);
        let random = begun.elapsed();

        let ids: Vec<u64> = (0..TRACKS as u64).rev().collect();
        let begun = Instant::now();
        e.order_tail(&ids);
        println!(
            "{TRACKS} tracks: random {random:?}, by sound {:?}",
            begun.elapsed()
        );

        let order = order(&e);
        let mut place = vec![0; TRACKS];
        for (at, &idx) in order.iter().enumerate() {
            place[idx] = at;
        }
        assert!((10..TRACKS).step_by(10).all(|lead| {
            place[lead + 1] == place[lead] + 1 && place[lead + 2] == place[lead] + 2
        }));
        assert!(begun.elapsed() < Duration::from_secs(5));
    }
}
