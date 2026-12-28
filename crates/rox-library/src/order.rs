use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::atomic::Ordering as Atomic;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use rayon::prelude::*;
use serde::{Deserialize, Deserializer, Serialize};

use crate::extra_tags::ExtraTag;
use crate::projection::{ComposerNames, Projection, RowView, SortKey, SymTable};
use crate::sort::natural_cmp;
use crate::text_tags::{SHOWN, TextTag};
use crate::year::Date;

mod marks;

pub use marks::Mark;

/// What a list holds: tracks, or tracks gathered into albums, artists, genres, years,
/// composers or the values of a text tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Track,
    Album,
    Artist,
    Genre,
    Year,
    Composer,
    /// Years by the original release date, or a track's own date where it has none.
    OriginalYear,
    ReleaseType,
    Label,
    Media,
    ReleaseCountry,
    Work,
    Grouping,
    Conductor,
    Lyricist,
    Arranger,
    Remixer,
    /// The values of a tag with no projection column. Only a list of one tag's values has this
    /// kind: no headings gather by it and no saved order is for it, so it's never written.
    #[serde(skip)]
    Extra(ExtraTag),
}

impl Kind {
    /// One kind per tag in `TextTag::SHOWN`, in its order.
    pub const TEXTS: [Kind; SHOWN] = [
        Self::ReleaseType,
        Self::Label,
        Self::Media,
        Self::ReleaseCountry,
        Self::Work,
        Self::Grouping,
        Self::Conductor,
        Self::Lyricist,
        Self::Arranger,
        Self::Remixer,
    ];

    pub fn text(self) -> Option<TextTag> {
        let at = Self::TEXTS.iter().position(|&kind| kind == self)?;
        Some(TextTag::SHOWN[at])
    }

    pub fn of_text(tag: TextTag) -> Option<Self> {
        tag.slot().map(|at| Self::TEXTS[at])
    }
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

    /// The sorts this order runs, base order being the keys of `kind`'s first choice, all
    /// ascending.
    pub fn spelled(&self, kind: Kind) -> Self {
        if !self.is_base() {
            return self.clone();
        }

        let keys = choices(kind).first().map(|choice| choice.keys);

        keys.into_iter()
            .flatten()
            .map(|&key| Sort {
                key,
                descending: false,
            })
            .collect()
    }

    /// The same order with its leading sort turned round.
    pub fn flipped(&self, kind: Kind) -> Self {
        let Some(leading) = self.leading(kind) else {
            return self.clone();
        };
        let rest = self.0.iter().skip(1).copied();

        Self(std::iter::once(leading.flipped()).chain(rest).collect())
    }

    /// Base order, when this is the kind's first choice running ascending. Itself otherwise.
    pub fn settled(self, kind: Kind) -> Self {
        let base = choices(kind).first().is_some_and(|choice| {
            choice.keys.len() == self.0.len()
                && choice
                    .keys
                    .iter()
                    .zip(&self.0)
                    .all(|(key, sort)| *key == sort.key && !sort.descending)
        });

        if base { Self::default() } else { self }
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
    choice(&[SortKey::OriginalYear]),
    choice(&[SortKey::Added]),
    choice(&[SortKey::Modified]),
    choice(&[SortKey::Intake]),
    choice(&[SortKey::LastPlayed]),
    choice(&[SortKey::Plays]),
    choice(&[SortKey::Rating]),
    choice(&[SortKey::Duration]),
    choice(&[SortKey::Tracks]),
];

const ARTIST_CHOICES: &[Choice] = &[
    choice(&[SortKey::AlbumArtist]),
    choice(&[SortKey::Year]),
    choice(&[SortKey::Added]),
    choice(&[SortKey::Modified]),
    choice(&[SortKey::Intake]),
    choice(&[SortKey::LastPlayed]),
    choice(&[SortKey::Plays]),
    choice(&[SortKey::Albums]),
    choice(&[SortKey::Tracks]),
    choice(&[SortKey::Duration]),
];

const GENRE_CHOICES: &[Choice] = &[
    choice(&[SortKey::Genre]),
    choice(&[SortKey::Added]),
    choice(&[SortKey::Modified]),
    choice(&[SortKey::Intake]),
    choice(&[SortKey::LastPlayed]),
    choice(&[SortKey::Plays]),
    choice(&[SortKey::Albums]),
    choice(&[SortKey::Tracks]),
    choice(&[SortKey::Duration]),
];

const YEAR_CHOICES: &[Choice] = &[
    choice(&[SortKey::Year]),
    choice(&[SortKey::Added]),
    choice(&[SortKey::Modified]),
    choice(&[SortKey::Intake]),
    choice(&[SortKey::LastPlayed]),
    choice(&[SortKey::Plays]),
    choice(&[SortKey::Albums]),
    choice(&[SortKey::Tracks]),
    choice(&[SortKey::Duration]),
];

const ORIGINAL_YEAR_CHOICES: &[Choice] = &[
    choice(&[SortKey::OriginalYear]),
    choice(&[SortKey::Added]),
    choice(&[SortKey::Modified]),
    choice(&[SortKey::Intake]),
    choice(&[SortKey::LastPlayed]),
    choice(&[SortKey::Plays]),
    choice(&[SortKey::Albums]),
    choice(&[SortKey::Tracks]),
    choice(&[SortKey::Duration]),
];

const COMPOSER_CHOICES: &[Choice] = &[
    choice(&[SortKey::Composer]),
    choice(&[SortKey::Added]),
    choice(&[SortKey::Modified]),
    choice(&[SortKey::Intake]),
    choice(&[SortKey::LastPlayed]),
    choice(&[SortKey::Plays]),
    choice(&[SortKey::Albums]),
    choice(&[SortKey::Tracks]),
    choice(&[SortKey::Duration]),
];

const TRACK_CHOICES: &[Choice] = &[
    choice(&[SortKey::AlbumArtist]),
    choice(&[SortKey::Artist]),
    choice(&[SortKey::Title]),
    choice(&[SortKey::Album]),
    choice(&[SortKey::TrackNo]),
    choice(&[SortKey::Year]),
    choice(&[SortKey::OriginalYear]),
    choice(&[SortKey::Added]),
    choice(&[SortKey::Modified]),
    choice(&[SortKey::Intake]),
    choice(&[SortKey::LastPlayed]),
    choice(&[SortKey::Plays]),
    choice(&[SortKey::Rating]),
    choice(&[SortKey::Duration]),
    choice(&[SortKey::FileName]),
];

static TEXT_LEADS: [SortKey; SHOWN] = SortKey::TEXTS;

/// A text tag's values order as composers do, led by the tag itself.
static TEXT_CHOICES: LazyLock<[Vec<Choice>; SHOWN]> = LazyLock::new(|| {
    std::array::from_fn(|at| value_choices(std::slice::from_ref(&TEXT_LEADS[at])))
});

fn value_choices(lead: &'static [SortKey]) -> Vec<Choice> {
    std::iter::once(choice(lead))
        .chain(COMPOSER_CHOICES[1..].iter().map(|other| choice(other.keys)))
        .collect()
}

/// As a text tag's values, made once per tag asked for and kept, as the tags' names are.
fn extra_choices(tag: ExtraTag) -> &'static [Choice] {
    static MADE: LazyLock<Mutex<HashMap<ExtraTag, &'static [Choice]>>> =
        LazyLock::new(Mutex::default);

    MADE.lock().unwrap().entry(tag).or_insert_with(|| {
        let lead = Box::leak(Box::new([SortKey::Extra(tag)]));

        Box::leak(value_choices(lead).into_boxed_slice())
    })
}

/// The orders a list of `kind` offers, the first being its base order.
pub fn choices(kind: Kind) -> &'static [Choice] {
    match kind {
        Kind::Track => TRACK_CHOICES,

        Kind::Album => ALBUM_CHOICES,

        Kind::Artist => ARTIST_CHOICES,

        Kind::Genre => GENRE_CHOICES,

        Kind::Year => YEAR_CHOICES,

        Kind::Composer => COMPOSER_CHOICES,

        Kind::OriginalYear => ORIGINAL_YEAR_CHOICES,

        crate::text_kinds!() => match kind.text().and_then(TextTag::slot) {
            Some(at) => &TEXT_CHOICES[at],
            None => &[],
        },

        Kind::Extra(tag) => extra_choices(tag),
    }
}

/// Whether a list of `kind` can be sorted by the tags with no projection column. `choices`
/// leaves them out, since which ones there are is the library's to say.
pub fn offers_extras(kind: Kind) -> bool {
    matches!(kind, Kind::Track | Kind::Album)
}

/// Whether units of `kind` have a value under `key`, so a list of them can be sorted by it.
pub fn offers(kind: Kind, key: SortKey) -> bool {
    if matches!(key, SortKey::Extra(_)) && offers_extras(kind) {
        return true;
    }

    choices(kind)
        .iter()
        .any(|choice| choice.keys.contains(&key))
}

/// Every key a list of `kind` can be sorted by, in the order its choices first use them.
pub fn keys(kind: Kind) -> Vec<SortKey> {
    let mut keys = Vec::new();

    for key in choices(kind).iter().flat_map(|choice| choice.keys) {
        if !keys.contains(key) {
            keys.push(*key);
        }
    }

    keys
}

/// Whether picking `key` starts with its largest value: the newest, the most played, the
/// highest rated.
pub fn descends_first(key: SortKey) -> bool {
    matches!(
        key,
        SortKey::Added
            | SortKey::Modified
            | SortKey::Intake
            | SortKey::Lyrics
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
    /// A track's place on its album. Disc 0 is a track with no disc number.
    TrackNumber {
        disc: u16,
        track: u16,
    },
}

/// One of the first things under an order: its name, and what it has under each of the
/// order's keys that isn't its name. A thing with no name or no value has `None` there.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub name: Option<Value>,
    pub values: Vec<Option<Value>>,
}

/// One unit's share of a cut: which unit, and where its rows are in the cut's row list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub unit: u32,
    pub start: usize,
    pub len: u32,
}

