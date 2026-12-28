use std::cmp::Ordering;
use std::sync::atomic::Ordering as Atomic;

use super::*;
use crate::order::{NO_RANK, Order, UNKNOWN, compare, pack_date};
use crate::sort::natural_cmp;

/// One sort of an order, as something two rows can be compared on.
enum Level<'a> {
    /// `UNKNOWN`, or a number that orders the way the key does.
    Number(Box<dyn Fn(usize) -> u64 + Sync + 'a>),
    /// A folded name compared naturally, an empty one being unknown.
    Text(Box<dyn Fn(usize) -> &'a str + Sync + 'a>),
}

impl<'a> Level<'a> {
    fn number(value: impl Fn(usize) -> u64 + Sync + 'a) -> Self {
        Self::Number(Box::new(value))
    }

    fn compare(&self, a: usize, b: usize, descending: bool) -> Ordering {
        match self {
            Self::Number(value) => compare(value(a), value(b), descending),

            Self::Text(text) => match (text(a), text(b)) {
                ("", "") => Ordering::Equal,

                ("", _) => Ordering::Greater,

                (_, "") => Ordering::Less,

                (a, b) if descending => natural_cmp(b, a),

                (a, b) => natural_cmp(a, b),
            },
        }
    }
}

/// Zero in these columns stands for a value the file doesn't have.
fn known(value: u64) -> u64 {
    if value == 0 { UNKNOWN } else { value }
}

fn ranked(rank: u32) -> u64 {
    if rank == NO_RANK {
        UNKNOWN
    } else {
        rank as u64
    }
}

fn gain(packed: i16) -> u64 {
    if packed == NO_GAIN {
        UNKNOWN
    } else {
        (packed as i64 - i16::MIN as i64) as u64
    }
}

impl Projection {
    /// Each symbol's place among its table's names, compared naturally on the sort name.
    /// A symbol with no name has `NO_RANK`, which puts it after every name.
    pub(super) fn ranks(table: &SymTable) -> Vec<u32> {
        let mut order: Vec<u32> = (0..table.strings.len() as u32)
            .filter(|&sym| !table.sort_key(sym as usize).is_empty())
            .collect();
        order.par_sort_unstable_by(|&a, &b| {
            natural_cmp(table.sort_key(a as usize), table.sort_key(b as usize)).then(a.cmp(&b))
        });

        let mut rank = vec![NO_RANK; table.strings.len()];
        for (pos, &sym) in order.iter().enumerate() {
            rank[sym as usize] = pos as u32;
        }
        rank
    }

    fn sort_only_ranks(table: &SymTable) -> Vec<u32> {
        let mut order: Vec<u32> = (0..table.strings.len() as u32)
            .filter(|&sym| !table.sort_lowered(sym as usize).is_empty())
            .collect();
        order.par_sort_unstable_by(|&a, &b| {
            natural_cmp(
                table.sort_lowered(a as usize),
                table.sort_lowered(b as usize),
            )
            .then(a.cmp(&b))
        });

        let mut rank = vec![NO_RANK; table.strings.len()];
        for (pos, &sym) in order.iter().enumerate() {
            rank[sym as usize] = pos as u32;
        }
        rank
    }

    pub(crate) fn album_artist_ranks(&self) -> &[u32] {
        self.album_artist_ranks
            .get_or_init(|| Self::ranks(&self.album_artists))
    }
    pub(crate) fn album_ranks(&self) -> &[u32] {
        self.album_ranks.get_or_init(|| Self::ranks(&self.albums))
    }
    pub(crate) fn artist_ranks(&self) -> &[u32] {
        self.artist_ranks.get_or_init(|| Self::ranks(&self.artists))
    }
    pub(crate) fn genre_ranks(&self) -> &[u32] {
        self.genre_ranks.get_or_init(|| Self::ranks(&self.genres))
    }
    fn codec_ranks(&self) -> &[u32] {
        self.codec_ranks.get_or_init(|| Self::ranks(&self.codecs))
    }
    fn comment_ranks(&self) -> &[u32] {
        self.comment_ranks
            .get_or_init(|| Self::ranks(&self.comments))
    }
    fn composer_ranks(&self) -> &[u32] {
        self.composer_ranks
            .get_or_init(|| Self::ranks(&self.composers))
    }

