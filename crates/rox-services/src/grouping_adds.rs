//! What an add to the queue or a playlist leaves out of the groupings its tracks are in, and
//! the same add with them filled in.

use std::collections::{HashMap, HashSet};

use rox_core::settings::GroupingAdd;
use rox_library::medley::{self, Medley};
use rox_library::projection::Projection;
use rox_library::text_tags::TextTag;

/// One track of an add.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The picked track at this place in the pick.
    Pick(usize),
    /// Another track of a grouping, by its library id.
    Other(i64),
}

/// The tracks already on both sides of the place an add goes, each side from the nearest out.
/// None is a track the library doesn't have.
#[derive(Clone, Debug, Default)]
pub struct Beside {
    pub before: Vec<Option<i64>>,
    pub after: Vec<Option<i64>>,
}

/// An add that holds part of a grouping and not the rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut {
    picks: usize,
    whole: Vec<Step>,
    onward: Vec<Step>,
    /// The groupings it cuts, in the order of the pick.
    pub groupings: Vec<Part>,
}

/// A grouping the pick holds only part of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub album: String,
    /// All of its tracks by id, in album order, and whether each was picked.
    pub tracks: Vec<(i64, bool)>,
}

impl Cut {
    /// The add under `answer`, in order. Ask gives the pick alone.
    pub fn steps(&self, answer: GroupingAdd) -> Vec<Step> {
        match answer {
            GroupingAdd::Whole => self.whole.clone(),
            GroupingAdd::Onward => self.onward.clone(),
            GroupingAdd::Ask | GroupingAdd::Picked => (0..self.picks).map(Step::Pick).collect(),
        }
    }

    /// The tracks `answer` adds past the pick, in order.
    pub fn others(&self, answer: GroupingAdd) -> Vec<i64> {
        self.steps(answer)
            .into_iter()
            .filter_map(|step| match step {
                Step::Other(id) => Some(id),
                Step::Pick(_) => None,
            })
            .collect()
    }
}

/// A grouping of one album from one source, in album order.
struct Unit {
    rows: Vec<u32>,
    /// Beside the place the add goes already.
    held: HashSet<u32>,
}

impl Unit {
    /// The unpicked tracks from the place `from` on that aren't beside the add already.
    fn missing(&self, from: usize, picked: &HashMap<u32, usize>) -> HashSet<u32> {
        self.rows[from..]
            .iter()
            .copied()
            .filter(|row| !picked.contains_key(row) && !self.held.contains(row))
            .collect()
    }

    /// The place of its first picked track.
    fn first(&self, picked: &HashMap<u32, usize>) -> usize {
        self.rows
            .iter()
            .position(|row| picked.contains_key(row))
            .unwrap_or(0)
    }
}

/// What adding `picks`, as projection rows, leaves out. None when every grouping in it is whole,
/// counting the tracks `beside` it, which is read only for a pick with a grouping in it.
pub fn cut(
    projection: &Projection,
    picks: &[Option<u32>],
    beside: impl FnOnce() -> Beside,
    row_of: impl Fn(i64) -> Option<u32>,
) -> Option<Cut> {
    // The first place of each track, since one can be picked twice.
    let mut picked: HashMap<u32, usize> = HashMap::new();
    for (at, row) in picks.iter().enumerate() {
        if let Some(row) = row {
            picked.entry(*row).or_insert(at);
        }
    }

    let mut units = units(projection, &picked);
    if units.is_empty() {
        return None;
    }
    let beside = beside();

    let unit_of: HashMap<u32, usize> = units
        .iter()
        .enumerate()
        .flat_map(|(at, unit)| unit.rows.iter().map(move |&row| (row, at)))
        .collect();
    let unit_at: Vec<Option<usize>> = picks
        .iter()
        .map(|row| row.and_then(|row| unit_of.get(&row).copied()))
        .collect();

    if let Some(&Some(first)) = unit_at.first() {
        units[first]
            .held
            .extend(run(&beside.before, first, &unit_of, &row_of));
    }

    // Filled in, a grouping gathers where its first track stands, so it only ends the add when
    // nothing else comes after that.
    if let Some(&Some(last)) = unit_at.last()
        && unit_at
            .iter()
            .skip_while(|unit| **unit != Some(last))
            .all(|unit| *unit == Some(last))
    {
        units[last]
            .held
            .extend(run(&beside.after, last, &unit_of, &row_of));
    }

    let mut named = HashSet::new();
    let groupings: Vec<Part> = unit_at
        .iter()
        .flatten()
        .filter(|&&unit| named.insert(unit) && !units[unit].missing(0, &picked).is_empty())
        .map(|&unit| {
            let rows = &units[unit].rows;
            let id = |row: u32| projection.db_id[row as usize];
            Part {
                name: grouping(projection, rows[0]).to_string(),
                album: projection.resolve(rows[0]).album.to_string(),
                tracks: rows
                    .iter()
                    .map(|&row| (id(row), picked.contains_key(&row)))
                    .collect(),
            }
        })
        .collect();
    if groupings.is_empty() {
        return None;
    }

    let filled = |from: &dyn Fn(&Unit) -> usize| {
        let missing: Vec<HashSet<u32>> = units
            .iter()
            .map(|unit| unit.missing(from(unit), &picked))
            .collect();
        fill(projection, picks, &picked, &units, &unit_at, &missing)
    };
    Some(Cut {
        picks: picks.len(),
        whole: filled(&|_| 0),
        onward: filled(&|unit| unit.first(&picked)),
        groupings,
    })
}

