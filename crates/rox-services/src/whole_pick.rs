//! Which tracks a play of something bigger than a queue holds takes: a genre, an artist or a
//! selection of them. The player shuffles only what it's given, so the choice is made here.

use std::collections::HashMap;

use rox_core::settings::ShuffleMode;
use rox_library::hash::album_group;
use rox_library::projection::Projection;
use rox_playback::engine::{reservoir, shuffle_slice};

/// `cap` or fewer of `rows`, in the order they came. `shuffle` is the player's mode, None with
/// shuffle off.
pub fn pick(
    projection: &Projection,
    rows: &[u32],
    shuffle: Option<ShuffleMode>,
    cap: usize,
) -> Vec<u32> {
    if rows.len() <= cap {
        return rows.to_vec();
    }

    let mut kept = match shuffle {
        None => return rows[..cap].to_vec(),
        Some(ShuffleMode::Albums) => whole_albums(projection, rows, cap),
        Some(ShuffleMode::Random | ShuffleMode::Similar) => reservoir(0..rows.len(), cap),
    };
    kept.sort_unstable();

    kept.into_iter().map(|at| rows[at]).collect()
}

/// Places in `rows` that hold albums at random, none of them cut. An album longer than `cap` only
/// plays when it's drawn first, and then its first tracks.
fn whole_albums(projection: &Projection, rows: &[u32], cap: usize) -> Vec<usize> {
    let mut albums: Vec<Vec<usize>> = Vec::new();
    let mut seen: HashMap<u64, usize> = HashMap::new();

    for (at, &row) in rows.iter().enumerate() {
        let track = projection.resolve(row);
        // The player's own grouping, so what's whole here is what it keeps together.
        let album = album_group(track.album_artist, track.album)
            .map(|group| *seen.entry(group).or_insert(albums.len()));

        match album.and_then(|album| albums.get_mut(album)) {
            Some(album) => album.push(at),
            None => albums.push(vec![at]),
        }
    }
    shuffle_slice(&mut albums);

    let mut kept: Vec<usize> = Vec::with_capacity(cap);
    for album in &albums {
        if kept.is_empty() {
            kept.extend(album.iter().take(cap));
        } else if kept.len() + album.len() <= cap {
            kept.extend(album);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use rox_library::rusqlite::Connection;
    use rox_library::{TrackRow, store};

    use super::*;

    /// One artist's tracks, each with the album it's on.
    fn library(albums: &[&str]) -> Projection {
        let rows: Vec<TrackRow> = albums
            .iter()
            .enumerate()
            .map(|(ix, album)| TrackRow {
                path: format!("/m/{ix:05}.mp3"),
                title: format!("{ix:05}"),
                album_artist: "A".into(),
                album: (*album).into(),
                ..Default::default()
            })
            .collect();
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &rows).unwrap();

        Projection::load_serial(&conn, false).unwrap()
    }

    fn all(projection: &Projection) -> Vec<u32> {
        (0..projection.len() as u32).collect()
    }

    #[test]
    fn without_shuffle_the_first_tracks_play() {
        let p = library(&[""; 50]);
        let rows = all(&p);

        assert_eq!(pick(&p, &rows, None, 10), rows[..10]);
    }

    #[test]
    fn a_queues_worth_or_less_is_left_alone() {
        let p = library(&[""; 10]);
        let rows: Vec<u32> = all(&p).into_iter().rev().collect();

        for mode in ShuffleMode::ALL {
            assert_eq!(pick(&p, &rows, Some(mode), 10), rows);
        }
    }

    #[test]
    fn shuffle_picks_from_all_of_them() {
        let p = library(&[""; 4000]);
        let rows = all(&p);

        for mode in [ShuffleMode::Random, ShuffleMode::Similar] {
            let kept = pick(&p, &rows, Some(mode), 1000);

            assert_eq!(kept.len(), 1000);
            assert!(kept.is_sorted_by(|a, b| a < b), "once each, in order");
            // Even odds put 250 in each quarter. 150 is over 7 standard deviations away.
            for quarter in 0..4 {
                let from = quarter * 1000;
                let held = kept.iter().filter(|&&r| (from..from + 1000).contains(&r));
                assert!(held.count() > 150, "quarter {quarter}");
            }
        }
    }

    #[test]
    fn an_album_shuffle_keeps_albums_whole() {
        // Two albums whose tracks alternate, for every run of ten.
        let names: Vec<String> = (0..400)
            .map(|ix| format!("{}{}", ix / 10, ["x", "y"][ix % 2]))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let p = library(&names);
        let rows = all(&p);

        let mut reached = HashSet::new();
        for _ in 0..50 {
            let kept = pick(&p, &rows, Some(ShuffleMode::Albums), 52);
            assert_eq!(
                kept.len(),
                50,
                "ten albums of five, and no part of one more"
            );
            assert!(kept.is_sorted());

            let mut tracks: HashMap<&str, usize> = HashMap::new();
            for &row in &kept {
                *tracks.entry(p.resolve(row).album).or_default() += 1;
            }
            assert!(tracks.values().all(|&n| n == 5), "{tracks:?}");
            reached.extend(kept);
        }
        assert!(reached.iter().any(|&row| row >= 200), "past the first ones");
    }

    #[test]
    fn an_album_shuffle_takes_tracks_with_no_album_one_by_one() {
        let p = library(&[""; 30]);

        assert_eq!(
            pick(&p, &all(&p), Some(ShuffleMode::Albums), 7).len(),
            7,
            "each is on its own"
        );
    }

    #[test]
    fn an_album_longer_than_a_queue_is_cut_to_its_start() {
        let p = library(&["Everything"; 30]);
        let rows = all(&p);

        assert_eq!(
            pick(&p, &rows, Some(ShuffleMode::Albums), 7),
            rows[..7],
            "from the first track on"
        );
    }
}