/// A way tracks gather into units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cut {
    /// Tracks sharing an album artist and an album name.
    Album,
    /// Tracks sharing an album artist.
    Artist,
    /// Tracks whose album artists read the same once case, accents, spacing and
    /// punctuation are set aside: the headings of a list grouped by artist. A unit goes by
    /// the first of those names, as written.
    ArtistHeading,
    /// Tracks sharing their own artist.
    TrackArtist,
    /// Tracks sharing a genre tag, taken whole.
    Genre,
    /// One unit for each genre a tag names. A track tagged with several is in several.
    GenreTerm,
    Year,
    /// One unit for each composer a tag names. A track with several is in several.
    Composer,
    /// Tracks sharing an original year, or their own year where they have no original date.
    OriginalYear,
    /// One unit for each value a shown text tag holds, split as composers are.
    Text(TextTag),
    /// As `Text`, for a tag with no projection column.
    Extra(ExtraTag),
}

impl Cut {
    const COUNT: usize = 9 + SHOWN;

    /// The cut's place among an index's cuts. An index lists the extra tags' cuts apart, since
    /// a library can have any number of those tags.
    fn index(self) -> Result<usize, ExtraTag> {
        Ok(match self {
            Cut::Album => 0,
            Cut::Artist => 1,
            Cut::ArtistHeading => 2,
            Cut::TrackArtist => 3,
            Cut::Genre => 4,
            Cut::GenreTerm => 5,
            Cut::Year => 6,
            Cut::Composer => 7,
            Cut::OriginalYear => 8,
            Cut::Text(tag) => 9 + tag.slot().unwrap_or(0),
            Cut::Extra(tag) => return Err(tag),
        })
    }

    pub fn kind(self) -> Kind {
        match self {
            Cut::Album => Kind::Album,

            Cut::Artist | Cut::ArtistHeading | Cut::TrackArtist => Kind::Artist,

            Cut::Genre | Cut::GenreTerm => Kind::Genre,

            Cut::Year => Kind::Year,

            Cut::Composer => Kind::Composer,

            Cut::OriginalYear => Kind::OriginalYear,

            Cut::Text(tag) => Kind::of_text(tag).unwrap_or(Kind::Track),

            Cut::Extra(tag) => Kind::Extra(tag),
        }
    }

    /// The cut that headings of `kind` make over a list of tracks.
    pub fn of(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Track => None,

            Kind::Album => Some(Cut::Album),

            Kind::Artist => Some(Cut::ArtistHeading),

            Kind::Genre => Some(Cut::Genre),

            Kind::Year => Some(Cut::Year),

            Kind::Composer => Some(Cut::Composer),

            Kind::OriginalYear => Some(Cut::OriginalYear),

            crate::text_kinds!() => kind.text().map(Cut::Text),

            Kind::Extra(tag) => Some(Cut::Extra(tag)),
        }
    }

    /// Whether a track can be in more than one unit.
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Cut::GenreTerm | Cut::Composer | Cut::Text(_) | Cut::Extra(_)
        )
    }

    /// The values a cut by artist takes its names from.
    pub(crate) fn artists(self, p: &Projection) -> Option<(&[u32], &SymTable)> {
        match self {
            Cut::Artist | Cut::ArtistHeading => Some((&p.album_artist, &p.album_artists)),

            Cut::TrackArtist => Some((&p.artist, &p.artists)),

            _ => None,
        }
    }
}

/// The sorts of an order a cut has values for, each with every unit's number under it.
struct Levels(Vec<(Sort, Vec<u64>)>);

/// Every unit's value under the key a sort was led by, by unit number.
pub struct Figures {
    pub key: SortKey,
    column: Vec<u64>,
}

impl Levels {
    /// A tie on every sort falls to the unit numbers, which run in base order.
    fn compare(&self, a: u32, b: u32) -> Ordering {
        for (sort, column) in &self.0 {
            let ord = compare(column[a as usize], column[b as usize], sort.descending);
            if ord != Ordering::Equal {
                return ord;
            }
        }

        a.cmp(&b)
    }
}

/// Two units by their places in a list of names. A unit with no place comes after every
/// one with a place, and the placeless keep base order, which the unit numbers run in.
fn by_place(places: &[u64], a: u32, b: u32) -> Ordering {
    compare(places[a as usize], places[b as usize], false).then(a.cmp(&b))
}

/// The first `count` of `rows` under `order`, as a list of tracks shows them: each by its
/// title, with what it has under the order's other keys.
pub fn head_rows(p: &Projection, rows: &[u32], order: &Order, count: usize) -> Vec<Shown> {
    p.first_rows(rows, order, count)
        .into_iter()
        .map(|row| shown_row(p, row, order))
        .collect()
}

/// A track as a list of tracks under `order` shows it: by its title, with what it has under
/// the order's other keys.
fn shown_row(p: &Projection, row: u32, order: &Order) -> Shown {
    let others = order
        .sorts()
        .iter()
        .map(|sort| sort.key)
        .filter(|key| *key != SortKey::Title);

    Shown {
        name: named(p.resolve(row).title),
        values: row_values(p, row, others),
    }
}

/// What the track on `row` has under each of `keys`, `None` where it has nothing.
pub fn row_values(
    p: &Projection,
    row: u32,
    keys: impl IntoIterator<Item = SortKey>,
) -> Vec<Option<Value>> {
    let view = p.resolve(row);
    let last_played = p.last_played[row as usize].load(Atomic::Relaxed);

    keys.into_iter()
        .map(|key| match key {
            SortKey::FileName => named(p.file_name.get(row as usize)),

            SortKey::Extra(tag) => named(p.extra(tag, row)),

            key => row_value(&view, last_played, key),
        })
        .collect()
}

fn named(name: &str) -> Option<Value> {
    (!name.is_empty()).then(|| Value::Name(name.to_string()))
}

/// A track's value under one of the keys a list of tracks offers.
fn row_value(view: &RowView<'_>, last_played: u32, key: SortKey) -> Option<Value> {
    match key {
        SortKey::AlbumArtist => named(view.album_artist),

        SortKey::Artist => named(view.artist),

        SortKey::Album => named(view.album),

        SortKey::Year => (view.year > 0).then_some(Value::Date(Date {
            year: view.year,
            month: view.month,
            day: view.day,
        })),

        SortKey::OriginalYear => {
            let date = match view.original_date {
                date if date.year > 0 => date,
                _ => Date {
                    year: view.year,
                    month: view.month,
                    day: view.day,
                },
            };

            (date.year > 0).then_some(Value::Date(date))
        }

        SortKey::Added => (view.added > 0).then_some(Value::Time(view.added)),

        SortKey::Modified => (view.modified > 0).then_some(Value::Time(view.modified)),

        SortKey::Intake => (view.intake > 0).then_some(Value::Time(view.intake)),

        SortKey::LastPlayed => (last_played > 0).then_some(Value::Time(last_played as i64)),

        SortKey::Plays => Some(Value::Count(view.plays as u64)),

        SortKey::Rating => (view.rating > 0).then_some(Value::Rating(view.rating)),

        SortKey::Duration => {
            (view.duration_ms > 0).then_some(Value::Milliseconds(view.duration_ms as u64))
        }

        SortKey::Genre => named(view.genre),

        SortKey::TrackNo => (view.track_no > 0).then_some(Value::TrackNumber {
            disc: view.disc_no,
            track: view.track_no,
        }),

        _ => None,
    }
}

/// Where a unit with no name, or a year with no number, falls among the others.
fn placed(rank: Option<u64>, nameless_last: bool) -> u64 {
    match rank {
        Some(rank) => rank + 1,

        None if nameless_last => u64::MAX,

        None => 0,
    }
}

/// The units of one cut, with what each adds up to: its earliest release date, its latest
/// arrival, its length, its counts. Unit `n` is the `n`th in base order, so comparing two
/// unit numbers compares their places in it.
pub struct Units {
    cut: Cut,
    /// Every unit's rows, one unit after another, each unit's in canonical order.
    rows: Arc<Vec<u32>>,
    /// Whether `rows` is the canonical order itself: by album, and by album artist while no
    /// track has several.
    shares_order: bool,
    start: Vec<u32>,
    key: Vec<u64>,
    /// Which units have no name of their own. An album's two names are ranked apart, so
    /// none is marked.
    nameless: Vec<bool>,
    /// The names of a `GenreTerm` or an `Extra` cut, by key.
    terms: Vec<String>,
    /// The name each album artist heads under, by symbol, for an `ArtistHeading` cut.
    heads: Vec<u32>,
    albums: Vec<u32>,
    date: Vec<u64>,
    /// The earliest original-or-own date of a unit's tracks.
    original: Vec<u64>,
    added: Vec<i64>,
    length_ms: Vec<u64>,
}

