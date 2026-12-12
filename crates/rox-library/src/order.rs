use std::cmp::Ordering;
use std::sync::Arc;
use std::sync::atomic::Ordering as Atomic;

use rayon::prelude::*;
use serde::{Deserialize, Deserializer, Serialize};

use crate::projection::{Projection, SortKey};
use crate::year::Date;

/// What a list holds: tracks, or tracks gathered into albums, artists, genres, years or
/// composers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Track,
    Album,
    Artist,
    Genre,
    Year,
    Composer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sort {
    pub key: SortKey,
    #[serde(default, skip_serializing_if = "is_false")]
    pub descending: bool,
}

fn is_false(flag: &bool) -> bool {
    !*flag
}

impl Sort {
    pub fn flipped(self) -> Self {
        Self {
            descending: !self.descending,
            ..self
        }
    }
}

/// Sorts applied in turn, the first one leading. Whatever the whole list leaves tied stays
/// in base order, and the empty list is base order itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Order(Vec<Sort>);

impl<'de> Deserialize<'de> for Order {
    // A sort naming a key this build doesn't have is dropped, so one entry it can't read
    // doesn't cost the panel the rest of its config.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let sorts = Vec::<serde_json::Value>::deserialize(deserializer)?;

        Ok(Self(
            sorts
                .into_iter()
                .filter_map(|sort| serde_json::from_value(sort).ok())
                .collect(),
        ))
    }
}

impl FromIterator<Sort> for Order {
    fn from_iter<I: IntoIterator<Item = Sort>>(sorts: I) -> Self {
        Self(sorts.into_iter().collect())
    }
}

impl Order {
    pub fn by(key: SortKey, descending: bool) -> Self {
        Self(vec![Sort { key, descending }])
    }

    pub fn of(choice: &Choice) -> Self {
        let mut sorts = choice.keys.iter().map(|&key| Sort {
            key,
            descending: false,
        });
        let leading = sorts.next().map(|sort| Sort {
            descending: descends_first(sort.key),
            ..sort
        });

        Self(leading.into_iter().chain(sorts).collect())
    }

    pub fn is_base(&self) -> bool {
        self.0.is_empty()
    }

    pub fn sorts(&self) -> &[Sort] {
        &self.0
    }

    /// The sort that leads, which on the empty list is the leading key of `kind`'s first
    /// choice, ascending. `None` for a kind with no choices.
    pub fn leading(&self, kind: Kind) -> Option<Sort> {
        self.0.first().copied().or_else(|| {
            let key = *choices(kind).first()?.keys.first()?;

            Some(Sort {
                key,
                descending: false,
            })
        })
    }

    /// The same order with its leading sort turned round.
    pub fn flipped(&self, kind: Kind) -> Self {
        let Some(leading) = self.leading(kind) else {
            return self.clone();
        };
        let rest = self.0.iter().skip(1).copied();

        Self(std::iter::once(leading.flipped()).chain(rest).collect())
    }

    /// Which of `kind`'s choices these keys are, whatever their directions.
    pub fn choice(&self, kind: Kind) -> Option<usize> {
        let list = choices(kind);
        if self.0.is_empty() {
            return (!list.is_empty()).then_some(0);
        }

        list.iter().position(|choice| {
            choice.keys.len() == self.0.len()
                && choice
                    .keys
                    .iter()
                    .zip(&self.0)
                    .all(|(key, sort)| *key == sort.key)
        })
    }
}

/// One entry in a kind's list of orders: the keys it sorts by, the leading one first.
#[derive(Debug, PartialEq, Eq)]
pub struct Choice {
    pub keys: &'static [SortKey],
}

const fn choice(keys: &'static [SortKey]) -> Choice {
    Choice { keys }
}

const ALBUM_CHOICES: &[Choice] = &[
    choice(&[SortKey::AlbumArtist]),
    choice(&[SortKey::AlbumArtist, SortKey::Year]),
    choice(&[SortKey::Album]),
    choice(&[SortKey::Year]),
    choice(&[SortKey::Added]),
    choice(&[SortKey::LastPlayed]),
    choice(&[SortKey::Plays]),
    choice(&[SortKey::Rating]),
    choice(&[SortKey::Duration]),
    choice(&[SortKey::Tracks]),
];