/// The tracks on one side of the add that are in the grouping `unit`, up to the first that isn't.
fn run(
    side: &[Option<i64>],
    unit: usize,
    unit_of: &HashMap<u32, usize>,
    row_of: &impl Fn(i64) -> Option<u32>,
) -> Vec<u32> {
    side.iter()
        .map_while(|id| id.and_then(row_of))
        .take_while(|row| unit_of.get(row) == Some(&unit))
        .collect()
}

/// The groupings the picked tracks are in, each with all of its tracks.
fn units(projection: &Projection, picked: &HashMap<u32, usize>) -> Vec<Unit> {
    let of = |row: u32| {
        let medley = Medley::of_row(projection, row)?;
        Some(((medley.key, projection.source[row as usize]), medley))
    };
    let wanted: HashSet<(u64, u32)> = picked
        .keys()
        .filter_map(|&row| of(row).map(|(key, _)| key))
        .collect();
    if wanted.is_empty() {
        return Vec::new();
    }

    // Two values that differ only in the spaces around them are one grouping.
    let names: HashSet<&str> = picked
        .keys()
        .map(|&row| grouping(projection, row))
        .filter(|name| !name.is_empty())
        .collect();
    let named: Vec<bool> = projection
        .text_table(TextTag::Grouping)
        .strings
        .iter()
        .map(|name| names.contains(name.trim()))
        .collect();

    let mut albums: HashMap<(u64, u32), Vec<(u32, Medley)>> = HashMap::new();
    for row in 0..projection.len() as u32 {
        let sym = projection.text_sym(TextTag::Grouping, row as usize);
        if !named[sym as usize] || !(projection.is_browsable(row) || picked.contains_key(&row)) {
            continue;
        }

        if let Some((key, medley)) = of(row).filter(|(key, _)| wanted.contains(key)) {
            albums.entry(key).or_default().push((row, medley));
        }
    }

    let mut out = Vec::new();
    for album in albums.into_values() {
        let medleys: Vec<Option<Medley>> = album.iter().map(|(_, medley)| Some(*medley)).collect();

        // Another rip of the album is a grouping of its own.
        for places in medley::split(&medleys) {
            let rows: Vec<u32> = places.into_iter().map(|at| album[at].0).collect();
            if rows.len() > 1 && rows.iter().any(|row| picked.contains_key(row)) {
                out.push(Unit {
                    rows,
                    held: HashSet::new(),
                });
            }
        }
    }
    out
}

/// The add with the `missing` tracks of each grouping in it. One that gains nothing stays as it
/// was picked.
fn fill(
    projection: &Projection,
    picks: &[Option<u32>],
    picked: &HashMap<u32, usize>,
    units: &[Unit],
    unit_at: &[Option<usize>],
    missing: &[HashSet<u32>],
) -> Vec<Step> {
    let mut placed = vec![false; units.len()];
    let mut out = Vec::with_capacity(picks.len());

    for (at, row) in picks.iter().enumerate() {
        let gains = unit_at[at].filter(|&unit| !missing[unit].is_empty());
        let (Some(unit), Some(row)) = (gains, row) else {
            out.push(Step::Pick(at));
            continue;
        };

        if !placed[unit] {
            placed[unit] = true;
            out.extend(units[unit].rows.iter().filter_map(|member| {
                match picked.get(member) {
                    Some(&at) => Some(Step::Pick(at)),
                    None => missing[unit]
                        .contains(member)
                        .then(|| Step::Other(projection.db_id[*member as usize])),
                }
            }));
        } else if picked[row] != at {
            // Picked a second time.
            out.push(Step::Pick(at));
        }
    }
    out
}