impl Units {
    fn build(p: &Projection, order: &Arc<Vec<u32>>, cut: Cut) -> Self {
        let last = p.nameless_last;
        let rank = |rank: u32| placed((rank != NO_RANK).then_some(rank as u64), last);

        let mut terms = Vec::new();
        let mut heads = Vec::new();
        let (rows, start, key, nameless) = match cut {
            Cut::Album => {
                let (start, key) = runs(order, |row| {
                    (p.album_artist[row] as u64) << 32 | p.album[row] as u64
                });
                let nameless = vec![false; key.len()];

                (order.clone(), start, key, nameless)
            }

            // A track by several album artists is under each, so the canonical order's runs no
            // longer hold the units.
            Cut::Artist if p.album_artists.any_joined() => {
                let ranks = p.album_artist_ranks();

                gathered(
                    order,
                    |row, out| {
                        let held = p.album_artists.held(&p.album_artist[row]);
                        out.extend(held.iter().map(|&sym| sym as u64));
                    },
                    |key| rank(ranks[key as usize]),
                    last,
                )
            }

            Cut::Artist => {
                let artists = p.album_artist_ranks();
                let (start, key) = runs(order, |row| p.album_artist[row] as u64);
                let nameless = key
                    .iter()
                    .map(|&key| artists[key as usize] == NO_RANK)
                    .collect();

                (order.clone(), start, key, nameless)
            }

            Cut::ArtistHeading => {
                let artists = p.album_artist_ranks();
                heads = artist_heads(&p.album_artists, artists);

                gathered(
                    order,
                    |row, out| {
                        for &sym in p.album_artists.held(&p.album_artist[row]) {
                            let head = heads[sym as usize] as u64;
                            // Two of a track's names can head under one.
                            if !out.contains(&head) {
                                out.push(head);
                            }
                        }
                    },
                    |key| rank(artists[key as usize]),
                    last,
                )
            }

            Cut::TrackArtist => {
                let ranks = p.artist_ranks();

                gathered(
                    order,
                    |row, out| {
                        let held = p.artists.held(&p.artist[row]);
                        out.extend(held.iter().map(|&sym| sym as u64));
                    },
                    |key| rank(ranks[key as usize]),
                    last,
                )
            }

            Cut::Genre => {
                let ranks = p.genre_ranks();

                gathered(
                    order,
                    |row, out| out.push(p.genre[row] as u64),
                    |key| rank(ranks[key as usize]),
                    last,
                )
            }

            Cut::Year => gathered(
                order,
                |row, out| out.push(p.year[row] as u64),
                |year| placed((year > 0).then_some(year), last),
                last,
            ),

            Cut::OriginalYear => gathered(
                order,
                |row, out| out.push(p.original_or_own(row).year as u64),
                |year| placed((year > 0).then_some(year), last),
                last,
            ),

            Cut::Composer => {
                let names = p.composer_names();

                gathered(
                    order,
                    |row, out| {
                        let held = &names.of[p.composer_sym(row) as usize];
                        out.extend(held.iter().map(|&at| at as u64));
                    },
                    |at| placed((!names.names[at as usize].is_empty()).then_some(at), last),
                    last,
                )
            }

            Cut::Text(tag) => {
                let names = p.text_names(tag);

                gathered(
                    order,
                    |row, out| {
                        let held = &names.of[p.text_sym(tag, row) as usize];
                        out.extend(held.iter().map(|&at| at as u64));
                    },
                    |at| placed((!names.names[at as usize].is_empty()).then_some(at), last),
                    last,
                )
            }

            Cut::Extra(tag) => {
                let column = p.extras().get(tag);
                let values = column.into_iter().flat_map(|column| column.values());
                let names = ComposerNames::of(values.chain([""]), p.fold);
                let none = names.of.len() - 1;

                let gathered = gathered(
                    order,
                    |row, out| {
                        let at = column.and_then(|column| column.place(row as u32));
                        let held = &names.of[at.unwrap_or(none)];
                        out.extend(held.iter().map(|&at| at as u64));
                    },
                    |at| placed((!names.names[at as usize].is_empty()).then_some(at), last),
                    last,
                );
                terms = names.names;

                gathered
            }

            Cut::GenreTerm => {
                let held = GenreTerms::of(p, order);
                let gathered = gathered(
                    order,
                    |row, out| {
                        let ids = &held.of[p.genre[row] as usize];
                        out.extend(ids.iter().map(|&id| id as u64));
                    },
                    |id| placed(held.rank[id as usize], last),
                    last,
                );
                terms = held.names;

                gathered
            }
        };

        let mut units = Self {
            cut,
            shares_order: Arc::ptr_eq(&rows, order),
            rows,
            start,
            key,
            nameless,
            terms,
            heads,
            albums: Vec::new(),
            date: Vec::new(),
            original: Vec::new(),
            added: Vec::new(),
            length_ms: Vec::new(),
        };
        units.tally(p);

        units
    }

    fn tally(&mut self, p: &Projection) {
        let sums: Vec<(u32, u64, i64, u64, u64)> = (0..self.len() as u32)
            .into_par_iter()
            .map(|unit| {
                let mut albums = 0;
                let mut date = UNKNOWN;
                let mut original = UNKNOWN;
                let mut added = 0;
                let mut length_ms = 0;
                let mut last = None;

                for &row in self.rows(unit) {
                    let row = row as usize;
                    let album = (p.album_artist[row], p.album[row]);
                    if last != Some(album) {
                        albums += 1;
                        last = Some(album);
                    }

                    date = date.min(pack_date(p.year[row], p.month[row], p.day[row]));
                    let first = p.original_or_own(row);
                    original = original.min(pack_date(first.year, first.month, first.day));
                    added = added.max(p.added[row]);
                    length_ms += p.duration_ms[row] as u64;
                }

                (albums, date, added, length_ms, original)
            })
            .collect();

        self.albums = sums.iter().map(|sum| sum.0).collect();
        self.date = sums.iter().map(|sum| sum.1).collect();
        self.added = sums.iter().map(|sum| sum.2).collect();
        self.length_ms = sums.iter().map(|sum| sum.3).collect();
        self.original = sums.iter().map(|sum| sum.4).collect();
    }

    pub fn cut(&self) -> Cut {
        self.cut
    }

    pub fn kind(&self) -> Kind {
        self.cut.kind()
    }

    /// Whether a track can be in more than one of these units.
    pub fn repeats(&self, p: &Projection) -> bool {
        self.cut.repeats()
            || self
                .cut
                .artists(p)
                .is_some_and(|(_, names)| names.any_joined())
    }

    /// The key an artist's tracks gather under, in a cut by artist.
    pub(crate) fn artist_key(&self, sym: u32) -> u64 {
        self.heads.get(sym as usize).copied().unwrap_or(sym) as u64
    }

    pub fn len(&self) -> usize {
        self.key.len()
    }

    pub fn is_empty(&self) -> bool {
        self.key.is_empty()
    }

    fn range(&self, unit: u32) -> std::ops::Range<usize> {
        let unit = unit as usize;

        self.start[unit] as usize..self.start[unit + 1] as usize
    }

    /// A unit's rows, in canonical order.
    pub fn rows(&self, unit: u32) -> &[u32] {
        &self.rows[self.range(unit)]
    }

    /// What its tracks share: the two symbols of an album packed together, an artist or
    /// genre symbol, a year, or the place of a name among the cut's own names.
    pub fn key(&self, unit: u32) -> u64 {
        self.key[unit as usize]
    }

    pub fn albums(&self, unit: u32) -> u32 {
        self.albums[unit as usize]
    }

    /// The unit's own name, an album's being the album's. Empty for a unit with none and
    /// for a year.
    pub fn name<'a>(&'a self, p: &'a Projection, unit: u32) -> &'a str {
        let key = self.key(unit);

        match self.cut {
            Cut::Album => &p.albums.strings[key as u32 as usize],

            Cut::Artist | Cut::ArtistHeading => &p.album_artists.strings[key as usize],

            Cut::TrackArtist => &p.artists.strings[key as usize],

            Cut::Genre => &p.genres.strings[key as usize],

            Cut::GenreTerm | Cut::Extra(_) => &self.terms[key as usize],

            Cut::Composer => &p.composer_names().names[key as usize],

            Cut::Text(tag) => &p.text_names(tag).names[key as usize],

            Cut::Year | Cut::OriginalYear => "",
        }
    }

    /// The album by the album artist `artist` called `title`, in a cut by album. Both are
    /// empty for an album with none.
    pub fn album(&self, p: &Projection, artist: &str, title: &str) -> Option<u32> {
        if self.cut != Cut::Album {
            return None;
        }

        let artist = p.album_artists.find(artist, p.fold)?;
        let title = p.albums.find(title, p.fold)?;
        self.keyed((artist as u64) << 32 | title as u64)
            .or_else(|| self.album_led_by(p, artist, title))
    }

    /// The album called `title` whose first of several album artists is `artist`, which is all a
    /// pin holds when it's older than the others in the library.
    fn album_led_by(&self, p: &Projection, artist: u32, title: u32) -> Option<u32> {
        if !p.album_artists.any_joined() {
            return None;
        }

        let at = self.key.iter().position(|&key| {
            let filed = (key >> 32) as u32;
            key as u32 == title && p.album_artists.held(&filed)[0] == artist
        })?;
        Some(at as u32)
    }

    /// The artist called `name`, in a cut by album artist or by track artist.
    pub fn artist(&self, p: &Projection, name: &str) -> Option<u32> {
        let names = match self.cut {
            Cut::Artist => &p.album_artists,
            Cut::TrackArtist => &p.artists,
            _ => return None,
        };

        self.keyed(names.find(name, p.fold)? as u64)
    }

    fn keyed(&self, key: u64) -> Option<u32> {
        let at = self.key.iter().position(|&held| held == key)?;

        Some(at as u32)
    }

    /// The rows `hit` marks, unit after unit in base order, and the run of them each unit
    /// has. Every row is taken when there's no `hit`, and the row list is then the cut's
    /// own, which for albums and artists is the canonical order itself.
    pub fn cut_rows(&self, hit: Option<&[bool]>) -> (Arc<Vec<u32>>, Vec<Run>) {
        let Some(hit) = hit else {
            let runs = (0..self.len() as u32)
                .map(|unit| {
                    let range = self.range(unit);

                    Run {
                        unit,
                        start: range.start,
                        len: range.len() as u32,
                    }
                })
                .collect();

            return (self.rows.clone(), runs);
        };

        self.cut_where(|_, row| hit[row as usize])
    }

