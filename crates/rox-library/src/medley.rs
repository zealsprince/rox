//! Tracks of one album that share a Grouping tag, which shuffle can keep together.

use std::collections::{HashMap, HashSet};

use rusqlite::Connection;

use crate::hash::{album_group, fnv1a};
use crate::projection::Projection;
use crate::text_tags::TextTag;

/// Which medley a track is in, and its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Medley {
    pub key: u64,
    /// Disc, track number and id packed in that order, so it sorts in album order and no two
    /// tracks share one.
    pub place: u64,
}

impl Medley {
    /// None for a track with no grouping or no album.
    pub fn of(
        (album_artist, album): (&str, &str),
        grouping: &str,
        (disc, track): (u16, u16),
        id: i64,
    ) -> Option<Medley> {
        let grouping = grouping.trim();
        if grouping.is_empty() {
            return None;
        }

        let mut key = album_group(album_artist, album)?.to_le_bytes().to_vec();
        key.extend_from_slice(grouping.as_bytes());

        Some(Medley {
            key: fnv1a(&key),
            place: u64::from(disc) << 48 | u64::from(track) << 32 | id as u64 & 0xffff_ffff,
        })
    }

    pub fn of_row(projection: &Projection, row: u32) -> Option<Medley> {
        let at = row as usize;
        let grouping = projection.text(TextTag::Grouping, at);
        if grouping.is_empty() {
            return None;
        }

        let track = projection.resolve(row);
        Medley::of(
            (track.album_artist, track.album),
            grouping,
            (track.disc_no, track.track_no),
            projection.db_id[at],
        )
    }

    /// Disc and track number, or None without a track number.
    fn number(self) -> Option<u64> {
        let number = self.place >> 32;
        (number & 0xffff != 0).then_some(number)
    }
}

/// Which of `tracks` belong together, as a number per medley. One that's alone gets None. The
/// second track with a number starts a second copy, so an album listed twice makes two medleys.
pub fn units(tracks: &[Option<Medley>]) -> Vec<Option<u32>> {
    let mut sorted: Vec<(Medley, usize)> = tracks
        .iter()
        .enumerate()
        .filter_map(|(at, medley)| Some(((*medley)?, at)))
        .collect();
    sorted.sort_unstable_by_key(|(medley, at)| (medley.key, medley.place, *at));

    let mut out = vec![None; tracks.len()];
    let mut next = 0;
    for album in sorted.chunk_by(|a, b| a.0.key == b.0.key) {
        let mut copies: Vec<Vec<usize>> = Vec::new();
        let (mut last, mut copy) = (None, 0);
        for &(medley, at) in album {
            let number = medley.number();
            copy = match number.is_some() && number == last {
                true => copy + 1,
                false => 0,
            };
            last = number;

            match copies.get_mut(copy) {
                Some(members) => members.push(at),
                None => copies.push(vec![at]),
            }
        }

        for members in copies.into_iter().filter(|members| members.len() > 1) {
            for at in members {
                out[at] = Some(next);
            }
            next += 1;
        }
    }

    out
}

/// `tracks` as the units shuffle moves: each medley's places in album order, and every other
/// track on its own.
pub fn split(tracks: &[Option<Medley>]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::with_capacity(tracks.len());
    let mut begun: HashMap<u32, usize> = HashMap::new();

    for (at, unit) in units(tracks).into_iter().enumerate() {
        let Some(unit) = unit else {
            out.push(vec![at]);
            continue;
        };

        match begun.get(&unit) {
            Some(&begun) => out[begun].push(at),
            None => {
                begun.insert(unit, out.len());
                out.push(vec![at]);
            }
        }
    }

    for &medley in begun.values() {
        out[medley].sort_by_key(|&at| tracks[at].map(|medley| medley.place));
    }
    out
}