fn grouping(projection: &Projection, row: u32) -> &str {
    projection.text(TextTag::Grouping, row as usize).trim()
}

/// How far a Grouping tag reaches in the library. A medley is on one album and a few tracks, a
/// genre or a mood on many.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagUse {
    pub name: String,
    pub albums: usize,
    pub tracks: usize,
}

/// Every Grouping tag in the library, the widest first.
pub fn tag_uses(projection: &Projection) -> Vec<TagUse> {
    // Values that differ only in the spaces around them count as one.
    let mut slots: HashMap<&str, usize> = HashMap::new();
    let slot_of: Vec<Option<usize>> = projection
        .text_table(TextTag::Grouping)
        .strings
        .iter()
        .map(|value| {
            let name = value.trim();
            let next = slots.len();
            (!name.is_empty()).then(|| *slots.entry(name).or_insert(next))
        })
        .collect();
    if slots.is_empty() {
        return Vec::new();
    }

    let mut tracks = vec![0; slots.len()];
    let mut albums: HashSet<(usize, u32, u32)> = HashSet::new();
    for row in 0..projection.len() {
        let sym = projection.text_sym(TextTag::Grouping, row);
        let Some(slot) = slot_of[sym as usize].filter(|_| projection.is_browsable(row as u32))
        else {
            continue;
        };

        tracks[slot] += 1;
        let album = projection.album[row];
        if !projection.albums.strings[album as usize].is_empty() {
            albums.insert((slot, projection.album_artist[row], album));
        }
    }

    let mut held = vec![0; slots.len()];
    for (slot, ..) in albums {
        held[slot] += 1;
    }
    let mut uses: Vec<TagUse> = slots
        .into_iter()
        .filter(|&(_, slot)| tracks[slot] > 0)
        .map(|(name, slot)| TagUse {
            name: name.to_string(),
            albums: held[slot],
            tracks: tracks[slot],
        })
        .collect();
    uses.sort_unstable_by(|a, b| {
        (b.albums, b.tracks)
            .cmp(&(a.albums, a.tracks))
            .then_with(|| a.name.cmp(&b.name))
    });
    uses
}

/// `cap` or fewer of the tags `uses` lists, from both ends: the widest show tags kept as genres,
/// the narrowest show ones kept as medleys.
pub fn telling(uses: &[TagUse], cap: usize) -> Vec<&TagUse> {
    if uses.len() <= cap {
        return uses.iter().collect();
    }

    let narrow = cap / 2;
    uses[..cap - narrow]
        .iter()
        .chain(&uses[uses.len() - narrow..])
        .collect()
}

#[cfg(test)]
mod tests {
    use rox_library::rusqlite::Connection;
    use rox_library::{TrackRow, store};

    use super::*;

    /// One artist's tracks as `(album, grouping, track number)`. Each one's place is its row.
    fn library(tracks: &[(&str, &str, u16)]) -> Projection {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();

        let rows: Vec<TrackRow> = tracks
            .iter()
            .enumerate()
            .map(|(ix, (album, _, track_no))| TrackRow {
                path: format!("/m/{ix:05}.mp3"),
                title: format!("{ix:05}"),
                album_artist: "A".into(),
                album: (*album).into(),
                track_no: *track_no,
                ..Default::default()
            })
            .collect();
        store::insert_batch(&mut conn, &rows).unwrap();

        for (ix, (_, grouping, _)) in tracks.iter().enumerate() {
            conn.execute(
                "UPDATE tracks SET grouping = ?1 WHERE id = ?2",
                (grouping, ix as i64 + 1),
            )
            .unwrap();
        }

        let projection = Projection::load_serial(&conn, false).unwrap();
        for row in 0..projection.len() as u32 {
            assert_eq!(projection.resolve(row).title, format!("{row:05}"));
        }
        projection
    }

    /// Rows 0 to 3 are one grouping, 4 is in none, 5 is alone in its own, and 6 to 8 are another
    /// on the next album.
    fn two() -> Projection {
        library(&[
            ("x", "one", 1),
            ("x", "one", 2),
            ("x", "one", 3),
            ("x", "one", 4),
            ("x", "", 5),
            ("x", "alone", 6),
            ("y", "two", 1),
            ("y", "two", 2),
            ("y", "two", 3),
        ])
    }