    /// The rows `take` keeps of each unit, laid out as `cut_rows` lays them.
    pub fn cut_where(&self, take: impl Fn(u32, u32) -> bool) -> (Arc<Vec<u32>>, Vec<Run>) {
        let mut rows = Vec::new();
        let mut runs = Vec::new();

        for unit in 0..self.len() as u32 {
            let start = rows.len();
            rows.extend(
                self.rows(unit)
                    .iter()
                    .copied()
                    .filter(|&row| take(unit, row)),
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

    /// Sorts whatever names a unit by `order`. A sort on a key the cut has no value for is
    /// skipped.
    pub fn sort_by<T: Send>(
        &self,
        p: &Projection,
        order: &Order,
        items: &mut [T],
        unit: impl Fn(&T) -> u32 + Sync,
    ) {
        let levels = self.levels(p, order);

        items.par_sort_unstable_by(|a, b| levels.compare(unit(a), unit(b)));
    }

    /// Sorts as `sort_by` does, and hands back what the sort is led by when that is a
    /// figure each unit has: not its name, its album artist's or its count of tracks.
    pub fn sort_by_figure<T: Send>(
        &self,
        p: &Projection,
        order: &Order,
        items: &mut [T],
        unit: impl Fn(&T) -> u32 + Sync,
    ) -> Option<Figures> {
        let levels = self.levels(p, order);

        items.par_sort_unstable_by(|a, b| levels.compare(unit(a), unit(b)));

        let (sort, column) = levels.0.into_iter().next()?;
        let named =
            self.names_by(sort.key) || (self.cut, sort.key) == (Cut::Album, SortKey::AlbumArtist);
        if named || sort.key == SortKey::Tracks {
            return None;
        }

        Some(Figures {
            key: sort.key,
            column,
        })
    }

    /// What `unit` has under the key `figures` holds, `None` where it has nothing there.
    pub fn figure(&self, p: &Projection, figures: &Figures, unit: u32) -> Option<Value> {
        let raw = figures.column[unit as usize];

        (raw != UNKNOWN).then(|| self.value(p, figures.key, unit, raw))
    }

    fn levels(&self, p: &Projection, order: &Order) -> Levels {
        Levels(
            order
                .sorts()
                .iter()
                .filter_map(|&sort| Some((sort, self.column(p, sort.key)?)))
                .collect(),
        )
    }

    /// The first `count` units under `order`, as a list shows them. A sort on a key the
    /// cut has no value for is skipped, as it is when the units are sorted.
    pub fn head(&self, p: &Projection, order: &Order, count: usize) -> Vec<Shown> {
        let levels = self.levels(p, order);

        self.first(count, |a, b| levels.compare(a, b))
            .into_iter()
            .map(|unit| Shown {
                name: self.shown_name(p, unit),
                values: levels
                    .0
                    .iter()
                    .filter(|(sort, _)| !self.names_by(sort.key))
                    .map(|(sort, column)| {
                        let raw = column[unit as usize];

                        (raw != UNKNOWN).then(|| self.value(p, sort.key, unit, raw))
                    })
                    .collect(),
            })
            .collect()
    }

    /// The first `count` units as `compare` orders them.
    fn first(&self, count: usize, compare: impl Fn(u32, u32) -> Ordering) -> Vec<u32> {
        let mut units: Vec<u32> = (0..self.len() as u32).collect();

        // Picking the first few out is linear, where sorting every unit to read them off
        // is not.
        if count < units.len() {
            units.select_nth_unstable_by(count, |&a, &b| compare(a, b));
            units.truncate(count);
        }
        units.sort_unstable_by(|&a, &b| compare(a, b));

        units
    }

    /// Every unit's place in `names`, by unit number: `UNKNOWN` for a unit `names` doesn't
    /// have. Names are compared folded, as a search compares them, so a unit keeps its
    /// place when the spelling its tracks agree on changes case or loses an accent. Of two
    /// names that fold alike the first one counts.
    pub fn places(&self, p: &Projection, names: &[String]) -> Vec<u64> {
        let mut place: HashMap<String, u64> = HashMap::with_capacity(names.len());
        for (at, name) in names.iter().enumerate() {
            place.entry(crate::fold::fold(name)).or_insert(at as u64);
        }

        (0..self.len() as u32)
            .map(|unit| {
                let name = self.folded_name(p, unit);
                if name.is_empty() {
                    return UNKNOWN;
                }

                place.get(name.as_ref()).copied().unwrap_or(UNKNOWN)
            })
            .collect()
    }

    /// The unit's own name folded. The projection holds the folded names of the cuts that
    /// gather by one of its symbols.
    fn folded_name<'a>(&'a self, p: &'a Projection, unit: u32) -> Cow<'a, str> {
        let key = self.key(unit);

        match self.cut {
            Cut::Album => Cow::Borrowed(&p.albums.lower[key as u32 as usize]),

            Cut::Artist | Cut::ArtistHeading => Cow::Borrowed(&p.album_artists.lower[key as usize]),

            Cut::TrackArtist => Cow::Borrowed(&p.artists.lower[key as usize]),

            Cut::Genre => Cow::Borrowed(&p.genres.lower[key as usize]),

            Cut::GenreTerm
            | Cut::Composer
            | Cut::Text(_)
            | Cut::Extra(_)
            | Cut::Year
            | Cut::OriginalYear => Cow::Owned(crate::fold::fold(self.name(p, unit))),
        }
    }

    /// Sorts whatever names a unit into an order put together by hand: the units `names`
    /// has, in the order it has them, then every other unit in base order. Returns how
    /// many of the items `names` places, which are the first that many.
    pub fn sort_by_hand<T: Send>(
        &self,
        p: &Projection,
        names: &[String],
        items: &mut [T],
        unit: impl Fn(&T) -> u32 + Sync,
    ) -> usize {
        let places = self.places(p, names);

        items.par_sort_unstable_by(|a, b| by_place(&places, unit(a), unit(b)));
        items.partition_point(|item| places[unit(item) as usize] != UNKNOWN)
    }

    /// The first `count` units of an order put together by hand, each by its name alone.
    pub fn head_by_hand(&self, p: &Projection, names: &[String], count: usize) -> Vec<Shown> {
        let places = self.places(p, names);

        self.first(count, |a, b| by_place(&places, a, b))
            .into_iter()
            .map(|unit| Shown {
                name: self.shown_name(p, unit),
                values: Vec::new(),
            })
            .collect()
    }

    /// Whether a unit's value under `key` is its own name.
    fn names_by(&self, key: SortKey) -> bool {
        self.names_by_text(key)
            || matches!(
                (self.cut, key),
                (Cut::Album, SortKey::Album)
                    | (
                        Cut::Artist | Cut::ArtistHeading | Cut::TrackArtist,
                        SortKey::AlbumArtist | SortKey::Artist
                    )
                    | (Cut::Genre | Cut::GenreTerm, SortKey::Genre)
                    | (Cut::Year, SortKey::Year)
                    | (Cut::OriginalYear, SortKey::OriginalYear)
                    | (Cut::Composer, SortKey::Composer)
            )
    }

    /// Whether this is a tag's cut and `key` sorts by that tag.
    fn names_by_text(&self, key: SortKey) -> bool {
        match (self.cut, key) {
            (Cut::Text(own), key) => key.text() == Some(own),

            (Cut::Extra(own), SortKey::Extra(tag)) => own == tag,

            _ => false,
        }
    }

    /// The row a unit's value of an extra tag is read from: its first track with one, in
    /// canonical order. An album's year and genre are read from its first track too.
    fn tagged(&self, p: &Projection, tag: ExtraTag, unit: u32) -> Option<u32> {
        let column = p.extras().get(tag)?;

        self.rows(unit)
            .iter()
            .copied()
            .find(|&row| column.place(row).is_some())
    }

    fn shown_name(&self, p: &Projection, unit: u32) -> Option<Value> {
        if self.nameless[unit as usize] {
            return None;
        }

        match self.cut {
            Cut::Year | Cut::OriginalYear => Some(Value::Date(Date {
                year: self.key(unit) as u16,
                month: 0,
                day: 0,
            })),

            _ => Some(self.name(p, unit))
                .filter(|name| !name.is_empty())
                .map(|name| Value::Name(name.to_string())),
        }
    }

    /// What every unit has under `key`, by unit number: `UNKNOWN`, or a number that orders
    /// the way the key does. `None` when the cut has no such key.
    ///
    /// A unit's date is its earliest track's, its arrival, its modified date and its intake
    /// its latest track's, and its last play its latest. Plays, length and the counts are sums.
    /// Its rating is the mean of its rated tracks.
    pub fn column(&self, p: &Projection, key: SortKey) -> Option<Vec<u64>> {
        let column = match (self.cut, key) {
            (_, key) if self.names_by_text(key) => self.place_column(),

            (Cut::Album, SortKey::AlbumArtist) => {
                self.ranked(p.album_artist_ranks(), |key| (key >> 32) as usize)
            }

            (Cut::Album, SortKey::Album) => self.ranked(p.album_ranks(), |key| key as u32 as usize),

            (
                Cut::Artist | Cut::ArtistHeading | Cut::TrackArtist,
                SortKey::AlbumArtist | SortKey::Artist,
            )
            | (Cut::Genre | Cut::GenreTerm, SortKey::Genre)
            | (Cut::Year, SortKey::Year)
            | (Cut::OriginalYear, SortKey::OriginalYear)
            | (Cut::Composer, SortKey::Composer) => self.place_column(),

            (_, SortKey::Year) => self.date.clone(),

            (_, SortKey::OriginalYear) => self.original.clone(),

            (_, SortKey::Added) => self
                .added
                .iter()
                .map(|&at| if at > 0 { at as u64 } else { UNKNOWN })
                .collect(),

            (_, SortKey::Modified | SortKey::Intake) => {
                let dates = match key {
                    SortKey::Modified => &p.modified,
                    _ => &p.intake,
                };

                self.fold(|rows| {
                    let latest = rows.iter().map(|&row| dates[row as usize]).max();

                    latest.filter(|&at| at > 0).map_or(UNKNOWN, u64::from)
                })
            }

            (_, SortKey::Duration) => self.length_ms.clone(),

            (_, SortKey::Tracks) => (0..self.len() as u32)
                .map(|unit| self.range(unit).len() as u64)
                .collect(),

            (cut, SortKey::Albums) if cut != Cut::Album => {
                self.albums.iter().map(|&n| n as u64).collect()
            }

            (_, SortKey::Plays) => self.fold(|rows| {
                rows.iter()
                    .map(|&row| p.plays[row as usize].load(Atomic::Relaxed) as u64)
                    .sum()
            }),

            (_, SortKey::LastPlayed) => self.fold(|rows| {
                let latest = rows
                    .iter()
                    .map(|&row| p.last_played[row as usize].load(Atomic::Relaxed))
                    .max()
                    .unwrap_or(0);

                if latest == 0 { UNKNOWN } else { latest as u64 }
            }),

            (_, SortKey::Rating) => self.fold(|rows| {
                let (sum, rated) = rows
                    .iter()
                    .map(|&row| p.rating[row as usize].load(Atomic::Relaxed) as u64)
                    .filter(|&rating| rating > 0)
                    .fold((0, 0), |(sum, rated), rating| (sum + rating, rated + 1));

                (sum * RATING_SCALE).checked_div(rated).unwrap_or(UNKNOWN)
            }),

            (_, SortKey::Extra(tag)) => {
                let ranks = p
                    .extras()
                    .get(tag)
                    .map(|column| column.ranks(p.len(), NO_RANK));

                (0..self.len() as u32)
                    .into_par_iter()
                    .map(|unit| {
                        let row = self.tagged(p, tag, unit);

                        row.zip(ranks.as_ref())
                            .map_or(UNKNOWN, |(row, ranks)| ranks[row as usize] as u64)
                    })
                    .collect()
            }

            _ => return None,
        };

        Some(column)
    }

    /// Units numbered in base order, the nameless ones last: a cut ranked by its own name.
    fn place_column(&self) -> Vec<u64> {
        self.nameless
            .iter()
            .enumerate()
            .map(|(unit, &nameless)| if nameless { UNKNOWN } else { unit as u64 })
            .collect()
    }

    fn ranked(&self, rank: &[u32], symbol: impl Fn(u64) -> usize) -> Vec<u64> {
        self.key
            .iter()
            .map(|&key| match rank[symbol(key)] {
                NO_RANK => UNKNOWN,

                rank => rank as u64,
            })
            .collect()
    }

    fn fold(&self, value: impl Fn(&[u32]) -> u64 + Sync) -> Vec<u64> {
        (0..self.len() as u32)
            .into_par_iter()
            .map(|unit| value(self.rows(unit)))
            .collect()
    }

    fn value(&self, p: &Projection, key: SortKey, unit: u32, raw: u64) -> Value {
        match (self.cut, key) {
            (_, key) if self.names_by_text(key) => Value::Name(self.name(p, unit).to_string()),

            (_, SortKey::Extra(tag)) => {
                let row = self.tagged(p, tag, unit);

                Value::Name(row.map_or("", |row| p.extra(tag, row)).to_string())
            }

            (Cut::Album, SortKey::AlbumArtist) => {
                Value::Name(p.album_artists.strings[(self.key(unit) >> 32) as usize].clone())
            }

            (Cut::Year, SortKey::Year) | (Cut::OriginalYear, SortKey::OriginalYear) => {
                Value::Date(Date {
                    year: self.key(unit) as u16,
                    month: 0,
                    day: 0,
                })
            }

            (_, SortKey::Year | SortKey::OriginalYear) => Value::Date(unpack_date(raw)),

            (
                _,
                SortKey::AlbumArtist
                | SortKey::Artist
                | SortKey::Album
                | SortKey::Genre
                | SortKey::Composer,
            ) => Value::Name(self.name(p, unit).to_string()),

            (_, SortKey::Added | SortKey::Modified | SortKey::Intake | SortKey::LastPlayed) => {
                Value::Time(raw as i64)
            }

            (_, SortKey::Duration) => Value::Milliseconds(raw),

            (_, SortKey::Rating) => Value::Rating((raw as f32 / RATING_SCALE as f32).round() as u8),

            _ => Value::Count(raw),
        }
    }

    pub fn heap_bytes(&self) -> usize {
        let rows = match self.shares_order {
            true => 0,
            false => self.rows.capacity() * 4,
        };

        rows + self.start.capacity() * 4
            + self.key.capacity() * 8
            + self.nameless.capacity()
            + self
                .terms
                .iter()
                .map(|term| term.capacity() + 24)
                .sum::<usize>()
            + self.heads.capacity() * 4
            + self.albums.capacity() * 4
            + self.date.capacity() * 8
            + self.added.capacity() * 8
            + self.length_ms.capacity() * 8
    }
}

/// Where each run of rows sharing a key starts in `order`, with one more entry for the
/// end, and each run's key.
fn runs(order: &[u32], key: impl Fn(usize) -> u64) -> (Vec<u32>, Vec<u64>) {
    let mut start = vec![0];
    let mut keys = Vec::new();

    for (at, &row) in order.iter().enumerate() {
        let key = key(row as usize);

        if keys.last() != Some(&key) {
            if !keys.is_empty() {
                start.push(at as u32);
            }
            keys.push(key);
        }
    }

    if !keys.is_empty() {
        start.push(order.len() as u32);
    }

    (start, keys)
}

type Gathered = (Arc<Vec<u32>>, Vec<u32>, Vec<u64>, Vec<bool>);

/// The album artist each one heads under: the first in name order of those that read the
/// same by letters and digits alone, case and accents folded. A name with neither, or
/// none, heads itself.
fn artist_heads(names: &SymTable, ranks: &[u32]) -> Vec<u32> {
    let mut by_name: Vec<u32> = (0..ranks.len() as u32).collect();
    by_name.sort_unstable_by_key(|&sym| (ranks[sym as usize], sym));

    let mut heads: Vec<u32> = (0..ranks.len() as u32).collect();
    let mut first: HashMap<String, u32> = HashMap::new();
    for sym in by_name {
        let key: String = names.lower[sym as usize]
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect();
        if key.is_empty() || names.is_joined(sym) {
            continue;
        }

        heads[sym as usize] = *first.entry(key).or_insert(sym);
    }

    heads
}

/// Gathers the rows of `order` under every key `keys` gives each, the keys coming in the
/// order `place` puts them. A stable sort keeps a key's rows in the order they came.
fn gathered(
    order: &[u32],
    keys: impl Fn(usize, &mut Vec<u64>),
    place: impl Fn(u64) -> u64,
    nameless_last: bool,
) -> Gathered {
    let mut pairs: Vec<(u64, u64, u32)> = Vec::with_capacity(order.len());
    let mut held = Vec::new();

    for &row in order {
        held.clear();
        keys(row as usize, &mut held);
        pairs.extend(held.iter().map(|&key| (place(key), key, row)));
    }
    pairs.par_sort_by_key(|&(place, key, _)| (place, key));

    let no_name = placed(None, nameless_last);
    let mut rows = Vec::with_capacity(pairs.len());
    let mut start = vec![0];
    let mut unit_keys = Vec::new();
    let mut nameless = Vec::new();

    for (at, &(place, key, row)) in pairs.iter().enumerate() {
        if unit_keys.last() != Some(&key) {
            if !unit_keys.is_empty() {
                start.push(at as u32);
            }
            unit_keys.push(key);
            nameless.push(place == no_name);
        }
        rows.push(row);
    }

    if !unit_keys.is_empty() {
        start.push(pairs.len() as u32);
    }

    (Arc::new(rows), start, unit_keys, nameless)
}

/// The single genres inside every genre tag.
struct GenreTerms {
    /// Each genre once, spelled as the first track in the order spells it.
    names: Vec<String>,
    /// Each name's place among the names, `None` for the empty one.
    rank: Vec<Option<u64>>,
    /// Per genre symbol, the names it holds. A tag naming none holds the empty name.
    of: Vec<Vec<u32>>,
}

impl GenreTerms {
    fn of(p: &Projection, order: &[u32]) -> Self {
        let spelled = |part: &str| {
            if p.fold {
                part.to_lowercase()
            } else {
                part.to_string()
            }
        };

        let mut ids: HashMap<String, u32> = HashMap::new();
        let mut names: Vec<String> = Vec::new();
        let mut of: Vec<Option<Vec<u32>>> = vec![None; p.genres.strings.len()];

        for &row in order {
            let sym = p.genre[row as usize] as usize;
            if of[sym].is_some() {
                continue;
            }

            let mut parts: Vec<String> = crate::genre::split(&p.genres.strings[sym])
                .map(crate::genre::resolve)
                .collect();
            parts.sort_unstable_by_key(|part| spelled(part));
            parts.dedup_by_key(|part| spelled(part));
            if parts.is_empty() {
                parts.push(String::new());
            }

            let held = parts
                .into_iter()
                .map(|part| {
                    *ids.entry(spelled(&part)).or_insert_with(|| {
                        names.push(part);
                        names.len() as u32 - 1
                    })
                })
                .collect();
            of[sym] = Some(held);
        }

        let folded: Vec<String> = names.iter().map(|name| crate::fold::fold(name)).collect();
        let mut by_name: Vec<usize> = (0..names.len())
            .filter(|&id| !names[id].is_empty())
            .collect();
        by_name.sort_by(|&a, &b| {
            natural_cmp(&folded[a], &folded[b]).then_with(|| names[a].cmp(&names[b]))
        });

        let mut rank = vec![None; names.len()];
        for (at, &id) in by_name.iter().enumerate() {
            rank[id] = Some(at as u64);
        }

        Self {
            names,
            rank,
            of: of.into_iter().map(Option::unwrap_or_default).collect(),
        }
    }
}

/// Every cut of one canonical order, each made the first time it's asked for.
pub struct Index {
    order: Arc<Vec<u32>>,
    cuts: [OnceLock<Arc<Units>>; Cut::COUNT],
    extras: OnceLock<Box<ExtraCut>>,
}

/// The cut of one extra tag, and the next tag's. A list that only grows can hand out a
/// reference to its units without a lock.
struct ExtraCut {
    tag: ExtraTag,
    units: OnceLock<Arc<Units>>,
    next: OnceLock<Box<ExtraCut>>,
}

impl Index {
    /// `order` has to be the canonical order of the projection every `units` call is given:
    /// the album and artist cuts rely on a unit's rows being adjacent in it.
    pub fn new(order: Arc<Vec<u32>>) -> Self {
        Self {
            order,
            cuts: Default::default(),
            extras: OnceLock::new(),
        }
    }

    /// The canonical order the units are cut from.
    pub fn order(&self) -> &Arc<Vec<u32>> {
        &self.order
    }

    pub fn units(&self, p: &Projection, cut: Cut) -> &Arc<Units> {
        let held = match cut.index() {
            Ok(at) => &self.cuts[at],
            Err(tag) => self.extra(tag),
        };

        held.get_or_init(|| Arc::new(Units::build(p, &self.order, cut)))
    }

    fn extra(&self, tag: ExtraTag) -> &OnceLock<Arc<Units>> {
        let mut slot = &self.extras;

        loop {
            let held = slot.get_or_init(|| {
                Box::new(ExtraCut {
                    tag,
                    units: OnceLock::new(),
                    next: OnceLock::new(),
                })
            });
            if held.tag == tag {
                return &held.units;
            }

            slot = &held.next;
        }
    }

    pub fn heap_bytes(&self) -> usize {
        let extras = std::iter::successors(self.extras.get(), |held| held.next.get());

        self.cuts
            .iter()
            .chain(extras.map(|held| &held.units))
            .filter_map(OnceLock::get)
            .map(|units| units.heap_bytes())
            .sum()
    }
}

/// A mean rating is compared as an integer this many times the mean, so two albums a
/// thousandth of a point apart still sort apart.
const RATING_SCALE: u64 = 1000;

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
        tags: &'static [(&'static str, &'static str)],
    }

    fn song(artist: &'static str, album: &'static str, no: u16) -> Song {
        Song {
            artist,
            album,
            no,
            date: (0, 0, 0),
            rating: 0,
            seconds: 60,
            tags: &[],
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
                custom_tags: song
                    .tags
                    .iter()
                    .map(|(name, value)| (name.to_string(), value.to_string()))
                    .collect(),
                ..Default::default()
            })
            .collect();
        store::insert_batch(&mut conn, &rows).unwrap();

        conn
    }