const ARTIST_CHOICES: &[Choice] = &[
    choice(&[SortKey::AlbumArtist]),
    choice(&[SortKey::Added]),
    choice(&[SortKey::LastPlayed]),
    choice(&[SortKey::Plays]),
    choice(&[SortKey::Albums]),
    choice(&[SortKey::Tracks]),
    choice(&[SortKey::Duration]),
];

/// The orders a list of `kind` offers, the first being its base order. Albums and artists
/// have them.
pub fn choices(kind: Kind) -> &'static [Choice] {
    match kind {
        Kind::Album => ALBUM_CHOICES,

        Kind::Artist => ARTIST_CHOICES,

        Kind::Track | Kind::Genre | Kind::Year | Kind::Composer => &[],
    }
}

/// Whether picking `key` starts with its largest value: the newest, the most played, the
/// highest rated.
pub fn descends_first(key: SortKey) -> bool {
    matches!(
        key,
        SortKey::Added
            | SortKey::LastPlayed
            | SortKey::Plays
            | SortKey::Rating
            | SortKey::Tracks
            | SortKey::Albums
    )
}

/// The value a row or a unit has when its key is missing: no date, no name, unrated,
/// never played. It sorts last in both directions.
pub const UNKNOWN: u64 = u64::MAX;

pub fn compare(a: u64, b: u64, descending: bool) -> Ordering {
    match (a == UNKNOWN, b == UNKNOWN) {
        (true, true) => Ordering::Equal,

        (true, false) => Ordering::Greater,

        (false, true) => Ordering::Less,

        (false, false) if descending => b.cmp(&a),

        (false, false) => a.cmp(&b),
    }
}

pub fn pack_date(year: u16, month: u8, day: u8) -> u64 {
    if year == 0 {
        return UNKNOWN;
    }

    (year as u64) << 16 | (month as u64) << 8 | day as u64
}

fn unpack_date(packed: u64) -> Date {
    Date {
        year: (packed >> 16) as u16,
        month: (packed >> 8) as u8,
        day: packed as u8,
    }
}

/// A unit's value under one key, for showing beside an order.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Name(String),
    Date(Date),
    /// Unix seconds.
    Time(i64),
    Count(u64),
    Milliseconds(u64),
    /// On the stored scale, where 100 is five stars.
    Rating(u8),
}

/// One unit's share of a cut: which unit, and where its rows are in the cut's row list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub unit: u32,
    pub start: usize,
    pub len: u32,
}

/// The albums or the artists of one canonical order. Unit `n` is the `n`th in base order,
/// so comparing two unit numbers compares their places in it.
pub struct Units {
    start: Vec<u32>,
    albums: Vec<u32>,
    date: Vec<u64>,
    added: Vec<i64>,
    length_ms: Vec<u64>,
}