    pub(crate) fn text_ranks(&self, tag: TextTag) -> &[u32] {
        match tag.slot() {
            Some(at) => self.text_ranks[at].get_or_init(|| Self::ranks(&self.texts[at])),
            None => &[NO_RANK],
        }
    }

    fn source_ranks(&self) -> Vec<u32> {
        let names: Vec<String> = self
            .sources
            .strings
            .iter()
            .map(|s| crate::fold::fold(&crate::cue::source_label(s)))
            .collect();

        let mut order: Vec<u32> = (0..names.len() as u32)
            .filter(|&sym| !names[sym as usize].is_empty())
            .collect();
        order.sort_by(|&a, &b| natural_cmp(&names[a as usize], &names[b as usize]).then(a.cmp(&b)));

        let mut rank = vec![NO_RANK; names.len()];
        for (pos, &sym) in order.iter().enumerate() {
            rank[sym as usize] = pos as u32;
        }

        rank
    }
    fn artist_sort_ranks(&self) -> &[u32] {
        let cache = self.sort_ranks.get_or_init(Box::default);
        cache
            .artists
            .get_or_init(|| Self::sort_only_ranks(&self.artists))
    }
    fn album_artist_sort_ranks(&self) -> &[u32] {
        let cache = self.sort_ranks.get_or_init(Box::default);
        cache
            .album_artists
            .get_or_init(|| Self::sort_only_ranks(&self.album_artists))
    }
    fn album_sort_ranks(&self) -> &[u32] {
        let cache = self.sort_ranks.get_or_init(Box::default);
        cache
            .albums
            .get_or_init(|| Self::sort_only_ranks(&self.albums))
    }

    /// Each row's place among the file names, lowered and compared naturally. Rows whose
    /// names lower to the same text share a place, and a row with no file name has
    /// `NO_RANK`.
    pub fn file_name_ranks(&self) -> &[u32] {
        self.file_name_ranks.get_or_init(|| {
            let lowered: Vec<String> = (0..self.len())
                .map(|i| self.file_name.get(i).to_lowercase())
                .collect();

            let mut order: Vec<u32> = (0..lowered.len() as u32)
                .filter(|&row| !lowered[row as usize].is_empty())
                .collect();
            order.par_sort_unstable_by(|&a, &b| {
                natural_cmp(&lowered[a as usize], &lowered[b as usize])
            });

            let mut rank = vec![NO_RANK; lowered.len()];
            let mut place = 0;
            for (pos, &row) in order.iter().enumerate() {
                if pos > 0 && lowered[order[pos - 1] as usize] != lowered[row as usize] {
                    place += 1;
                }
                rank[row as usize] = place;
            }

            rank
        })
    }

    /// Where a rank falls among the names of a base order. A symbol with no name goes
    /// before every name, or after them all when `nameless_last` is set.
    pub(crate) fn place(&self, rank: u32) -> u32 {
        if self.nameless_last {
            rank
        } else {
            rank.wrapping_add(1)
        }
    }

    /// A row's key in the canonical order: its album artist's place, its album's, its disc
    /// and its track number.
    pub(super) fn canonical(&self) -> impl Fn(usize) -> (u32, u32, u16, u16) + Sync + '_ {
        let a_rank = self.album_artist_ranks();
        let b_rank = self.album_ranks();