    fn custom(name: &str) -> ExtraTag {
        ExtraTag::of_key(&format!("tag:{name}")).unwrap()
    }

    #[test]
    fn albums_sort_by_a_custom_tag_of_their_first_track_with_one() {
        let tagged = |album, no, tags| Song {
            tags,
            ..song("Alpha", album, no)
        };
        let conn = library(&[
            tagged("Late", 1, &[]),
            tagged("Late", 2, &[("Event", "Winter")]),
            tagged("Late", 3, &[("EVENT", "Autumn")]),
            tagged("Early", 1, &[("event", "Spring")]),
            tagged("Bare", 1, &[("Mood", "Calm")]),
        ]);
        let (p, index) = indexed(&conn);
        let albums = index.units(&p, Cut::Album);
        let key = SortKey::Extra(custom("event"));

        let sorted = |descending| {
            let mut units: Vec<u32> = (0..albums.len() as u32).collect();
            albums.sort_by(&p, &Order::by(key, descending), &mut units, |&unit| unit);
            names(&p, &index, Cut::Album, &units)
        };
        assert_eq!(sorted(false), ["Early", "Late", "Bare"]);
        assert_eq!(
            sorted(true),
            ["Late", "Early", "Bare"],
            "an album without the tag stays last"
        );

        let shown = albums.head(&p, &Order::by(key, false), 3);
        let values: Vec<Option<Value>> =
            shown.iter().map(|shown| shown.values[0].clone()).collect();
        assert_eq!(
            values,
            [
                Some(Value::Name("Spring".into())),
                Some(Value::Name("Winter".into())),
                None
            ]
        );
    }