impl Units {
    fn new() -> Self {
        Self {
            start: vec![0],
            albums: Vec::new(),
            date: Vec::new(),
            added: Vec::new(),
            length_ms: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.date.len()
    }

    pub fn is_empty(&self) -> bool {
        self.date.is_empty()
    }

    fn open(&mut self, at: usize) {
        if !self.is_empty() {
            self.start.push(at as u32);
        }

        self.albums.push(0);
        self.date.push(UNKNOWN);
        self.added.push(0);
        self.length_ms.push(0);
    }

    fn take(&mut self, p: &Projection, row: usize) {
        let unit = self.date.len() - 1;

        self.date[unit] = self.date[unit].min(pack_date(p.year[row], p.month[row], p.day[row]));
        self.added[unit] = self.added[unit].max(p.added[row]);
        self.length_ms[unit] += p.duration_ms[row] as u64;
    }

    fn finish(&mut self, end: usize) {
        if !self.is_empty() {
            self.start.push(end as u32);
        }
    }

    fn range(&self, unit: u32) -> std::ops::Range<usize> {
        let unit = unit as usize;

        self.start[unit] as usize..self.start[unit + 1] as usize
    }

    fn heap_bytes(&self) -> usize {
        self.start.capacity() * 4
            + self.albums.capacity() * 4
            + self.date.capacity() * 8
            + self.added.capacity() * 8
            + self.length_ms.capacity() * 8
    }
}

/// The albums and artists of a library, cut from its canonical order, with what each one
/// adds up to: its earliest release date, its latest arrival, its length, its counts. An
/// album is a run of rows sharing an album artist and an album name, an artist a run
/// sharing the album artist.
pub struct Index {
    order: Arc<Vec<u32>>,
    albums: Units,
    artists: Units,
}

impl Index {
    /// `order` has to be `p`'s canonical order: the cut relies on an album's rows being
    /// adjacent in it.
    pub fn build(p: &Projection, order: Arc<Vec<u32>>) -> Self {
        let mut albums = Units::new();
        let mut artists = Units::new();
        let mut last: Option<(u32, u32)> = None;

        for (at, &row) in order.iter().enumerate() {
            let row = row as usize;
            let key = (p.album_artist[row], p.album[row]);
            let new_album = last != Some(key);

            if last.is_none_or(|(artist, _)| artist != key.0) {
                artists.open(at);
            }

            if new_album {
                albums.open(at);
                *artists.albums.last_mut().unwrap() += 1;
            }

            albums.take(p, row);
            artists.take(p, row);
            last = Some(key);
        }

        albums.finish(order.len());
        artists.finish(order.len());

        Self {
            order,
            albums,
            artists,
        }
    }

    /// The canonical order the units were cut from.
    pub fn order(&self) -> &Arc<Vec<u32>> {
        &self.order
    }

    /// The units of `kind`. Tracks aren't units, and genres, years and composers have none
    /// here.
    pub fn units(&self, kind: Kind) -> Option<&Units> {
        match kind {
            Kind::Album => Some(&self.albums),

            Kind::Artist => Some(&self.artists),

            Kind::Track | Kind::Genre | Kind::Year | Kind::Composer => None,
        }
    }

    pub fn len(&self, kind: Kind) -> usize {
        self.units(kind).map_or(0, Units::len)
    }

    /// A unit's rows, in base order.
    pub fn rows(&self, kind: Kind, unit: u32) -> &[u32] {
        match self.units(kind) {
            Some(units) => &self.order[units.range(unit)],

            None => &[],
        }
    }

    /// The rows `hit` marks, in base order, and the run of them each unit has. Every row
    /// is taken when there's no `hit`, and the row list is then the canonical order itself.
    pub fn cut(&self, kind: Kind, hit: Option<&[bool]>) -> (Arc<Vec<u32>>, Vec<Run>) {
        let Some(units) = self.units(kind) else {
            return (Arc::new(Vec::new()), Vec::new());
        };

        let Some(hit) = hit else {
            let runs = (0..units.len() as u32)
                .map(|unit| {
                    let range = units.range(unit);

                    Run {
                        unit,
                        start: range.start,
                        len: range.len() as u32,
                    }
                })
                .collect();

            return (self.order.clone(), runs);
        };

        let mut rows = Vec::new();
        let mut runs = Vec::new();

        for unit in 0..units.len() as u32 {
            let start = rows.len();
            rows.extend(
                self.order[units.range(unit)]
                    .iter()
                    .copied()
                    .filter(|&row| hit[row as usize]),
            );

            if rows.len() > start {
                runs.push(Run {
                    unit,
                    start,
                    len: (rows.len() - start) as u32,
                });
            }
        }

        (Arc::new(rows), runs)
    }

