//! Which tracks a play of something bigger than a queue holds takes: a genre, an artist or a
//! selection of them. The player shuffles only what it's given, so the choice is made here.

use std::collections::{BTreeMap, HashMap};

use rox_core::settings::ShuffleMode;
use rox_library::hash::album_group;
use rox_library::medley::{self, Medley};
use rox_library::order::pack_date;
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

/// `cap` or fewer of a genre's `rows`. With shuffle off they're whole albums in a random order,
/// since the first of thousands would always be the same ones.
pub fn pick_genre(
    projection: &Projection,
    rows: &[u32],
    shuffle: Option<ShuffleMode>,
    cap: usize,
) -> Vec<u32> {
    match shuffle {
        None => whole_albums(projection, rows, cap)
            .into_iter()
            .map(|at| rows[at])
            .collect(),
        Some(_) => pick(projection, rows, shuffle, cap),
    }
}

/// As [`pick`] for a shuffle that keeps medleys together, none of them cut.
pub fn pick_medleys(projection: &Projection, rows: &[u32], cap: usize) -> Vec<u32> {
    if rows.len() <= cap {
        return rows.to_vec();
    }

    let mut kept = whole_medleys(projection, rows, None, cap);
    kept.sort_unstable();
    kept.into_iter().map(|at| rows[at]).collect()
}

/// `cap` or fewer of `rows` shuffled, with every medley among them together and in album order.
/// With `first`, a place in `rows`, that track leads and the rest of its medley is among them.
pub fn shuffled(
    projection: &Projection,
    rows: &[u32],
    first: Option<usize>,
    cap: usize,
) -> Vec<u32> {
    whole_medleys(projection, rows, first.filter(|&at| at < rows.len()), cap)
        .into_iter()
        .map(|at| rows[at])
        .collect()
}

/// Places in `rows`, in the order they were drawn. A medley longer than `cap` only plays when
/// it's drawn first, and then its first tracks.
fn whole_medleys(
    projection: &Projection,
    rows: &[u32],
    first: Option<usize>,
    cap: usize,
) -> Vec<usize> {
    let medleys: Vec<Option<Medley>> = rows
        .iter()
        .map(|&row| Medley::of_row(projection, row))
        .collect();
    let mut units = medley::split(&medleys);
    let mut kept: Vec<usize> = Vec::with_capacity(cap.min(rows.len()));

    if let Some(first) = first
        && let Some(own) = units.iter().position(|unit| unit.contains(&first))
    {
        // From the track picked to its medley's end, then the ones before it.
        let mut own = units.swap_remove(own);
        let from = own.iter().position(|&at| at == first).unwrap_or(0);
        own.rotate_left(from);
        kept.extend(own.into_iter().take(cap));
    }

    shuffle_slice(&mut units);
    for unit in units {
        if kept.len() == cap {
            break;
        }
        if kept.is_empty() {
            kept.extend(unit.into_iter().take(cap));
        } else if kept.len() + unit.len() <= cap {
            kept.extend(unit);
        }
    }
    kept
}

/// `cap` or fewer of `rows` from the oldest to the newest, by original release date where a track
/// has one. Tracks with no year come last. Past the cap every year gives tracks in proportion to
/// what it has, drawn at random, and at least one. An album's tracks from one year stay together
/// and in order.
pub fn through_years(projection: &Projection, rows: &[u32], cap: usize) -> Vec<u32> {
    let date = |row: u32| projection.original_or_own(row as usize);
    let album = |row: u32| {
        let row = row as usize;
        (projection.album_artist[row], projection.album[row])
    };

    // The years' tracks by their places in `rows`, the undated under a year past them all.
    let mut years: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (at, &row) in rows.iter().enumerate() {
        let year = match date(row).year {
            0 => u32::MAX,
            year => year.into(),
        };
        years.entry(year).or_default().push(at);
    }

    let sizes: Vec<usize> = years.values().map(Vec::len).collect();
    let mut kept = Vec::with_capacity(rows.len().min(cap));
    for (held, share) in years.into_values().zip(shares(&sizes, cap)) {
        // An album is as old as its first track, and the places keep its tracks in order. A track
        // on no album goes by its own date.
        let when = |at: usize| {
            let date = date(rows[at]);
            pack_date(date.year, date.month, date.day)
        };
        let mut albums: HashMap<(u32, u32), (u64, usize)> = HashMap::new();
        for &at in &held {
            let first = albums.entry(album(rows[at])).or_insert((when(at), at));
            first.0 = first.0.min(when(at));
        }
        let place = |at: usize| match projection.resolve(rows[at]).album {
            "" => ((when(at), at), at),
            _ => (albums[&album(rows[at])], at),
        };

        let mut drawn = match share < held.len() {
            true => reservoir(held, share),
            false => held,
        };
        drawn.sort_unstable_by_key(|&at| place(at));
        kept.extend(drawn.into_iter().map(|at| rows[at]));
    }

    kept
}