    fn row(p: &Projection, id: i64) -> Option<u32> {
        let at = p.db_id.iter().position(|&held| held == id)?;
        Some(at as u32)
    }

    fn cut_beside(p: &Projection, picks: &[u32], before: &[u32], after: &[u32]) -> Option<Cut> {
        let ids = |rows: &[u32]| rows.iter().map(|&r| Some(p.db_id[r as usize])).collect();
        let picks: Vec<Option<u32>> = picks.iter().copied().map(Some).collect();
        let beside = Beside {
            before: ids(before),
            after: ids(after),
        };

        cut(p, &picks, || beside, |id| row(p, id))
    }

    /// The rows an add puts in.
    fn added(p: &Projection, picks: &[u32], cut: &Cut, answer: GroupingAdd) -> Vec<u32> {
        cut.steps(answer)
            .into_iter()
            .map(|step| match step {
                Step::Pick(at) => picks[at],
                Step::Other(id) => row(p, id).unwrap(),
            })
            .collect()
    }

    /// The whole grouping, from the track on, and the pick alone.
    fn answers(p: &Projection, picks: &[u32]) -> [Vec<u32>; 3] {
        let cut = cut_beside(p, picks, &[], &[]).expect("part of a grouping");
        [GroupingAdd::Whole, GroupingAdd::Onward, GroupingAdd::Picked]
            .map(|answer| added(p, picks, &cut, answer))
    }

    #[test]
    fn each_answer_adds_what_it_says() {
        let p = two();

        assert_eq!(
            answers(&p, &[1]),
            [vec![0, 1, 2, 3], vec![1, 2, 3], vec![1]]
        );
        assert_eq!(
            answers(&p, &[3]),
            [vec![0, 1, 2, 3], vec![3], vec![3]],
            "nothing comes after the last one"
        );
        assert_eq!(
            answers(&p, &[4, 1, 5]),
            [vec![4, 0, 1, 2, 3, 5], vec![4, 1, 2, 3, 5], vec![4, 1, 5]],
            "where the pick stood"
        );
    }

    #[test]
    fn a_whole_grouping_isnt_cut() {
        let p = two();

        assert_eq!(cut_beside(&p, &[0, 1, 2, 3, 4, 5], &[], &[]), None);
        assert_eq!(cut_beside(&p, &[3, 1, 0, 2], &[], &[]), None, "any order");
        assert_eq!(cut_beside(&p, &[4, 5], &[], &[]), None, "in no grouping");
        assert_eq!(cut_beside(&p, &[], &[], &[]), None);
    }

    #[test]
    fn picked_tracks_of_one_grouping_gather_in_album_order() {
        let p = two();

        assert_eq!(
            answers(&p, &[3, 4, 1]),
            [vec![0, 1, 2, 3, 4], vec![1, 2, 3, 4], vec![3, 4, 1]]
        );
    }

    #[test]
    fn several_groupings_fill_in_together() {
        let p = two();
        let cut = cut_beside(&p, &[7, 2], &[], &[]).unwrap();
        let names: Vec<&str> = cut.groupings.iter().map(|part| &*part.name).collect();
        assert_eq!(names, ["two", "one"]);
        assert_eq!(cut.groupings[0].album, "y");
        assert_eq!(
            cut.groupings[0].tracks,
            [(p.db_id[6], false), (p.db_id[7], true), (p.db_id[8], false)]
        );
        assert_eq!(cut.others(GroupingAdd::Whole).len(), 5);
        assert!(cut.others(GroupingAdd::Picked).is_empty());

        assert_eq!(
            answers(&p, &[7, 2]),
            [vec![6, 7, 8, 0, 1, 2, 3], vec![7, 8, 2, 3], vec![7, 2]]
        );
        assert_eq!(
            answers(&p, &[8, 7, 6, 2])[0],
            [8, 7, 6, 0, 1, 2, 3],
            "a whole one stays as it was picked"
        );
    }

    #[test]
    fn a_track_picked_twice_goes_in_twice() {
        let p = two();

        assert_eq!(
            answers(&p, &[1, 1]),
            [vec![0, 1, 2, 3, 1], vec![1, 2, 3, 1], vec![1, 1]]
        );
    }