    /// Sorts whatever names a unit of `kind` by `order`. A sort on a key the kind has no
    /// value for is skipped.
    pub fn sort_by<T: Send>(
        &self,
        p: &Projection,
        kind: Kind,
        order: &Order,
        items: &mut [T],
        unit: impl Fn(&T) -> u32 + Sync,
    ) {
        let levels: Vec<(Vec<u64>, bool)> = order
            .sorts()
            .iter()
            .filter_map(|sort| Some((self.column(p, kind, sort.key)?, sort.descending)))
            .collect();

        items.par_sort_unstable_by(|a, b| {
            let (a, b) = (unit(a), unit(b));

            for (column, descending) in &levels {
                let ord = compare(column[a as usize], column[b as usize], *descending);
                if ord != Ordering::Equal {
                    return ord;
                }
            }

            a.cmp(&b)
        });
    }

    /// The first `count` different values the library's units of `kind` have under
    /// `sort`, in its order. Units with no value are left out, and two times on the same
    /// day count as one value.
    pub fn examples(&self, p: &Projection, kind: Kind, sort: Sort, count: usize) -> Vec<Value> {
        let Some(column) = self.column(p, kind, sort.key) else {
            return Vec::new();
        };
        let grain = match sort.key {
            SortKey::Added | SortKey::LastPlayed => SECONDS_PER_DAY,

            _ => 1,
        };
        let coarse = |unit: usize| column[unit] / grain;

        let mut out = Vec::new();
        let mut shown: Option<u64> = None;

        while out.len() < count {
            let next = (0..column.len())
                .filter(|&unit| column[unit] != UNKNOWN)
                .filter(|&unit| {
                    shown.is_none_or(|shown| {
                        compare(shown, coarse(unit), sort.descending) == Ordering::Less
                    })
                })
                .min_by(|&a, &b| compare(column[a], column[b], sort.descending));
            let Some(unit) = next else {
                break;
            };

            out.push(self.value(p, kind, sort.key, unit as u32, column[unit]));
            shown = Some(coarse(unit));
        }

        out
    }

    /// What every unit of `kind` has under `key`, by unit number: `UNKNOWN`, or a number
    /// that orders the way the key does. `None` when the kind has no such key.
    ///
    /// A unit's date is its earliest track's, its arrival its latest track's, and its
    /// last play its latest. Plays, length and the counts are sums. Its rating is the mean
    /// of its rated tracks.
    fn column(&self, p: &Projection, kind: Kind, key: SortKey) -> Option<Vec<u64>> {
        let units = self.units(kind)?;

        let column = match key {
            SortKey::AlbumArtist => self.names(units, p.album_artist_ranks(), &p.album_artist),

            SortKey::Album if kind == Kind::Album => self.names(units, p.album_ranks(), &p.album),

            SortKey::Year => units.date.clone(),

            SortKey::Added => units
                .added
                .iter()
                .map(|&at| if at > 0 { at as u64 } else { UNKNOWN })
                .collect(),

            SortKey::Duration => units.length_ms.clone(),

            SortKey::Tracks => (0..units.len() as u32)
                .map(|unit| units.range(unit).len() as u64)
                .collect(),

            SortKey::Albums if kind == Kind::Artist => {
                units.albums.iter().map(|&n| n as u64).collect()
            }

            SortKey::Plays => self.fold(units, |rows| {
                rows.iter()
                    .map(|&row| p.plays[row as usize].load(Atomic::Relaxed) as u64)
                    .sum()
            }),

            SortKey::LastPlayed => self.fold(units, |rows| {
                let latest = rows
                    .iter()
                    .map(|&row| p.last_played[row as usize].load(Atomic::Relaxed))
                    .max()
                    .unwrap_or(0);

                if latest == 0 { UNKNOWN } else { latest as u64 }
            }),

            SortKey::Rating => self.fold(units, |rows| {
                let (sum, rated) = rows
                    .iter()
                    .map(|&row| p.rating[row as usize].load(Atomic::Relaxed) as u64)
                    .filter(|&rating| rating > 0)
                    .fold((0, 0), |(sum, rated), rating| (sum + rating, rated + 1));

                (sum * RATING_SCALE).checked_div(rated).unwrap_or(UNKNOWN)
            }),

            _ => return None,
        };

        Some(column)
    }