    #[test]
    fn a_custom_tags_values_are_units_of_their_own() {
        let tagged = |no, tags| Song {
            tags,
            ..song("Alpha", "One", no)
        };
        let conn = library(&[
            tagged(1, &[("Mood", "calm; Warm")]),
            tagged(2, &[("Mood", "warm")]),
            tagged(3, &[]),
        ]);
        let (p, index) = indexed(&conn);
        let mood = custom("mood");
        let units = index.units(&p, Cut::Extra(mood));

        let held: Vec<(String, usize)> = (0..units.len() as u32)
            .map(|unit| (units.name(&p, unit).to_lowercase(), units.rows(unit).len()))
            .collect();
        assert_eq!(
            held,
            [("calm".into(), 1), ("warm".into(), 2), ("".into(), 1)]
        );

        // Each tag has a cut of its own, a tag no track has included.
        assert_eq!(index.units(&p, Cut::Extra(custom("era"))).len(), 1);
        assert!(Arc::ptr_eq(units, index.units(&p, Cut::Extra(mood))));

        let choices = choices(Kind::Extra(mood));
        assert_eq!(choices[0].keys, [SortKey::Extra(mood)]);
        assert!(offers(Kind::Extra(mood), SortKey::Tracks));
        assert!(!offers(Kind::Artist, SortKey::Extra(mood)));
    }

    #[test]
    fn a_unit_is_found_by_its_names() {
        let conn = library(&[
            song("Beta", "Hits", 1),
            song("Alpha", "Hits", 1),
            song("ALPHA", "hits", 2),
            song("Alpha", "", 1),
        ]);

        for fold in [true, false] {
            let p = Projection::load_serial(&conn, fold).unwrap();
            let index = Index::new(Arc::new(p.sort_canonical()));
            let albums = index.units(&p, Cut::Album);
            let artists = index.units(&p, Cut::Artist);

            let size = |units: &Units, unit: Option<u32>| unit.map(|unit| units.rows(unit).len());
            let tracks = if fold { 2 } else { 1 };

            assert_eq!(
                size(albums, albums.album(&p, "Alpha", "Hits")),
                Some(tracks)
            );
            assert_eq!(size(albums, albums.album(&p, "Beta", "Hits")), Some(1));
            assert_eq!(size(albums, albums.album(&p, "Alpha", "")), Some(1));
            assert_eq!(size(albums, albums.album(&p, "Beta", "")), None);

            // Any casing finds the artist where the casings are one artist, and only there.
            assert_eq!(
                size(artists, artists.artist(&p, "aLPHA")),
                fold.then_some(3)
            );
            assert_eq!(size(artists, artists.artist(&p, "Nobody")), None);
            assert_eq!(artists.album(&p, "Alpha", "Hits"), None);
        }
    }

    fn listen(conn: &rusqlite::Connection, path: &str, at: i64) {
        let listen = listens::listen_for_path(conn, path, at).unwrap().unwrap();
        listens::append(conn, &listen).unwrap();
    }

    /// Loaded with the nameless after the named, which the unit numbers below count on.
    fn indexed(conn: &rusqlite::Connection) -> (Projection, Index) {
        indexed_placing(conn, true)
    }

    fn indexed_placing(conn: &rusqlite::Connection, nameless_last: bool) -> (Projection, Index) {
        let mut p = Projection::load_serial(conn, true).unwrap();
        p.nameless_last = nameless_last;
        let index = Index::new(Arc::new(p.sort_canonical()));

        (p, index)
    }

    fn names(p: &Projection, index: &Index, cut: Cut, units: &[u32]) -> Vec<String> {
        let held = index.units(p, cut);

        units
            .iter()
            .map(|&unit| held.name(p, unit).to_string())
            .collect()
    }

    fn base(p: &Projection, index: &Index, cut: Cut) -> Vec<String> {
        let units: Vec<u32> = (0..index.units(p, cut).len() as u32).collect();

        names(p, index, cut, &units)
    }

    fn sorted(p: &Projection, index: &Index, cut: Cut, order: &Order) -> Vec<String> {
        let held = index.units(p, cut);
        let mut units: Vec<u32> = (0..held.len() as u32).collect();
        held.sort_by(p, order, &mut units, |&unit| unit);

        names(p, index, cut, &units)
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

        assert_eq!(
            base(&p, &index, Cut::Album),
            ["Only", "Undated", "First", "Second", "Nameless"],
            "by artist then album, the artist with no name last"
        );

        assert_eq!(base(&p, &index, Cut::Artist), ["Alpha", "Beta", ""]);

        assert_eq!(
            index
                .units(&p, Cut::Artist)
                .column(&p, SortKey::Albums)
                .unwrap(),
            [2, 2, 1]
        );
        assert_eq!(
            index
                .units(&p, Cut::Artist)
                .column(&p, SortKey::Tracks)
                .unwrap(),
            [2, 3, 1]
        );
        assert_eq!(
            index
                .units(&p, Cut::Album)
                .column(&p, SortKey::Tracks)
                .unwrap(),
            [1, 1, 1, 2, 1]
        );
        assert_eq!(
            index.units(&p, Cut::Album).column(&p, SortKey::Albums),
            None
        );
        assert_eq!(index.units(&p, Cut::Album).rows(3).len(), 2);
    }

    fn marked(p: &Projection, index: &Index, cut: Cut, order: &Order) -> Vec<(Mark, usize)> {
        let held = index.units(p, cut);
        let mut units: Vec<u32> = (0..held.len() as u32).collect();
        held.sort_by(p, order, &mut units, |&unit| unit);

        held.marks(p, order, units.into_iter(), |_| (2000, 1))
    }

    #[test]
    fn a_rail_is_marked_by_what_the_order_leads_with() {
        let conn = library(&shelf());
        let (p, index) = indexed(&conn);
        let letter = |letter: &str| Mark::Letter(letter.into());

        assert_eq!(
            marked(&p, &index, Cut::Album, &Order::default()),
            [(letter("A"), 0), (letter("B"), 2)],
            "base order goes by the artist, and the nameless one falls under the last letter"
        );
        assert_eq!(
            marked(&p, &index, Cut::Album, &Order::by(SortKey::Album, false)),
            [
                (letter("F"), 0),
                (letter("N"), 1),
                (letter("O"), 2),
                (letter("S"), 3),
                (letter("U"), 4)
            ]
        );
        assert_eq!(
            marked(&p, &index, Cut::Album, &Order::by(SortKey::Year, true)),
            [
                (Mark::Year(2010), 0),
                (Mark::Year(1999), 1),
                (Mark::Unknown, 3)
            ]
        );
        assert_eq!(
            marked(&p, &index, Cut::Album, &Order::by(SortKey::Rating, true)),
            [
                (Mark::Stars(5), 0),
                (Mark::Stars(4), 1),
                (Mark::Stars(2), 2),
                (Mark::Unrated, 3)
            ]
        );
    }

    #[test]
    fn an_order_led_by_a_count_or_a_length_has_no_rail() {
        let conn = library(&shelf());
        let (p, index) = indexed(&conn);

        for key in [SortKey::Plays, SortKey::Duration, SortKey::Tracks] {
            assert!(
                marked(&p, &index, Cut::Artist, &Order::by(key, true)).is_empty(),
                "{key:?}"
            );
        }
    }

    #[test]
    fn the_dates_added_and_played_are_marked_in_the_zone_they_are_given_in() {
        let conn = library(&shelf());
        listen(&conn, "/m/3.flac", 1_700_000_000);
        let (p, index) = indexed(&conn);
        let held = index.units(&p, Cut::Album);
        let order = Order::by(SortKey::LastPlayed, true);
        let mut units: Vec<u32> = (0..held.len() as u32).collect();
        held.sort_by(&p, &order, &mut units, |&unit| unit);

        assert_eq!(
            held.marks(&p, &order, units.into_iter(), |at| {
                assert_eq!(at, 1_700_000_000);
                (2023, 11)
            }),
            [(Mark::Year(2023), 0), (Mark::Unknown, 1)]
        );
    }