        move |i| {
            (
                self.place(a_rank[self.album_artist[i] as usize]),
                self.place(b_rank[self.album[i] as usize]),
                self.disc_no[i],
                self.track_no[i],
            )
        }
    }

    pub fn sort_canonical(&self) -> Vec<u32> {
        let key = self.canonical();
        let mut idx = self.browse_rows();
        idx.par_sort_unstable_by_key(|&i| key(i as usize));
        idx
    }

    pub fn canonical_key(&self, row: usize) -> (u32, u32, u16, u16) {
        self.canonical()(row)
    }

    pub fn sort_title(&self) -> Vec<u32> {
        self.order_rows(&self.browse_rows(), &Order::by(SortKey::Title, false))
    }

    pub fn sort_year(&self) -> Vec<u32> {
        self.order_rows(&self.browse_rows(), &Order::by(SortKey::Year, false))
    }

    pub fn sort_view(&self, view: &[u32], key: SortKey, descending: bool) -> Vec<u32> {
        self.order_rows(view, &Order::by(key, descending))
    }

    /// The live rows of `view` sorted by `order`, rows it leaves tied in canonical order.
    pub fn order_rows(&self, view: &[u32], order: &Order) -> Vec<u32> {
        let compare = self.row_order(order);

        let mut idx: Vec<u32> = if self.dead_rows == 0 {
            view.to_vec()
        } else {
            view.iter()
                .copied()
                .filter(|&row| !self.dead[row as usize])
                .collect()
        };
        idx.par_sort_unstable_by(|&a, &b| compare(a, b));
        idx
    }

    /// The first `count` live rows of `view` under `order`, in that order.
    pub fn first_rows(&self, view: &[u32], order: &Order, count: usize) -> Vec<u32> {
        let compare = self.row_order(order);
        let mut rows: Vec<u32> = view
            .iter()
            .copied()
            .filter(|&row| !self.is_dead(row))
            .collect();

        if count < rows.len() {
            rows.select_nth_unstable_by(count, |&a, &b| compare(a, b));
            rows.truncate(count);
        }
        rows.sort_unstable_by(|&a, &b| compare(a, b));

        rows
    }

    /// Compares two rows by `order`, a tie falling to their canonical places.
    pub fn row_order<'a>(&'a self, order: &Order) -> impl Fn(u32, u32) -> Ordering + Sync + 'a {
        let sorts = self.sort_levels(order);
        let canonical = self.canonical();

        move |a, b| sorts(a, b).then_with(|| canonical(a as usize).cmp(&canonical(b as usize)))
    }

    /// Compares two rows by `order`'s sorts alone, two rows they leave tied being equal.
    pub fn sort_levels<'a>(&'a self, order: &Order) -> impl Fn(u32, u32) -> Ordering + Sync + 'a {
        let levels: Vec<(Level<'a>, bool)> = order
            .sorts()
            .iter()
            .map(|sort| (self.level(sort.key), sort.descending))
            .collect();

        move |a, b| {
            let (a, b) = (a as usize, b as usize);

            for (level, descending) in &levels {
                let ord = level.compare(a, b, *descending);
                if ord != Ordering::Equal {
                    return ord;
                }
            }

            Ordering::Equal
        }
    }

    fn level(&self, key: SortKey) -> Level<'_> {
        let load = |column: &[AtomicU32], i: usize| column[i].load(Atomic::Relaxed);

        match key {
            SortKey::Title => Level::Text(Box::new(|i| self.title_sort_key(i))),

            SortKey::TitleSort => Level::Text(Box::new(|i| self.title_sort_lowered(i))),

            SortKey::Artist => self.named(self.artist_ranks(), &self.artist),

            SortKey::ArtistSort => self.named(self.artist_sort_ranks(), &self.artist),

            SortKey::AlbumArtist => self.named(self.album_artist_ranks(), &self.album_artist),

            SortKey::AlbumArtistSort => {
                self.named(self.album_artist_sort_ranks(), &self.album_artist)
            }

            SortKey::Album => self.named(self.album_ranks(), &self.album),

            SortKey::AlbumSort => self.named(self.album_sort_ranks(), &self.album),

            SortKey::Genre => self.named(self.genre_ranks(), &self.genre),

            SortKey::Codec => self.named(self.codec_ranks(), &self.codec),

            SortKey::Source => {
                let rank = self.source_ranks();
                Level::number(move |i| ranked(rank[self.source[i] as usize]))
            }

            SortKey::Comment => {
                let rank = self.comment_ranks();
                Level::number(move |i| ranked(rank[self.comment_sym(i) as usize]))
            }

            SortKey::Composer => {
                let rank = self.composer_ranks();
                Level::number(move |i| ranked(rank[self.composer_sym(i) as usize]))
            }

            crate::text_sort_keys!() => match key.text() {
                Some(tag) => {
                    let rank = self.text_ranks(tag);
                    Level::number(move |i| ranked(rank[self.text_sym(tag, i) as usize]))
                }

                None => Level::number(|_| UNKNOWN),
            },

            SortKey::Extra(tag) => {
                let rank = self
                    .extras
                    .get(tag)
                    .map(|column| column.ranks(self.len(), NO_RANK));

                Level::number(move |i| match &rank {
                    Some(rank) => ranked(rank[i]),
                    None => UNKNOWN,
                })
            }

            SortKey::Year => Level::number(|i| pack_date(self.year[i], self.month[i], self.day[i])),

            SortKey::OriginalYear => Level::number(|i| {
                let date = self.original_or_own(i);
                pack_date(date.year, date.month, date.day)
            }),

            // Disc, then track. A track with no number has nothing here, whatever its disc.
            SortKey::TrackNo => Level::number(|i| match self.track_no[i] {
                0 => UNKNOWN,
                track => (self.disc_no[i] as u64) << 16 | track as u64,
            }),

            SortKey::Duration => Level::number(|i| known(self.duration_ms[i] as u64)),

            SortKey::Bitrate => Level::number(|i| known(self.bitrate_kbps[i] as u64)),

            SortKey::SampleRate => Level::number(|i| known(self.sample_rate_hz[i] as u64)),

            SortKey::BitDepth => Level::number(|i| known(self.bit_depth[i] as u64)),

            SortKey::Rating => {
                Level::number(|i| known(self.rating[i].load(Atomic::Relaxed) as u64))
            }

            SortKey::Plays => Level::number(move |i| load(&self.plays, i) as u64),

            SortKey::LastPlayed => Level::number(move |i| known(load(&self.last_played, i) as u64)),

            SortKey::Added => Level::number(|i| known(self.added[i].max(0) as u64)),

            SortKey::Modified => Level::number(|i| known(self.modified[i].into())),

            SortKey::Intake => Level::number(|i| known(self.intake[i].into())),

            SortKey::Lyrics => Level::number(|i| self.lyrics_known(i).map_or(UNKNOWN, u64::from)),

            SortKey::TrackGain => Level::number(|i| gain(self.gain_key(i, false))),

            SortKey::AlbumGain => Level::number(|i| gain(self.gain_key(i, true))),

            SortKey::Bpm => Level::number(|i| known(self.bpm[i] as u64)),

            SortKey::FileName => {
                let rank = self.file_name_ranks();
                Level::number(move |i| ranked(rank[i]))
            }

            // What a unit counts, which no single track has.
            SortKey::Tracks | SortKey::Albums => Level::number(|_| 0),
        }
    }

    fn named<'a>(&'a self, rank: &'a [u32], column: &'a [u32]) -> Level<'a> {
        Level::number(move |i| ranked(rank[column[i] as usize]))
    }

    pub fn gain_db(&self, row: u32, album_first: bool) -> Option<f32> {
        unpack_gain(self.gain_key(row as usize, album_first))
    }

    fn gain_key(&self, i: usize, album_first: bool) -> i16 {
        let (first, second) = if album_first {
            (self.album_gain[i], self.track_gain[i])
        } else {
            (self.track_gain[i], self.album_gain[i])
        };
        if first != NO_GAIN { first } else { second }
    }
}