    fn names(&self, units: &Units, rank: &[u32], column: &[u32]) -> Vec<u64> {
        (0..units.len())
            .map(|unit| {
                let row = self.order[units.start[unit] as usize] as usize;

                match rank[column[row] as usize] {
                    NO_RANK => UNKNOWN,

                    rank => rank as u64,
                }
            })
            .collect()
    }

    fn fold(&self, units: &Units, value: impl Fn(&[u32]) -> u64 + Sync) -> Vec<u64> {
        (0..units.len() as u32)
            .into_par_iter()
            .map(|unit| value(&self.order[units.range(unit)]))
            .collect()
    }

    fn value(&self, p: &Projection, kind: Kind, key: SortKey, unit: u32, raw: u64) -> Value {
        let first = self.rows(kind, unit).first().copied().unwrap_or(0) as usize;

        match key {
            SortKey::AlbumArtist => {
                Value::Name(p.album_artists.strings[p.album_artist[first] as usize].clone())
            }

            SortKey::Album => Value::Name(p.albums.strings[p.album[first] as usize].clone()),

            SortKey::Year => Value::Date(unpack_date(raw)),

            SortKey::Added | SortKey::LastPlayed => Value::Time(raw as i64),

            SortKey::Duration => Value::Milliseconds(raw),

            SortKey::Rating => Value::Rating((raw as f32 / RATING_SCALE as f32).round() as u8),

            _ => Value::Count(raw),
        }
    }