/// The library's whole medley around the track `id`, in album order and from the same source.
/// Empty for a track in none.
pub fn around(conn: &Connection, id: i64) -> rusqlite::Result<Vec<i64>> {
    let grouped: bool = conn
        .prepare_cached("SELECT grouping <> '' AND album <> '' FROM tracks WHERE id = ?1")?
        .query_row([id], |row| row.get(0))?;
    if !grouped {
        return Ok(Vec::new());
    }

    let mut stmt = conn.prepare_cached(
        "SELECT t.id, t.album_artist, t.album, t.grouping, t.disc_no, t.track_no
         FROM tracks p JOIN tracks t
           ON t.album = p.album AND t.album_artist = p.album_artist AND t.source = p.source
         WHERE p.id = ?1 AND t.grouping <> ''
         ORDER BY t.disc_no, t.track_no, t.id",
    )?;
    let (ids, medleys): (Vec<i64>, Vec<Option<Medley>>) = stmt
        .query_map([id], |row| {
            let id = row.get(0)?;
            let (artist, album): (String, String) = (row.get(1)?, row.get(2)?);
            let grouping: String = row.get(3)?;
            let number = (row.get(4)?, row.get(5)?);

            Ok((id, Medley::of((&artist, &album), &grouping, number, id)))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .unzip();

    let units = units(&medleys);
    let own = ids.iter().position(|&member| member == id);
    let Some(own) = own.and_then(|at| units[at]) else {
        return Ok(Vec::new());
    };

    Ok(ids
        .into_iter()
        .zip(units)
        .filter(|(_, unit)| *unit == Some(own))
        .map(|(id, _)| id)
        .collect())
}

/// `ids` with every medley one of them is in played whole from its first track, where that one
/// stood. Tracks `keep` refuses stay out, except those in `ids`.
pub fn fill(conn: &Connection, ids: &[i64], keep: impl Fn(i64, i64) -> bool) -> Vec<i64> {
    let mut placed = HashSet::new();
    let mut out = Vec::with_capacity(ids.len());

    for &id in ids {
        if placed.contains(&id) {
            continue;
        }

        let mut members = around(conn, id).unwrap_or_default();
        members.retain(|&member| member == id || keep(id, member));
        if members.is_empty() {
            members.push(id);
        }
        out.extend(members.into_iter().filter(|&member| placed.insert(member)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TrackRow, store};

    fn medley(album: &str, grouping: &str, track: u16, id: i64) -> Option<Medley> {
        Medley::of(("A", album), grouping, (1, track), id)
    }

    #[test]
    fn a_medley_is_two_tracks_of_one_album_with_one_grouping() {
        let tracks = [
            medley("x", "one", 1, 1),
            medley("x", "", 2, 2),
            medley("x", " one ", 3, 3),
            medley("y", "one", 1, 4),
            medley("x", "alone", 4, 5),
            medley("", "one", 1, 6),
            medley("", "one", 2, 7),
        ];

        assert_eq!(
            units(&tracks),
            [Some(0), None, Some(0), None, None, None, None]
        );
        assert_eq!(
            split(&tracks),
            [vec![0, 2], vec![1], vec![3], vec![4], vec![5], vec![6]]
        );
    }

    #[test]
    fn one_grouping_on_two_albums_is_two_medleys() {
        let tracks = [
            medley("x", "one", 2, 2),
            medley("y", "one", 2, 4),
            medley("y", "one", 1, 3),
            medley("x", "one", 1, 1),
        ];

        assert_eq!(split(&tracks), [vec![3, 0], vec![2, 1]]);
    }

    #[test]
    fn an_album_listed_twice_is_two_medleys() {
        let once = [medley("x", "one", 1, 1), medley("x", "one", 2, 2)];
        assert_eq!(
            split(&[once[0], once[0], once[1], once[1]]),
            [vec![0, 2], vec![1, 3]],
            "the same files"
        );

        let copy = [medley("x", "one", 1, 11), medley("x", "one", 2, 12)];
        assert_eq!(
            split(&[once[0], copy[0], once[1], copy[1]]),
            [vec![0, 2], vec![1, 3]],
            "another rip of it"
        );
    }

    #[test]
    fn tracks_without_a_number_stay_together() {
        let tracks = [medley("x", "one", 0, 2), medley("x", "one", 0, 1)];
        assert_eq!(split(&tracks), [vec![1, 0]]);
    }

    #[test]
    fn a_drawn_track_brings_its_medley() {
        let rows: Vec<TrackRow> = [("one", 3), ("", 2), ("one", 1), ("two", 4), ("one", 5)]
            .into_iter()
            .map(|(grouping, track_no)| {
                let mut row = TrackRow {
                    path: format!("/m/{track_no}.mp3"),
                    album_artist: "A".into(),
                    album: "x".into(),
                    track_no,
                    ..Default::default()
                };
                row.text_tags.set(TextTag::Grouping, grouping);
                row
            })
            .collect();
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &rows).unwrap();
        let id = |track: i64| {
            conn.query_row("SELECT id FROM tracks WHERE track_no = ?1", [track], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        };

        assert_eq!(around(&conn, id(3)).unwrap(), [id(1), id(3), id(5)]);
        assert!(around(&conn, id(2)).unwrap().is_empty());
        assert!(around(&conn, id(4)).unwrap().is_empty(), "alone in its own");

        let drawn = [id(2), id(5), id(4), id(3)];
        assert_eq!(
            fill(&conn, &drawn, |_, _| true),
            [id(2), id(1), id(3), id(5), id(4)]
        );
        assert_eq!(
            fill(&conn, &drawn[..2], |_, member| member != id(1)),
            [id(2), id(3), id(5)],
            "without the one that's refused"
        );
    }
}