    #[test]
    fn tracks_next_to_the_add_dont_go_in_again() {
        let p = two();

        assert_eq!(cut_beside(&p, &[3], &[2, 1, 0], &[]), None);
        assert_eq!(cut_beside(&p, &[0], &[], &[1, 2, 3]), None);
        assert_eq!(cut_beside(&p, &[1], &[0], &[2, 3]), None);

        let cut = cut_beside(&p, &[2], &[1, 4], &[]).unwrap();
        assert_eq!(added(&p, &[2], &cut, GroupingAdd::Whole), [0, 2, 3]);
        assert_eq!(added(&p, &[2], &cut, GroupingAdd::Onward), [2, 3]);
    }

    #[test]
    fn tracks_further_off_dont_count_as_next_to_it() {
        let p = two();
        let others = |picks: &[u32], before: &[u32], after: &[u32]| {
            let cut = cut_beside(&p, picks, before, after).unwrap();
            cut.others(GroupingAdd::Whole).len()
        };

        assert_eq!(others(&[3], &[4, 2, 1, 0], &[]), 3);
        assert_eq!(others(&[4, 3], &[2, 1, 0], &[]), 3);
        assert_eq!(others(&[0, 4], &[], &[1, 2, 3]), 3);
    }

    #[test]
    fn a_track_the_library_doesnt_have_passes_through() {
        let p = two();
        let beside = Beside {
            before: vec![None, Some(p.db_id[0])],
            ..Default::default()
        };

        let cut = cut(&p, &[None, Some(1), None], || beside, |id| row(&p, id)).unwrap();
        assert_eq!(
            cut.steps(GroupingAdd::Onward),
            [
                Step::Pick(0),
                Step::Pick(1),
                Step::Other(p.db_id[2]),
                Step::Other(p.db_id[3]),
                Step::Pick(2),
            ]
        );
    }

    #[test]
    fn another_rip_of_the_album_stays_out() {
        let p = library(&[
            ("x", "one", 1),
            ("x", " one ", 2),
            ("x", "one", 1),
            ("x", "one", 2),
        ]);

        assert_eq!(answers(&p, &[0])[0], [0, 1]);
        assert_eq!(answers(&p, &[3])[0], [2, 3]);
    }
    #[test]
    fn one_value_on_whole_albums_shows_as_wide() {
        let mut tracks = vec![("m", "medley", 1), ("m", "medley", 2), ("m", "", 3)];
        for album in ["a", "b", "c"] {
            tracks.extend([(album, "Rock", 1), (album, " Rock ", 2)]);
        }
        tracks.push(("", "Rock", 0));
        let p = library(&tracks);

        let tag = |name: &str, albums, tracks| TagUse {
            name: name.into(),
            albums,
            tracks,
        };
        assert_eq!(tag_uses(&p), [tag("Rock", 3, 7), tag("medley", 1, 2)]);

        // The rest of the album is all it can add, never the other albums.
        assert_eq!(answers(&p, &[3])[0], [3, 4]);
        assert_eq!(cut_beside(&p, &[3, 4], &[], &[]), None, "a whole album");

        assert!(tag_uses(&library(&[("x", "", 1)])).is_empty());
    }

    #[test]
    fn the_tags_shown_are_the_widest_and_the_narrowest() {
        let uses: Vec<TagUse> = (0..9)
            .map(|ix| TagUse {
                name: ix.to_string(),
                albums: 9 - ix,
                tracks: 9,
            })
            .collect();
        let shown = |cap| -> Vec<&str> {
            let shown = telling(&uses, cap);
            shown.into_iter().map(|tag| &*tag.name).collect()
        };

        assert_eq!(shown(5), ["0", "1", "2", "7", "8"]);
        assert_eq!(shown(9).len(), 9);
    }

    /// Measures the reads an add does on the UI thread.
    #[test]
    #[ignore]
    fn sixty_thousand_tracks() {
        let names: Vec<(String, String)> = (0..60_000)
            .map(|ix| (format!("album {}", ix / 12), format!("g {}", ix / 12 % 400)))
            .collect();
        let tracks: Vec<(&str, &str, u16)> = names
            .iter()
            .enumerate()
            .map(|(ix, (album, grouping))| (&**album, &**grouping, ix as u16 % 12 + 1))
            .collect();
        let p = library(&tracks);

        let from = std::time::Instant::now();
        assert!(cut_beside(&p, &[30_000], &[], &[]).is_some());
        let cut = from.elapsed();

        let from = std::time::Instant::now();
        assert_eq!(tag_uses(&p).len(), 400);
        println!("cut {cut:?}, tags {:?}", from.elapsed());
    }
}