    pub fn heap_bytes(&self) -> usize {
        self.albums.heap_bytes() + self.artists.heap_bytes()
    }
}

/// A mean rating is compared as an integer this many times the mean, so two albums a
/// thousandth of a point apart still sort apart.
const RATING_SCALE: u64 = 1000;

const SECONDS_PER_DAY: u64 = 86_400;

/// The rank of a symbol with no name.
pub const NO_RANK: u32 = u32::MAX;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TrackRow, listens, store};

    struct Song {
        artist: &'static str,
        album: &'static str,
        no: u16,
        date: (u16, u8, u8),
        rating: u8,
        seconds: u32,
    }

    fn song(artist: &'static str, album: &'static str, no: u16) -> Song {
        Song {
            artist,
            album,
            no,
            date: (0, 0, 0),
            rating: 0,
            seconds: 60,
        }
    }

    fn library(songs: &[Song]) -> rusqlite::Connection {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();

        let rows: Vec<TrackRow> = songs
            .iter()
            .enumerate()
            .map(|(i, song)| TrackRow {
                remote_url: String::new(),
                remote_live: false,
                title_sort: String::new(),
                artist_sort: String::new(),
                album_artist_sort: String::new(),
                album_sort: String::new(),
                sub: 0,
                cue: None,
                path: format!("/m/{i}.flac"),
                title: format!("Track {i}"),
                artist: song.artist.into(),
                album_artist: song.artist.into(),
                album: song.album.into(),
                genre: String::new(),
                comment: String::new(),
                composer: String::new(),
                recording_id: String::new(),
                isrc: String::new(),
                month: song.date.1,
                day: song.date.2,
                year: song.date.0,
                disc_no: 1,
                track_no: song.no,
                duration_ms: song.seconds * 1000,
                codec: String::new(),
                bitrate_kbps: 0,
                sample_rate_hz: 0,
                bit_depth: 0,
                rating: song.rating,
                replay_gain: Default::default(),
                bpm: None,
                size: 0,
                mtime: 0,
            })
            .collect();
        store::insert_batch(&mut conn, &rows).unwrap();

        conn
    }

    fn listen(conn: &rusqlite::Connection, path: &str, at: i64) {
        let listen = listens::listen_for_path(conn, path, at).unwrap().unwrap();
        listens::append(conn, &listen).unwrap();
    }

    fn indexed(conn: &rusqlite::Connection) -> (Projection, Index) {
        let p = Projection::load_serial(conn, true).unwrap();
        let index = Index::build(&p, Arc::new(p.sort_canonical()));

        (p, index)
    }

    fn names(p: &Projection, index: &Index, kind: Kind, units: &[u32]) -> Vec<String> {
        units
            .iter()
            .map(|&unit| {
                let row = index.rows(kind, unit)[0] as usize;

                match kind {
                    Kind::Artist => p.album_artists.strings[p.album_artist[row] as usize].clone(),

                    _ => p.albums.strings[p.album[row] as usize].clone(),
                }
            })
            .collect()
    }

    fn sorted(p: &Projection, index: &Index, kind: Kind, order: &Order) -> Vec<String> {
        let mut units: Vec<u32> = (0..index.len(kind) as u32).collect();
        index.sort_by(p, kind, order, &mut units, |&unit| unit);

        names(p, index, kind, &units)
    }

    fn shelf() -> Vec<Song> {
        vec![
            Song {
                date: (1999, 3, 1),
                rating: 80,
                ..song("Beta", "Second", 1)
            },
            Song {
                date: (1999, 2, 1),
                seconds: 200,
                ..song("Beta", "Second", 2)
            },
            Song {
                date: (1999, 2, 14),
                rating: 100,
                ..song("Beta", "First", 1)
            },
            Song {
                date: (2010, 0, 0),
                rating: 40,
                ..song("Alpha", "Only", 1)
            },
            song("Alpha", "Undated", 1),
            song("", "Nameless", 1),
        ]
    }

    #[test]
    fn the_cut_follows_base_order_and_counts_what_each_unit_holds() {
        let conn = library(&shelf());
        let (p, index) = indexed(&conn);

        let albums: Vec<u32> = (0..index.len(Kind::Album) as u32).collect();
        assert_eq!(
            names(&p, &index, Kind::Album, &albums),
            ["Only", "Undated", "First", "Second", "Nameless"],
            "by artist then album, the artist with no name last"
        );

        let artists: Vec<u32> = (0..index.len(Kind::Artist) as u32).collect();
        assert_eq!(
            names(&p, &index, Kind::Artist, &artists),
            ["Alpha", "Beta", ""]
        );

        assert_eq!(
            index.column(&p, Kind::Artist, SortKey::Albums).unwrap(),
            [2, 2, 1]
        );
        assert_eq!(
            index.column(&p, Kind::Artist, SortKey::Tracks).unwrap(),
            [2, 3, 1]
        );
        assert_eq!(
            index.column(&p, Kind::Album, SortKey::Tracks).unwrap(),
            [1, 1, 1, 2, 1]
        );
        assert_eq!(index.column(&p, Kind::Album, SortKey::Albums), None);
        assert_eq!(index.rows(Kind::Album, 3).len(), 2);
    }

    #[test]
    fn a_unit_with_no_value_is_last_in_both_directions() {
        let conn = library(&shelf());
        let (p, index) = indexed(&conn);

        assert_eq!(
            sorted(&p, &index, Kind::Album, &Order::by(SortKey::Year, false)),
            ["Second", "First", "Only", "Undated", "Nameless"],
            "an album dates from its earliest track, month and day included"
        );
        assert_eq!(
            sorted(&p, &index, Kind::Album, &Order::by(SortKey::Year, true)),
            ["Only", "First", "Second", "Undated", "Nameless"],
        );

        assert_eq!(
            sorted(
                &p,
                &index,
                Kind::Album,
                &Order::by(SortKey::AlbumArtist, true)
            ),
            ["First", "Second", "Only", "Undated", "Nameless"],
            "artists turn round, their albums stay in base order, no name stays last"
        );

        assert_eq!(
            sorted(&p, &index, Kind::Album, &Order::by(SortKey::Rating, true)),
            ["First", "Second", "Only", "Undated", "Nameless"],
            "the mean of the rated tracks, so Second's unrated track doesn't halve its 80"
        );
        assert_eq!(
            sorted(&p, &index, Kind::Album, &Order::by(SortKey::Rating, false))[..3],
            ["Only", "Second", "First"],
        );
    }

    #[test]
    fn a_second_sort_breaks_the_ties_of_the_first() {
        let conn = library(&[
            Song {
                date: (2005, 0, 0),
                ..song("Beta", "Late", 1)
            },
            Song {
                date: (2001, 0, 0),
                ..song("Beta", "Early", 1)
            },
            Song {
                date: (2003, 0, 0),
                ..song("Alpha", "Zed", 1)
            },
            Song {
                date: (2002, 0, 0),
                ..song("Alpha", "Able", 1)
            },
        ]);
        let (p, index) = indexed(&conn);
        let by_release = Order::of(&choices(Kind::Album)[1]);

        assert_eq!(
            sorted(&p, &index, Kind::Album, &by_release),
            ["Able", "Zed", "Early", "Late"],
        );
        assert_eq!(
            sorted(&p, &index, Kind::Album, &by_release.flipped(Kind::Album)),
            ["Early", "Late", "Able", "Zed"],
            "only the leading sort turns round"
        );
        assert_eq!(
            sorted(&p, &index, Kind::Album, &Order::default()),
            ["Able", "Zed", "Early", "Late"],
            "the empty order is base order"
        );
    }

    #[test]
    fn plays_add_up_and_the_latest_listen_dates_the_unit() {
        let conn = library(&shelf());
        listen(&conn, "/m/0.flac", 86_400 * 10);
        listen(&conn, "/m/1.flac", 86_400 * 30);
        listen(&conn, "/m/3.flac", 86_400 * 20);
        listen(&conn, "/m/3.flac", 86_400 * 20 + 60);
        listen(&conn, "/m/3.flac", 86_400 * 21);
        let (p, index) = indexed(&conn);

        assert_eq!(
            sorted(&p, &index, Kind::Album, &Order::by(SortKey::Plays, true))[..2],
            ["Only", "Second"],
        );
        assert_eq!(
            sorted(
                &p,
                &index,
                Kind::Album,
                &Order::by(SortKey::LastPlayed, true)
            ),
            ["Second", "Only", "Undated", "First", "Nameless"],
            "the unplayed keep base order after the played"
        );
        assert_eq!(
            sorted(&p, &index, Kind::Artist, &Order::by(SortKey::Plays, false)),
            ["", "Beta", "Alpha"],
            "no plays is a count of zero, which is a value"
        );
    }

    #[test]
    fn examples_are_the_first_different_values() {
        let conn = library(&shelf());
        listen(&conn, "/m/0.flac", 86_400 * 10);
        listen(&conn, "/m/2.flac", 86_400 * 10 + 500);
        listen(&conn, "/m/3.flac", 86_400 * 12);
        let (p, index) = indexed(&conn);
        let sort = |key, descending| Sort { key, descending };

        assert_eq!(
            index.examples(&p, Kind::Album, sort(SortKey::AlbumArtist, false), 3),
            [Value::Name("Alpha".into()), Value::Name("Beta".into())],
            "five albums, two named artists"
        );
        assert_eq!(
            index.examples(&p, Kind::Album, sort(SortKey::Year, true), 2),
            [
                Value::Date(Date {
                    year: 2010,
                    month: 0,
                    day: 0
                }),
                Value::Date(Date {
                    year: 1999,
                    month: 2,
                    day: 14
                }),
            ],
        );
        assert_eq!(
            index.examples(&p, Kind::Album, sort(SortKey::LastPlayed, true), 3),
            [Value::Time(86_400 * 12), Value::Time(86_400 * 10 + 500)],
            "two listens on one day show once"
        );
        assert_eq!(
            index.examples(&p, Kind::Album, sort(SortKey::Rating, true), 1),
            [Value::Rating(100)],
        );
        assert_eq!(
            index.examples(&p, Kind::Artist, sort(SortKey::Duration, true), 1),
            [Value::Milliseconds(320_000)],
        );
        assert_eq!(
            index.examples(&p, Kind::Track, sort(SortKey::Title, false), 3),
            []
        );
    }

    #[test]
    fn a_cut_keeps_the_marked_rows_and_drops_the_emptied_units() {
        let conn = library(&shelf());
        let (p, index) = indexed(&conn);

        let (rows, runs) = index.cut(Kind::Album, None);
        assert!(Arc::ptr_eq(&rows, index.order()));
        assert_eq!(runs.len(), 5);
        assert_eq!(
            runs[3],
            Run {
                unit: 3,
                start: 3,
                len: 2
            }
        );

        let hit: Vec<bool> = (0..p.len())
            .map(|row| p.track_no[row] == 2 || row == 3)
            .collect();
        let (rows, runs) = index.cut(Kind::Album, Some(&hit));
        assert_eq!(*rows, [3, 1]);
        assert_eq!(
            runs,
            [
                Run {
                    unit: 0,
                    start: 0,
                    len: 1
                },
                Run {
                    unit: 3,
                    start: 1,
                    len: 1
                },
            ]
        );
    }

    #[test]
    fn rows_sort_by_every_level_with_the_unknown_last() {
        let conn = library(&shelf());
        let (p, _) = indexed(&conn);
        let all: Vec<u32> = (0..p.len() as u32).collect();

        assert_eq!(
            p.order_rows(&all, &Order::by(SortKey::Year, false)),
            [1, 2, 0, 3, 4, 5],
            "day by day, the undated in canonical order at the end"
        );
        assert_eq!(
            p.order_rows(&all, &Order::by(SortKey::Year, true)),
            [3, 0, 2, 1, 4, 5]
        );

        assert_eq!(
            p.order_rows(&all, &Order::by(SortKey::Rating, false)),
            [3, 0, 2, 4, 1, 5],
            "unrated after the rated"
        );

        let by_artist_then_date = Order::from_iter([
            Sort {
                key: SortKey::AlbumArtist,
                descending: true,
            },
            Sort {
                key: SortKey::Year,
                descending: true,
            },
        ]);
        assert_eq!(p.order_rows(&all, &by_artist_then_date), [0, 2, 1, 3, 4, 5]);
    }

    #[test]
    fn numbers_inside_names_sort_by_size() {
        let conn = library(&[
            song("Band", "Vol. 10", 1),
            song("Band", "Vol. 2", 1),
            song("Band", "Vol. 1", 1),
        ]);
        let (p, index) = indexed(&conn);

        assert_eq!(
            sorted(&p, &index, Kind::Album, &Order::default()),
            ["Vol. 1", "Vol. 2", "Vol. 10"],
        );
        assert_eq!(p.sort_view(&[0, 1, 2], SortKey::Album, true), [0, 1, 2]);
    }

    #[test]
    fn an_order_reads_past_a_key_it_does_not_have() {
        let order: Order = serde_json::from_str(
            r#"[{"key": "Added", "descending": true}, {"key": "Mood"}, {"key": "Album"}]"#,
        )
        .unwrap();

        assert_eq!(
            order.sorts(),
            [
                Sort {
                    key: SortKey::Added,
                    descending: true
                },
                Sort {
                    key: SortKey::Album,
                    descending: false
                },
            ]
        );
        assert_eq!(
            serde_json::to_string(&order).unwrap(),
            r#"[{"key":"Added","descending":true},{"key":"Album"}]"#
        );
        assert_eq!(serde_json::to_string(&Order::default()).unwrap(), "[]");
    }

    #[test]
    fn an_order_names_its_choice_and_its_leading_sort() {
        let base = Order::default();
        assert_eq!(base.choice(Kind::Album), Some(0));
        assert_eq!(
            base.leading(Kind::Album),
            Some(Sort {
                key: SortKey::AlbumArtist,
                descending: false
            })
        );
        assert_eq!(
            base.flipped(Kind::Album),
            Order::by(SortKey::AlbumArtist, true)
        );
        assert_eq!(base.leading(Kind::Track), None);

        for kind in [Kind::Album, Kind::Artist] {
            for (at, choice) in choices(kind).iter().enumerate() {
                let order = Order::of(choice);

                assert_eq!(order.choice(kind), Some(at));
                assert_eq!(order.flipped(kind).choice(kind), Some(at));
                assert_eq!(
                    order.leading(kind).map(|sort| sort.descending),
                    Some(descends_first(choice.keys[0]))
                );
            }
        }

        assert_eq!(Order::by(SortKey::Bpm, false).choice(Kind::Album), None);
    }
}