    #[test]
    fn a_unit_with_no_value_is_last_in_both_directions() {
        let conn = library(&shelf());
        let (p, index) = indexed(&conn);

        assert_eq!(
            sorted(&p, &index, Cut::Album, &Order::by(SortKey::Year, false)),
            ["Second", "First", "Only", "Undated", "Nameless"],
            "an album dates from its earliest track, month and day included"
        );
        assert_eq!(
            sorted(&p, &index, Cut::Album, &Order::by(SortKey::Year, true)),
            ["Only", "First", "Second", "Undated", "Nameless"],
        );

        assert_eq!(
            sorted(
                &p,
                &index,
                Cut::Album,
                &Order::by(SortKey::AlbumArtist, true)
            ),
            ["First", "Second", "Only", "Undated", "Nameless"],
            "artists turn round, their albums stay in base order, no name stays last"
        );

        assert_eq!(
            sorted(&p, &index, Cut::Album, &Order::by(SortKey::Rating, true)),
            ["First", "Second", "Only", "Undated", "Nameless"],
            "the mean of the rated tracks, so Second's unrated track doesn't halve its 80"
        );
        assert_eq!(
            sorted(&p, &index, Cut::Album, &Order::by(SortKey::Rating, false))[..3],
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
            sorted(&p, &index, Cut::Album, &by_release),
            ["Able", "Zed", "Early", "Late"],
        );
        assert_eq!(
            sorted(&p, &index, Cut::Album, &by_release.flipped(Kind::Album)),
            ["Early", "Late", "Able", "Zed"],
            "only the leading sort turns round"
        );
        assert_eq!(
            sorted(&p, &index, Cut::Album, &Order::default()),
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
            sorted(&p, &index, Cut::Album, &Order::by(SortKey::Plays, true))[..2],
            ["Only", "Second"],
        );
        assert_eq!(
            sorted(
                &p,
                &index,
                Cut::Album,
                &Order::by(SortKey::LastPlayed, true)
            ),
            ["Second", "Only", "Undated", "First", "Nameless"],
            "the unplayed keep base order after the played"
        );
        assert_eq!(
            sorted(&p, &index, Cut::Artist, &Order::by(SortKey::Plays, false)),
            ["", "Beta", "Alpha"],
            "no plays is a count of zero, which is a value"
        );
    }

    fn named(text: &str) -> Option<Value> {
        Some(Value::Name(text.into()))
    }

    fn by_hand(p: &Projection, index: &Index, cut: Cut, names: &[&str]) -> Vec<String> {
        let held = index.units(p, cut);
        let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
        let mut units: Vec<u32> = (0..held.len() as u32).collect();
        held.sort_by_hand(p, &names, &mut units, |&unit| unit);

        self::names(p, index, cut, &units)
    }

    #[test]
    fn sorting_by_hand_counts_what_the_names_place() {
        let conn = library(&[
            song("Alpha", "One", 1),
            song("Beta", "Two", 1),
            song("Gamma", "Three", 1),
        ]);
        let (p, index) = indexed(&conn);
        let artists = index.units(&p, Cut::Artist);
        let names = vec!["Gamma".to_string(), "Gone".to_string(), "Alpha".to_string()];

        let mut all: Vec<u32> = (0..artists.len() as u32).collect();
        assert_eq!(artists.sort_by_hand(&p, &names, &mut all, |&unit| unit), 2);

        let mut some: Vec<u32> = vec![1];
        assert_eq!(
            artists.sort_by_hand(&p, &names, &mut some, |&unit| unit),
            0,
            "a list narrowed to the placeless"
        );
    }

    #[test]
    fn an_order_by_hand_puts_its_names_first_and_the_rest_in_base_order() {
        let conn = library(&[
            song("Alpha", "One", 1),
            song("Beta", "Two", 1),
            song("Gamma", "Three", 1),
            song("Zoé", "Four", 1),
            song("", "Five", 1),
        ]);
        let (p, index) = indexed(&conn);

        assert_eq!(
            by_hand(&p, &index, Cut::Artist, &[]),
            base(&p, &index, Cut::Artist),
            "with no names it is base order"
        );
        assert_eq!(
            by_hand(&p, &index, Cut::Artist, &["Gamma", "Gone", "Alpha"]),
            ["Gamma", "Alpha", "Beta", "Zoé", ""],
            "a name no unit has takes no place"
        );
        assert_eq!(
            by_hand(&p, &index, Cut::Artist, &["zoe", "BETA", "Zoé", "Alpha"]),
            ["Zoé", "Beta", "Alpha", "Gamma", ""],
            "names are compared folded, and the first of two alike counts"
        );
        assert_eq!(
            by_hand(&p, &index, Cut::Artist, &["", "Beta"]),
            ["Beta", "Alpha", "Gamma", "Zoé", ""],
            "a unit with no name has no place to take"
        );
        assert_eq!(
            by_hand(&p, &index, Cut::TrackArtist, &["Beta"])[..2],
            ["Beta", "Alpha"],
            "the artists of tracks are placed the same way"
        );
    }

    #[test]
    fn the_head_of_an_order_by_hand_is_its_first_names() {
        let conn = library(&[
            song("Alpha", "One", 1),
            song("Beta", "Two", 1),
            song("Gamma", "Three", 1),
        ]);
        let (p, index) = indexed(&conn);
        let artists = index.units(&p, Cut::Artist);
        let names = vec!["Gamma".to_string(), "Beta".to_string()];

        assert_eq!(
            artists.head_by_hand(&p, &names, 2),
            [
                Shown {
                    name: named("Gamma"),
                    values: Vec::new(),
                },
                Shown {
                    name: named("Beta"),
                    values: Vec::new(),
                },
            ],
        );
        assert_eq!(artists.head_by_hand(&p, &names, 99).len(), 3);
        assert_eq!(
            artists.head_by_hand(&p, &[], 1),
            [Shown {
                name: named("Alpha"),
                values: Vec::new(),
            }],
        );
    }

    #[test]
    fn the_head_of_an_order_is_its_first_units_with_what_they_sort_by() {
        let conn = library(&shelf());
        listen(&conn, "/m/3.flac", 86_400 * 12);
        let (p, index) = indexed(&conn);
        let albums = index.units(&p, Cut::Album);

        assert_eq!(
            albums.head(&p, &Order::default().spelled(Kind::Album), 2),
            [
                Shown {
                    name: named("Only"),
                    values: vec![named("Alpha")],
                },
                Shown {
                    name: named("Undated"),
                    values: vec![named("Alpha")],
                },
            ],
        );
        assert_eq!(
            albums.head(&p, &Order::by(SortKey::Year, true), 2),
            [
                Shown {
                    name: named("Only"),
                    values: vec![Some(Value::Date(Date {
                        year: 2010,
                        month: 0,
                        day: 0
                    }))],
                },
                Shown {
                    name: named("First"),
                    values: vec![Some(Value::Date(Date {
                        year: 1999,
                        month: 2,
                        day: 14
                    }))],
                },
            ],
        );
        assert_eq!(
            albums.head(&p, &Order::by(SortKey::Album, false), 1),
            [Shown {
                name: named("First"),
                values: Vec::new(),
            }],
            "a name it sorts by is not shown twice"
        );
        assert_eq!(
            albums.head(&p, &Order::by(SortKey::LastPlayed, true), 2),
            [
                Shown {
                    name: named("Only"),
                    values: vec![Some(Value::Time(86_400 * 12))],
                },
                Shown {
                    name: named("Undated"),
                    values: vec![None],
                },
            ],
            "the never played follow in base order, with no value"
        );
        assert_eq!(
            albums.head(&p, &Order::by(SortKey::Year, true), 99).len(),
            5
        );

        assert_eq!(
            index
                .units(&p, Cut::Artist)
                .head(&p, &Order::by(SortKey::Tracks, true), 3),
            [
                Shown {
                    name: named("Beta"),
                    values: vec![Some(Value::Count(3))],
                },
                Shown {
                    name: named("Alpha"),
                    values: vec![Some(Value::Count(2))],
                },
                Shown {
                    name: None,
                    values: vec![Some(Value::Count(1))],
                },
            ],
        );
    }

    #[test]
    fn the_head_of_a_list_of_tracks_goes_by_title() {
        let conn = library(&shelf());
        let (p, _) = indexed(&conn);
        let all: Vec<u32> = (0..p.len() as u32).collect();

        assert_eq!(
            head_rows(&p, &all, &Order::by(SortKey::Rating, true), 2),
            [
                Shown {
                    name: named("Track 2"),
                    values: vec![Some(Value::Rating(100))],
                },
                Shown {
                    name: named("Track 0"),
                    values: vec![Some(Value::Rating(80))],
                },
            ],
        );
        assert_eq!(
            head_rows(&p, &all, &Order::default().spelled(Kind::Track), 2),
            [
                Shown {
                    name: named("Track 3"),
                    values: vec![named("Alpha")],
                },
                Shown {
                    name: named("Track 4"),
                    values: vec![named("Alpha")],
                },
            ],
        );
        assert_eq!(
            head_rows(&p, &all, &Order::by(SortKey::Title, true), 1),
            [Shown {
                name: named("Track 5"),
                values: Vec::new(),
            }],
        );
    }

    #[test]
    fn base_order_spells_out_as_the_first_choice_ascending() {
        assert_eq!(
            Order::default().spelled(Kind::Album),
            Order::by(SortKey::AlbumArtist, false)
        );
        assert_eq!(
            Order::default().spelled(Kind::Year),
            Order::by(SortKey::Year, false)
        );

        let by_plays = Order::by(SortKey::Plays, true);
        assert_eq!(by_plays.spelled(Kind::Album), by_plays);
    }