/// How many of `cap` places each of the groups gets, in proportion to its size and at least one.
/// With more groups than places the first ones get one each.
fn shares(sizes: &[usize], cap: usize) -> Vec<usize> {
    let total: usize = sizes.iter().sum();
    if total <= cap {
        return sizes.to_vec();
    }
    if sizes.len() >= cap {
        return (0..sizes.len()).map(|ix| usize::from(ix < cap)).collect();
    }

    // One for each group, then the rest over what the groups still have.
    let (left, over) = (cap - sizes.len(), total - sizes.len());
    let mut shares: Vec<usize> = sizes
        .iter()
        .map(|size| 1 + left * (size - 1) / over)
        .collect();

    let mut by_rest: Vec<usize> = (0..sizes.len()).collect();
    by_rest.sort_by_key(|&ix| std::cmp::Reverse(left * (sizes[ix] - 1) % over));
    let short = cap - shares.iter().sum::<usize>();
    for ix in by_rest.into_iter().take(short) {
        shares[ix] += 1;
    }

    shares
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
    use rox_library::text_tags::TextTag;
    use rox_library::year::Date;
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

    /// Albums of ten tracks, the ones at 2 to 5 of each sharing a grouping, listed by title: the
    /// album order runs backwards.
    fn grouped(tracks: usize) -> Projection {
        let rows: Vec<TrackRow> = (0..tracks)
            .map(|ix| {
                let mut row = TrackRow {
                    path: format!("/m/{ix:05}.mp3"),
                    title: format!("{ix:05}"),
                    album_artist: "A".into(),
                    album: format!("{}", ix / 10),
                    track_no: 10 - (ix % 10) as u16,
                    ..Default::default()
                };
                if (2..6).contains(&(ix % 10)) {
                    row.text_tags.set(TextTag::Grouping, "medley");
                }
                row
            })
            .collect();
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &rows).unwrap();

        Projection::load_serial(&conn, false).unwrap()
    }

    /// How many of each album's four grouped tracks are in `kept`.
    fn held(p: &Projection, kept: &[u32]) -> HashMap<u32, usize> {
        let mut held = HashMap::new();
        for &row in kept {
            if Medley::of_row(p, row).is_some() {
                *held.entry(p.album[row as usize]).or_default() += 1;
            }
        }
        held
    }

    #[test]
    fn a_pick_past_the_cap_cuts_no_medley() {
        let p = grouped(4000);
        let rows = all(&p);

        for _ in 0..20 {
            let kept = pick_medleys(&p, &rows, 1000);
            assert_eq!(kept.len(), 1000);
            assert!(kept.is_sorted_by(|a, b| a < b), "once each, in order");

            let held = held(&p, &kept);
            assert!(held.values().all(|&n| n == 4), "{held:?}");
            assert!(held.len() > 60, "even odds hold 100");
        }
        assert_eq!(pick_medleys(&p, &rows[..30], 30), rows[..30]);
    }

    #[test]
    fn a_shuffled_list_has_its_medleys_whole_and_in_album_order() {
        let p = grouped(200);
        let rows = all(&p);
        let number = |row: u32| p.track_no[row as usize];

        for _ in 0..50 {
            let kept = shuffled(&p, &rows, None, 100);
            assert_eq!(kept.len(), 100);
            for run in kept.chunk_by(|&a, &b| {
                let (a, b) = (Medley::of_row(&p, a), Medley::of_row(&p, b));
                a.is_some() && a.map(|m| m.key) == b.map(|m| m.key)
            }) {
                if Medley::of_row(&p, run[0]).is_some() {
                    let run: Vec<u16> = run.iter().map(|&row| number(row)).collect();
                    assert_eq!(run, [5, 6, 7, 8]);
                }
            }

            // From a medley's third track, which brings the rest of it.
            let led = shuffled(&p, &rows, Some(13), 20);
            assert_eq!(led[..4], [13, 12, 15, 14]);
            assert_eq!(led.len(), 20);
            assert_eq!(led.iter().collect::<HashSet<_>>().len(), 20);
        }
    }

    #[test]
    fn a_medley_longer_than_a_queue_is_cut_to_its_start() {
        let p = grouped(10);
        assert_eq!(shuffled(&p, &[2, 3, 4, 5], None, 3), [5, 4, 3]);
        assert_eq!(shuffled(&p, &[2, 3, 4, 5], Some(1), 3), [3, 2, 5]);
    }

    #[test]
    fn a_big_library_is_picked_from_in_no_time() {
        let p = grouped(60_000);
        let rows = all(&p);

        let begun = std::time::Instant::now();
        let kept = pick_medleys(&p, &rows, 1000);
        println!("1000 of 60,000 in {:?}", begun.elapsed());

        assert_eq!(kept.len(), 1000);
        assert!(begun.elapsed().as_secs() < 5);
    }

    /// Tracks on an album, from a year, a month and an original year.
    fn dated(tracks: &[(&str, u16, u8, u16)]) -> Projection {
        let rows: Vec<TrackRow> = tracks
            .iter()
            .enumerate()
            .map(|(ix, &(album, year, month, original))| TrackRow {
                path: format!("/m/{ix:05}.mp3"),
                title: format!("{ix:05}"),
                album_artist: "A".into(),
                album: album.into(),
                year,
                month,
                original_date: Date {
                    year: original,
                    ..Date::default()
                },
                ..Default::default()
            })
            .collect();
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &rows).unwrap();

        Projection::load_serial(&conn, false).unwrap()
    }

    #[test]
    fn the_years_go_oldest_first_with_albums_together_and_the_undated_last() {
        let p = dated(&[
            ("New", 2020, 0, 0),
            ("None", 0, 0, 0),
            ("Reissue", 2021, 0, 1977),
            ("June", 1999, 6, 0),
            ("March", 1999, 3, 0),
            ("June", 1999, 6, 0),
            ("March", 1999, 9, 0),
        ]);

        assert_eq!(
            through_years(&p, &all(&p), 100),
            [2, 4, 6, 3, 5, 0, 1],
            "a later single from March stays with it"
        );
    }

    #[test]
    fn past_the_cap_every_year_gives_its_share() {
        let mut tracks = vec![("Only", 1950, 0, 0)];
        tracks.extend([("Some", 1980, 0, 0); 1000]);
        tracks.extend([("Most", 2010, 0, 0); 3000]);
        let p = dated(&tracks);

        let kept = through_years(&p, &all(&p), 1000);
        let from = |year| kept.iter().filter(|&&r| p.year[r as usize] == year).count();
        assert_eq!(kept.len(), 1000);
        assert_eq!((from(1950), from(1980), from(2010)), (1, 250, 749));
        assert!(kept.is_sorted(), "each year in order, and once each");
        assert!(kept.iter().any(|&row| row > 3500), "from all of a year");
    }

    #[test]
    fn shares_fill_the_cap() {
        assert_eq!(shares(&[2, 3], 10), [2, 3]);
        assert_eq!(shares(&[1, 1, 1], 2), [1, 1, 0]);

        for sizes in [vec![1, 1, 5000], vec![7, 11, 13, 400], vec![334; 3]] {
            let got = shares(&sizes, 100);
            assert_eq!(got.iter().sum::<usize>(), 100, "{sizes:?}");
            assert!(
                got.iter()
                    .zip(&sizes)
                    .all(|(got, size)| (1..=*size).contains(got))
            );
        }
    }

    #[test]
    fn a_genre_plays_whole_albums_in_another_order_each_time() {
        let names: Vec<String> = (0..60).flat_map(|n| vec![format!("{n:02}"); 10]).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let p = library(&names);
        let rows = all(&p);

        let first = pick_genre(&p, &rows, None, 200);
        assert_eq!(first.len(), 200);
        for album in first.chunks(10) {
            let start = album[0];
            assert_eq!(start % 10, 0, "an album starts at its first track");
            assert_eq!(album, (start..start + 10).collect::<Vec<_>>());
        }
        assert_ne!(first, pick_genre(&p, &rows, None, 200));

        // Fewer than a queue holds come shuffled too, all of them and each once.
        let mut every = pick_genre(&p, &rows, None, 1000);
        assert_ne!(every, rows);
        every.sort_unstable();
        assert_eq!(every, rows);
    }
}