    #[test]
    fn a_cut_keeps_the_marked_rows_and_drops_the_emptied_units() {
        let conn = library(&shelf());
        let (p, index) = indexed(&conn);

        let (rows, runs) = index.units(&p, Cut::Album).cut_rows(None);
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
        let (rows, runs) = index.units(&p, Cut::Album).cut_rows(Some(&hit));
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
            sorted(&p, &index, Cut::Album, &Order::default()),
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
        for kind in [
            Kind::Track,
            Kind::Album,
            Kind::Artist,
            Kind::Genre,
            Kind::Year,
            Kind::Composer,
        ] {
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

    #[test]
    fn the_first_choice_running_ascending_settles_to_base_order() {
        let by_artist = Order::by(SortKey::AlbumArtist, false);

        assert!(by_artist.clone().settled(Kind::Album).is_base());
        assert!(by_artist.clone().settled(Kind::Track).is_base());
        assert_eq!(
            by_artist.flipped(Kind::Album).settled(Kind::Album),
            Order::by(SortKey::AlbumArtist, true)
        );
        assert_eq!(
            Order::by(SortKey::Year, false).settled(Kind::Album),
            Order::by(SortKey::Year, false)
        );
        assert!(
            Order::by(SortKey::Year, false)
                .settled(Kind::Year)
                .is_base()
        );
    }

    #[test]
    fn a_kind_offers_the_keys_its_choices_hold() {
        assert!(offers(Kind::Album, SortKey::Year));
        assert!(offers(Kind::Album, SortKey::Rating));
        assert!(!offers(Kind::Album, SortKey::Title));
        assert!(!offers(Kind::Artist, SortKey::Rating));
        assert!(offers(Kind::Genre, SortKey::Genre));
        assert!(!offers(Kind::Year, SortKey::Bpm));

        assert_eq!(
            keys(Kind::Artist),
            [
                SortKey::AlbumArtist,
                SortKey::Year,
                SortKey::Added,
                SortKey::Modified,
                SortKey::Intake,
                SortKey::LastPlayed,
                SortKey::Plays,
                SortKey::Albums,
                SortKey::Tracks,
                SortKey::Duration,
            ]
        );
        assert_eq!(keys(Kind::Album).len(), 12, "the album artist once");
    }

    #[test]
    fn the_nameless_come_first_unless_the_projection_puts_them_last() {
        let songs = [
            song("Beta", "Second", 1),
            song("Beta", "", 1),
            song("", "Stray", 1),
            song("", "", 1),
            song("Alpha", "Only", 1),
        ];
        let conn = library(&songs);

        let (p, index) = indexed_placing(&conn, false);
        assert_eq!(
            base(&p, &index, Cut::Album),
            ["", "Stray", "Only", "", "Second"],
            "no artist before every artist, and an artist's loose tracks before their albums"
        );
        assert_eq!(base(&p, &index, Cut::Artist), ["", "Alpha", "Beta"]);
        assert_eq!(**index.order(), [3, 2, 4, 1, 0]);

        let (p, index) = indexed_placing(&conn, true);
        assert_eq!(
            base(&p, &index, Cut::Album),
            ["Only", "Second", "", "Stray", ""]
        );
        assert_eq!(base(&p, &index, Cut::Artist), ["Alpha", "Beta", ""]);

        for last in [false, true] {
            let (p, index) = indexed_placing(&conn, last);

            assert_eq!(
                sorted(
                    &p,
                    &index,
                    Cut::Artist,
                    &Order::by(SortKey::AlbumArtist, false)
                ),
                ["Alpha", "Beta", ""],
                "an order that names the key puts no name last, wherever base order has it"
            );
            assert_eq!(
                sorted(
                    &p,
                    &index,
                    Cut::Artist,
                    &Order::by(SortKey::AlbumArtist, true)
                ),
                ["Beta", "Alpha", ""],
            );
        }
    }

    fn tagged(genre: &str, composer: &str, year: u16, no: u16) -> TrackRow {
        TrackRow {
            remote_url: String::new(),
            remote_live: false,
            title_sort: String::new(),
            artist_sort: String::new(),
            album_artist_sort: String::new(),
            album_sort: String::new(),
            sub: 0,
            cue: None,
            path: format!("/m/{no}.flac"),
            title: format!("Track {no}"),
            artist: format!("Player {}", no % 2),
            album_artist: "Band".into(),
            album: "Album".into(),
            genre: genre.into(),
            comment: String::new(),
            composer: composer.into(),
            recording_id: String::new(),
            isrc: String::new(),
            month: 0,
            day: 0,
            year,
            disc_no: 1,
            track_no: no,
            duration_ms: 1000 * no as u32,
            codec: String::new(),
            bitrate_kbps: 0,
            sample_rate_hz: 0,
            bit_depth: 0,
            rating: 0,
            replay_gain: Default::default(),
            bpm: None,
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }

    fn tagged_library() -> rusqlite::Connection {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                tagged("Rock; Shoegaze", "Bach; Abel", 1990, 1),
                tagged("Ambient", "", 0, 2),
                tagged("", "Bach", 1985, 3),
                tagged("shoegaze", "Abel", 1990, 4),
            ],
        )
        .unwrap();

        conn
    }

    #[test]
    fn a_track_is_in_a_unit_for_each_genre_and_each_composer_it_names() {
        let conn = tagged_library();
        let (p, index) = indexed_placing(&conn, false);

        let terms = index.units(&p, Cut::GenreTerm);
        assert_eq!(
            base(&p, &index, Cut::GenreTerm),
            ["", "Ambient", "Rock", "Shoegaze"],
            "one spelling a genre, the first the order meets"
        );
        assert_eq!(terms.rows(3), [0, 3]);
        assert_eq!(terms.rows(2), [0]);
        assert_eq!(
            terms.column(&p, SortKey::Tracks).unwrap(),
            [1, 1, 1, 2],
            "the track tagged with two genres counts in both"
        );
        assert_eq!(terms.column(&p, SortKey::Duration).unwrap()[3], 5000);
        assert_eq!(
            sorted(
                &p,
                &index,
                Cut::GenreTerm,
                &Order::by(SortKey::Tracks, true)
            ),
            ["Shoegaze", "", "Ambient", "Rock"],
        );
        assert_eq!(
            sorted(&p, &index, Cut::GenreTerm, &Order::by(SortKey::Genre, true)),
            ["Shoegaze", "Rock", "Ambient", ""],
        );

        assert_eq!(
            base(&p, &index, Cut::Genre),
            ["", "Ambient", "Rock; Shoegaze", "shoegaze"],
            "the tag taken whole"
        );

        let composers = index.units(&p, Cut::Composer);
        assert_eq!(base(&p, &index, Cut::Composer), ["", "Abel", "Bach"]);
        assert_eq!(composers.rows(1), [0, 3]);
        assert_eq!(composers.rows(2), [0, 2]);
        assert_eq!(
            sorted(
                &p,
                &index,
                Cut::Composer,
                &Order::by(SortKey::Duration, true)
            ),
            ["Abel", "Bach", ""],
            "a unit adds up every track under it, shared or not: 5 s, 4 s and 2 s"
        );

        let (p, index) = indexed_placing(&conn, true);
        assert_eq!(
            base(&p, &index, Cut::GenreTerm),
            ["Ambient", "Rock", "Shoegaze", ""]
        );
        assert_eq!(base(&p, &index, Cut::Composer), ["Abel", "Bach", ""]);
    }

    #[test]
    fn original_years_fall_back_to_a_tracks_own_year() {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let first = |year: u16, original: u16, month: u8, no: u16| TrackRow {
            original_date: Date {
                year: original,
                month,
                day: 0,
            },
            ..tagged("", "", year, no)
        };
        store::insert_batch(
            &mut conn,
            &[
                first(2010, 1977, 5, 1),
                first(0, 0, 0, 2),
                first(1985, 0, 0, 3),
                first(1990, 1985, 3, 4),
            ],
        )
        .unwrap();
        let (p, index) = indexed_placing(&conn, false);

        let years = index.units(&p, Cut::OriginalYear);
        let keys: Vec<u64> = (0..years.len() as u32)
            .map(|unit| years.key(unit))
            .collect();
        assert_eq!(keys, [0, 1977, 1985]);
        assert_eq!(
            years.rows(2),
            [2, 3],
            "an own 1985 sits with an original 1985"
        );
        assert_eq!(
            index.units(&p, Cut::Year).len(),
            4,
            "the year cut doesn't move"
        );

        let albums = index.units(&p, Cut::Album);
        assert_eq!(
            albums.head(&p, &Order::by(SortKey::OriginalYear, false), 1)[0].values,
            [Some(Value::Date(Date {
                year: 1977,
                month: 5,
                day: 0
            }))],
            "an album's original date is its earliest track's"
        );

        assert_eq!(
            row_values(&p, 2, [SortKey::OriginalYear]),
            [Some(Value::Date(Date {
                year: 1985,
                month: 0,
                day: 0
            }))]
        );
    }

    #[test]
    fn years_and_track_artists_are_units_of_their_own() {
        let conn = tagged_library();
        let (p, index) = indexed_placing(&conn, false);

        let years = index.units(&p, Cut::Year);
        let keys: Vec<u64> = (0..years.len() as u32)
            .map(|unit| years.key(unit))
            .collect();
        assert_eq!(keys, [0, 1985, 1990], "the undated first");
        assert_eq!(years.rows(2), [0, 3]);

        let mut units: Vec<u32> = (0..years.len() as u32).collect();
        years.sort_by(&p, &Order::by(SortKey::Year, true), &mut units, |&unit| {
            unit
        });
        assert_eq!(units, [2, 1, 0], "and last under an order by year");

        assert_eq!(
            years.head(&p, &Order::by(SortKey::Year, true), 1),
            [Shown {
                name: Some(Value::Date(Date {
                    year: 1990,
                    month: 0,
                    day: 0
                })),
                values: Vec::new(),
            }],
        );

        let (p, index) = indexed_placing(&conn, true);
        let years = index.units(&p, Cut::Year);
        assert_eq!(years.key(0), 1985);
        assert_eq!(years.key(2), 0);

        let artists = index.units(&p, Cut::TrackArtist);
        assert_eq!(base(&p, &index, Cut::TrackArtist), ["Player 0", "Player 1"]);
        assert_eq!(artists.rows(0), [1, 3]);
        assert_eq!(artists.albums(0), 1);
    }
}
