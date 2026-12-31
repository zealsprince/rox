use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use memchr::memmem;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::extra_tags::{ExtraTag, TagColumns};
use crate::store;
use crate::text_tags::{SHOWN, TextTag};

mod arena;
mod browse;
mod builder;
mod filter;
mod packing;
mod query;
mod rules;
mod search;
mod slip;
mod sort;

pub use arena::*;
pub use builder::*;
pub use filter::*;
pub use packing::*;
pub use query::*;
pub use rules::*;
pub use slip::*;

pub struct Projection {
    pub fold: bool,
    /// Puts an artist or an album with no name after the named ones in the canonical order
    /// and in every list of units cut from it. Unset, they come first. The canonical order
    /// is sorted with this flag, so a change to it takes a fresh sort.
    pub nameless_last: bool,
    pub db_id: Vec<i64>,
    pub title: Arena,
    pub title_lower: Arena,
    /// The name of each row's file, empty for a track that isn't a local file.
    pub file_name: Arena,
    title_sort: Option<(Arena, Arena)>,
    pub artist: Vec<u32>,
    pub album_artist: Vec<u32>,
    pub album: Vec<u32>,
    pub genre: Vec<u32>,
    pub year: Vec<u16>,
    pub month: Vec<u8>,
    pub day: Vec<u8>,
    pub disc_no: Vec<u16>,
    pub track_no: Vec<u16>,
    pub duration_ms: Vec<u32>,
    pub codec: Vec<u32>,
    pub bitrate_kbps: Vec<u16>,
    pub sample_rate_hz: Vec<u32>,
    pub bit_depth: Vec<u8>,
    pub added: Vec<i64>,
    /// Unix seconds of the file's modified date, 0 for a track with no file.
    pub modified: Vec<u32>,
    /// Unix seconds, 0 for a track with none.
    pub intake: Vec<u32>,
    /// As `lyrics::held::known` reads it.
    pub lyrics: Vec<AtomicU8>,
    pub rating: Vec<AtomicU8>,
    pub plays: Vec<AtomicU32>,
    /// Unix seconds of the latest listen, 0 for a track never played.
    pub last_played: Vec<AtomicU32>,
    pub track_gain: Vec<i16>,
    pub album_gain: Vec<i16>,
    pub bpm: Vec<u16>,
    pub bpm_source: Vec<crate::tempo::Source>,
    pub sub: Vec<u16>,
    pub spans: HashMap<u32, crate::cue::Span>,
    pub folder: Vec<u32>,
    pub source: Vec<u32>,
    comment: Option<Vec<u32>>,
    composer: Option<Vec<u32>>,
    /// Absent while no track has an original date.
    original: Option<Vec<u32>>,
    /// Per tag in `TextTag::SHOWN`, absent while no track has a value for it.
    text: [Option<Vec<u32>>; SHOWN],
    pub artists: SymTable,
    pub album_artists: SymTable,
    pub albums: SymTable,
    pub genres: SymTable,
    pub codecs: SymTable,
    pub folders: SymTable,
    pub sources: SymTable,
    pub comments: SymTable,
    pub composers: SymTable,
    texts: [SymTable; SHOWN],
    extras: TagColumns,
    artist_ranks: OnceLock<Vec<u32>>,
    album_artist_ranks: OnceLock<Vec<u32>>,
    album_ranks: OnceLock<Vec<u32>>,
    genre_ranks: OnceLock<Vec<u32>>,
    codec_ranks: OnceLock<Vec<u32>>,
    comment_ranks: OnceLock<Vec<u32>>,
    composer_ranks: OnceLock<Vec<u32>>,
    composer_names: OnceLock<Box<ComposerNames>>,
    text_ranks: [OnceLock<Vec<u32>>; SHOWN],
    text_names: [OnceLock<Box<ComposerNames>>; SHOWN],
    sort_ranks: OnceLock<Box<SortRanks>>,
    file_name_ranks: OnceLock<Vec<u32>>,
    distinct_artists: OnceLock<Vec<ArtistHit>>,
    distinct_albums: OnceLock<Vec<AlbumHit>>,
    genre_terms: OnceLock<Box<SymTable>>,
    distinct_genres: OnceLock<Vec<GenreHit>>,
    dead: Vec<bool>,
    dead_rows: usize,
    browsable: Vec<bool>,
    hidden: Vec<bool>,
    held_out: Vec<bool>,
    saved: HashSet<u32>,
    sym_index: Option<Box<SymIndex>>,
}

#[derive(Default)]
struct SortRanks {
    artists: OnceLock<Vec<u32>>,
    album_artists: OnceLock<Vec<u32>>,
    albums: OnceLock<Vec<u32>>,
}

#[derive(Default)]
struct SymIndex {
    artists: Option<HashMap<Box<str>, u32>>,
    album_artists: Option<HashMap<Box<str>, u32>>,
    albums: Option<HashMap<Box<str>, u32>>,
    genres: Option<HashMap<Box<str>, u32>>,
    codecs: Option<HashMap<Box<str>, u32>>,
    folders: Option<HashMap<Box<str>, u32>>,
    sources: Option<HashMap<Box<str>, u32>>,
    comments: Option<HashMap<Box<str>, u32>>,
    composers: Option<HashMap<Box<str>, u32>>,
    texts: [Option<HashMap<Box<str>, u32>>; SHOWN],
}

impl SymIndex {
    fn heap_bytes(&self) -> usize {
        [
            &self.artists,
            &self.album_artists,
            &self.albums,
            &self.genres,
            &self.codecs,
            &self.folders,
            &self.sources,
            &self.comments,
            &self.composers,
        ]
        .into_iter()
        .chain(&self.texts)
        .flatten()
        .map(|map| map.keys().map(|k| k.len() + 32).sum::<usize>())
        .sum()
    }
}

#[derive(Default, Debug)]
pub struct Patch {
    pub added: Vec<u32>,
    pub dropped: Vec<u32>,
    pub gone: Vec<i64>,
    pub reordered: bool,
}

impl Patch {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.dropped.is_empty() && !self.reordered
    }
}

impl RowView<'_> {
    /// No album and no artist. A named artist's loose tracks aren't this: they share the artist.
    pub fn untagged(&self) -> bool {
        self.album.is_empty() && self.album_artist.is_empty()
    }

    /// Whether a group of `tracks` led by this row wears the row's art. The untagged bucket keeps
    /// the placeholder, since its tracks share nothing, but a lone track has no one to
    /// misrepresent.
    pub fn wears_art(&self, tracks: usize) -> bool {
        tracks == 1 || !self.untagged()
    }
}

pub struct RowView<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album_artist: &'a str,
    pub album: &'a str,
    pub title_sort: &'a str,
    pub artist_sort: &'a str,
    pub album_artist_sort: &'a str,
    pub album_sort: &'a str,
    pub genre: &'a str,
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub disc_no: u16,
    pub track_no: u16,
    pub duration_ms: u32,
    pub codec: &'a str,
    pub bitrate_kbps: u16,
    pub sample_rate_hz: u32,
    pub bit_depth: u8,
    pub rating: u8,
    pub plays: u32,
    pub added: i64,
    /// Unix seconds of the file's modified date, 0 for a track with no file.
    pub modified: i64,
    /// Unix seconds, 0 for a track with none.
    pub intake: i64,
    /// None when it isn't known.
    pub lyrics: Option<bool>,
    pub track_gain_db: Option<f32>,
    pub album_gain_db: Option<f32>,
    pub bpm: Option<f32>,
    pub bpm_source: crate::tempo::Source,
    pub folder: &'a str,
    pub source: &'a str,
    pub sub: u16,
    pub comment: &'a str,
    pub composer: &'a str,
    pub original_date: crate::year::Date,
    /// In `TextTag::SHOWN`'s order.
    pub texts: [&'a str; SHOWN],
}

#[derive(Clone, Copy)]
pub struct ArtistHit {
    pub album_artist: u32,
    pub row: u32,
}

#[derive(Clone, Copy)]
pub struct AlbumHit {
    pub album_artist: u32,
    pub album: u32,
    pub row: u32,
}

#[derive(Clone, Copy)]
pub struct GenreHit {
    /// The genre's place in [`Projection::genre_terms`].
    pub genre: u32,
    pub tracks: u32,
    /// Whether a search asked for this very genre, or for genres and nothing else, rather than
    /// for words its name happens to hold.
    pub leads: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SortKey {
    Title,
    TitleSort,
    Artist,
    ArtistSort,
    AlbumArtist,
    AlbumArtistSort,
    Album,
    AlbumSort,
    Genre,
    Year,
    TrackNo,
    Duration,
    Codec,
    Bitrate,
    SampleRate,
    BitDepth,
    Rating,
    Plays,
    Added,
    TrackGain,
    AlbumGain,
    Bpm,
    Source,
    Comment,
    Composer,
    LastPlayed,
    /// How many tracks an album, an artist or another unit holds.
    Tracks,
    /// How many albums an artist holds.
    Albums,
    /// The name of a track's file, folded to lower case and compared naturally.
    FileName,
    /// The original release date, or the track's own date where it has none.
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
    /// The date the track's file was last changed.
    Modified,
    /// The date the track came in, which nothing done to its file moves.
    Intake,
    /// Whether the track has lyrics.
    Lyrics,
    /// A tag with no projection column of its own.
    Extra(ExtraTag),
}

impl SortKey {
    /// One key per tag in `TextTag::SHOWN`, in its order.
    pub const TEXTS: [SortKey; SHOWN] = [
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
        let at = Self::TEXTS.iter().position(|&key| key == self)?;
        Some(TextTag::SHOWN[at])
    }

    pub fn of_text(tag: TextTag) -> Option<Self> {
        tag.slot().map(|at| Self::TEXTS[at])
    }
}

impl Projection {
    pub fn len(&self) -> usize {
        self.db_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.db_id.is_empty()
    }

    pub fn live_len(&self) -> usize {
        self.db_id.len() - self.dead_rows
    }

    pub fn browse_len(&self) -> usize {
        (0..self.len() as u32)
            .filter(|&row| self.is_browsable(row))
            .count()
    }

    pub fn is_dead(&self, row: u32) -> bool {
        self.dead.get(row as usize).copied().unwrap_or(true)
    }

    pub fn is_browsable(&self, row: u32) -> bool {
        let i = row as usize;
        !self.dead.get(i).copied().unwrap_or(true)
            && self.browsable.get(i).copied().unwrap_or(false)
    }

    pub fn load_serial(conn: &rusqlite::Connection, fold: bool) -> rusqlite::Result<Self> {
        let max = store::max_rowid(conn)?;
        let mut b = Builder::new(fold);
        store::scan_range(conn, 0, max, |row| {
            b.push(row);
        })?;
        b.lay_extras(conn, std::iter::once((0, max)))?;
        let mut projection = Self::merge(vec![b], fold);
        projection.fill_artist_sorts(conn)?;
        projection.fill_album_sorts(conn)?;
        projection.fill_track_sorts(conn)?;
        projection.fill_plays(conn)?;
        projection.fill_last_played(conn)?;
        projection.fill_spans(conn)?;
        Ok(projection)
    }

    pub fn load_parallel(db_path: &Path, shards: usize, fold: bool) -> rusqlite::Result<Self> {
        let conn = store::open(db_path)?;
        let max = store::max_rowid(&conn)?;
        drop(conn);

        let step = (max + shards as i64 - 1) / shards as i64;
        let builders: Vec<rusqlite::Result<Builder>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..shards)
                .map(|s| {
                    let lo = s as i64 * step;
                    let hi = (lo + step).min(max);
                    scope.spawn(move || {
                        let conn = store::open(db_path)?;
                        let mut b = Builder::new(fold);
                        store::scan_range(&conn, lo, hi, |row| {
                            b.push(row);
                        })?;
                        b.lay_extras(&conn, std::iter::once((lo, hi)))?;
                        Ok(b)
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });

        let mut shards = Vec::with_capacity(builders.len());
        for b in builders {
            shards.push(b?);
        }
        let mut projection = Self::merge(shards, fold);
        let conn = store::open(db_path)?;
        projection.fill_artist_sorts(&conn)?;
        projection.fill_album_sorts(&conn)?;
        projection.fill_track_sorts(&conn)?;
        projection.fill_plays(&conn)?;
        projection.fill_last_played(&conn)?;
        projection.fill_spans(&conn)?;
        Ok(projection)
    }

    fn fill_artist_sorts(&mut self, conn: &rusqlite::Connection) -> rusqlite::Result<()> {
        let meta = crate::artist_meta::load_all(conn)?;

        if !meta.is_empty() {
            self.artists.fill_from_meta(&meta);
            self.album_artists.fill_from_meta(&meta);
        }
        self.artists.sort_joined();
        self.album_artists.sort_joined();
        Ok(())
    }

    fn fill_album_sorts(&mut self, conn: &rusqlite::Connection) -> rusqlite::Result<()> {
        let meta = crate::album_meta::load_all(conn)?;
        if meta.is_empty() {
            return Ok(());
        }
        self.albums.fill_from_meta(&meta);
        Ok(())
    }

    fn fill_track_sorts(&mut self, conn: &rusqlite::Connection) -> rusqlite::Result<()> {
        let meta = crate::track_meta::load_all(conn)?;

        if meta.is_empty() {
            return Ok(());
        }
        let mut display = Arena::default();
        let mut lower = Arena::default();
        for row in 0..self.db_id.len() {
            let from_file = self.title_sort(row);
            let sort = if from_file.is_empty() {
                meta.get(&self.db_id[row]).map(String::as_str).unwrap_or("")
            } else {
                from_file
            };

            if !display.push(sort) || !lower.push_folded(sort) {
                return Ok(());
            }
        }
        self.title_sort = Some((display, lower));
        Ok(())
    }

    fn fill_plays(&self, conn: &rusqlite::Connection) -> rusqlite::Result<()> {
        let mut counts = crate::listens::counts(conn)?;
        if !counts.is_empty() {
            crate::links::fold_counts(conn, &mut counts)?;
        }
        crate::source_plays::overlay_counts(conn, &mut counts)?;

        for (i, id) in self.db_id.iter().enumerate() {
            if let Some(&n) = counts.get(id) {
                self.plays[i].store(n, Ordering::Relaxed);
            }
        }
        Ok(())
    }

    fn fill_last_played(&self, conn: &rusqlite::Connection) -> rusqlite::Result<()> {
        let mut last = crate::listens::last_played(conn)?;
        if !last.is_empty() {
            crate::links::fold_last_played(conn, &mut last)?;
        }
        crate::source_plays::overlay_last_played(conn, &mut last)?;

        for (i, id) in self.db_id.iter().enumerate() {
            if let Some(&at) = last.get(id) {
                self.last_played[i].store(crate::listens::stamp(at), Ordering::Relaxed);
            }
        }
        Ok(())
    }

    fn fill_spans(&mut self, conn: &rusqlite::Connection) -> rusqlite::Result<()> {
        let spans = store::cue_spans(conn)?;
        if spans.is_empty() {
            return Ok(());
        }
        for (row, id) in self.db_id.iter().enumerate() {
            if let Some(&span) = spans.get(id) {
                self.spans.insert(row as u32, span);
            }
        }
        Ok(())
    }

    fn merge(shards: Vec<Builder>, fold: bool) -> Self {
        let mut artists = Interner::names(fold);
        let mut album_artists = Interner::names(fold);
        let mut albums = Interner::folded(fold);
        let mut genres = Interner::folded(fold);
        let mut codecs = Interner::default();
        let mut folders = Interner::default();
        let mut sources = Interner::default();
        let mut comments = Interner::folded(fold);
        let mut composers = Interner::folded(fold);
        let mut texts = builder::text_interners(fold);
        let mut text: [Option<Vec<u32>>; SHOWN] = Default::default();
        let mut extras = TagColumns::default();
        let total: usize = shards.iter().map(|s| s.db_id.len()).sum();

        let mut out = Builder::default();
        out.db_id.reserve(total);
        out.artist.reserve(total);
        out.album_artist.reserve(total);
        out.album.reserve(total);
        out.genre.reserve(total);
        out.year.reserve(total);
        out.month.reserve(total);
        out.day.reserve(total);
        out.disc_no.reserve(total);
        out.track_no.reserve(total);
        out.duration_ms.reserve(total);
        out.codec.reserve(total);
        out.bitrate_kbps.reserve(total);
        out.sample_rate_hz.reserve(total);
        out.bit_depth.reserve(total);
        out.rating.reserve(total);
        out.added.reserve(total);
        out.modified.reserve(total);
        out.intake.reserve(total);
        out.lyrics.reserve(total);
        out.track_gain.reserve(total);
        out.album_gain.reserve(total);
        out.bpm.reserve(total);
        out.bpm_source.reserve(total);
        out.sub.reserve(total);
        out.folder.reserve(total);
        out.source.reserve(total);
        out.comment.reserve(total);
        out.composer.reserve(total);
        out.original.reserve(total);

        // Sized up front, since growing by doubling can leave half of the space unused.
        let sized = |arena: fn(&Builder) -> &Arena| {
            let bytes = shards.iter().map(|shard| arena(shard).bytes_len()).sum();
            Arena::with_capacity(total, bytes)
        };
        out.title = sized(|shard| &shard.title);
        out.title_lower = sized(|shard| &shard.title_lower);
        out.title_sort = sized(|shard| &shard.title_sort);
        out.title_sort_lower = sized(|shard| &shard.title_sort_lower);
        out.file_name = sized(|shard| &shard.file_name);

        for shard in shards {
            if !out.title.fits(shard.title.bytes_len())
                || !out.title_lower.fits(shard.title_lower.bytes_len())
                || !out.title_sort.fits(shard.title_sort.bytes_len())
                || !out
                    .title_sort_lower
                    .fits(shard.title_sort_lower.bytes_len())
                || !out.file_name.fits(shard.file_name.bytes_len())
            {
                note_arena_overflow();
                continue;
            }
            let map_a = artists.absorb(&shard.artists);
            let map_aa = album_artists.absorb(&shard.album_artists);
            let map_b = albums.absorb(&shard.albums);
            let map_g = genres.absorb(&shard.genres);
            let map_c = codecs.absorb(&shard.codecs);
            let map_f = folders.absorb(&shard.folders);
            let map_s = sources.absorb(&shard.sources);
            let map_cm = comments.absorb(&shard.comments);
            let map_cp = composers.absorb(&shard.composers);

            extras.absorb(shard.extras, out.db_id.len() as u32);

            // A shard with no value for a tag adds empty rows only once some shard had one.
            let before = out.db_id.len();
            for at in 0..SHOWN {
                let map = texts[at].absorb(&shard.texts[at]);

                match (&mut text[at], &shard.text[at]) {
                    (Some(column), Some(from)) => {
                        column.extend(from.iter().map(|&s| map[s as usize]))
                    }

                    (Some(column), None) => column.resize(before + shard.db_id.len(), 0),

                    (None, Some(from)) => {
                        let mut column = Vec::with_capacity(total);
                        column.resize(before, 0);
                        column.extend(from.iter().map(|&s| map[s as usize]));
                        text[at] = Some(column);
                    }

                    (None, None) => {}
                }
            }

            out.db_id.extend_from_slice(&shard.db_id);
            out.title.append(&shard.title);
            out.title_lower.append(&shard.title_lower);
            out.title_sort.append(&shard.title_sort);
            out.title_sort_lower.append(&shard.title_sort_lower);
            out.file_name.append(&shard.file_name);
            out.artist
                .extend(shard.artist.iter().map(|&s| map_a[s as usize]));
            out.album_artist
                .extend(shard.album_artist.iter().map(|&s| map_aa[s as usize]));
            out.album
                .extend(shard.album.iter().map(|&s| map_b[s as usize]));
            out.genre
                .extend(shard.genre.iter().map(|&s| map_g[s as usize]));
            out.year.extend_from_slice(&shard.year);
            out.month.extend_from_slice(&shard.month);
            out.day.extend_from_slice(&shard.day);
            out.disc_no.extend_from_slice(&shard.disc_no);
            out.track_no.extend_from_slice(&shard.track_no);
            out.duration_ms.extend_from_slice(&shard.duration_ms);
            out.codec
                .extend(shard.codec.iter().map(|&s| map_c[s as usize]));
            out.bitrate_kbps.extend_from_slice(&shard.bitrate_kbps);
            out.sample_rate_hz.extend_from_slice(&shard.sample_rate_hz);
            out.bit_depth.extend_from_slice(&shard.bit_depth);
            out.rating.extend_from_slice(&shard.rating);
            out.added.extend_from_slice(&shard.added);
            out.modified.extend_from_slice(&shard.modified);
            out.intake.extend_from_slice(&shard.intake);
            out.lyrics.extend_from_slice(&shard.lyrics);
            out.track_gain.extend_from_slice(&shard.track_gain);
            out.album_gain.extend_from_slice(&shard.album_gain);
            out.bpm.extend_from_slice(&shard.bpm);
            out.bpm_source.extend_from_slice(&shard.bpm_source);
            out.sub.extend_from_slice(&shard.sub);
            out.folder
                .extend(shard.folder.iter().map(|&s| map_f[s as usize]));
            out.source
                .extend(shard.source.iter().map(|&s| map_s[s as usize]));
            out.comment
                .extend(shard.comment.iter().map(|&s| map_cm[s as usize]));
            out.composer
                .extend(shard.composer.iter().map(|&s| map_cp[s as usize]));
            out.original.extend_from_slice(&shard.original);
        }

        extras.shrink_to_fit();

        let rows = out.db_id.len();
        let plays = (0..rows).map(|_| AtomicU32::new(0)).collect();
        let last_played = (0..rows).map(|_| AtomicU32::new(0)).collect();

        let title_sort = if out.title_sort.is_blank() {
            None
        } else {
            Some((out.title_sort, out.title_sort_lower))
        };

        let comments = SymTable::from(comments);
        let (comment, comments) = if comments.strings.iter().all(String::is_empty) {
            (None, blank_comments())
        } else {
            (Some(out.comment), comments)
        };
        let composers = SymTable::from(composers);
        let (composer, composers) = if composers.strings.iter().all(String::is_empty) {
            (None, blank_comments())
        } else {
            (Some(out.composer), composers)
        };
        let original = out.original.iter().any(|&d| d != 0).then_some(out.original);

        let mut text_tables = texts.map(SymTable::from);
        for at in 0..SHOWN {
            if text_tables[at].strings.iter().all(String::is_empty) {
                text[at] = None;
                text_tables[at] = blank_comments();
            }
        }

        let sources = SymTable::from(sources);
        let browsable_source: Vec<bool> = sources
            .strings
            .iter()
            .map(|s| source_browsable(s))
            .collect();
        let browsable: Vec<bool> = out
            .source
            .iter()
            .map(|&sym| browsable_source[sym as usize])
            .collect();
        Projection {
            fold,
            nameless_last: false,
            db_id: out.db_id,
            title: out.title,
            title_lower: out.title_lower,
            file_name: out.file_name,
            title_sort,
            artist: out.artist,
            album_artist: out.album_artist,
            album: out.album,
            genre: out.genre,
            year: out.year,
            month: out.month,
            day: out.day,
            disc_no: out.disc_no,
            track_no: out.track_no,
            duration_ms: out.duration_ms,
            codec: out.codec,
            bitrate_kbps: out.bitrate_kbps,
            sample_rate_hz: out.sample_rate_hz,
            bit_depth: out.bit_depth,
            added: out.added,
            modified: out.modified,
            intake: out.intake,
            lyrics: out.lyrics.into_iter().map(AtomicU8::new).collect(),
            track_gain: out.track_gain,
            album_gain: out.album_gain,
            bpm: out.bpm,
            bpm_source: out.bpm_source,
            sub: out.sub,
            spans: HashMap::new(),
            rating: out.rating.into_iter().map(AtomicU8::new).collect(),
            plays,
            last_played,
            folder: out.folder,
            source: out.source,
            comment,
            composer,
            original,
            text,
            artists: SymTable::from(artists),
            album_artists: SymTable::from(album_artists),
            albums: SymTable::from(albums),
            genres: SymTable::from(genres),
            codecs: SymTable::from(codecs),
            folders: SymTable::from(folders),
            sources,
            comments,
            composers,
            texts: text_tables,
            extras,
            artist_ranks: OnceLock::new(),
            album_artist_ranks: OnceLock::new(),
            album_ranks: OnceLock::new(),
            genre_ranks: OnceLock::new(),
            codec_ranks: OnceLock::new(),
            comment_ranks: OnceLock::new(),
            composer_ranks: OnceLock::new(),
            composer_names: OnceLock::new(),
            text_ranks: Default::default(),
            text_names: Default::default(),
            sort_ranks: OnceLock::new(),
            file_name_ranks: OnceLock::new(),
            distinct_artists: OnceLock::new(),
            distinct_albums: OnceLock::new(),
            genre_terms: OnceLock::new(),
            distinct_genres: OnceLock::new(),
            dead: vec![false; rows],
            dead_rows: 0,
            browsable,
            hidden: Vec::new(),
            held_out: Vec::new(),
            saved: HashSet::new(),
            sym_index: None,
        }
    }

    pub fn resolve(&self, row: u32) -> RowView<'_> {
        let i = row as usize;
        RowView {
            title: self.title.get(i),
            artist: &self.artists.strings[self.artist[i] as usize],
            album_artist: &self.album_artists.strings[self.album_artist[i] as usize],
            album: &self.albums.strings[self.album[i] as usize],
            title_sort: self.title_sort(i),
            artist_sort: self.artists.sort_name(self.artist[i] as usize),
            album_artist_sort: self.album_artists.sort_name(self.album_artist[i] as usize),
            album_sort: self.albums.sort_name(self.album[i] as usize),
            genre: &self.genres.strings[self.genre[i] as usize],
            year: self.year[i],
            month: self.month[i],
            day: self.day[i],
            disc_no: self.disc_no[i],
            track_no: self.track_no[i],
            duration_ms: self.duration_ms[i],
            codec: &self.codecs.strings[self.codec[i] as usize],
            bitrate_kbps: self.bitrate_kbps[i],
            sample_rate_hz: self.sample_rate_hz[i],
            bit_depth: self.bit_depth[i],
            rating: self.rating[i].load(Ordering::Relaxed),
            plays: self.plays[i].load(Ordering::Relaxed),
            added: self.added[i],
            modified: self.modified[i].into(),
            intake: self.intake[i].into(),
            lyrics: self.lyrics_known(i),
            track_gain_db: unpack_gain(self.track_gain[i]),
            album_gain_db: unpack_gain(self.album_gain[i]),
            bpm: unpack_bpm(self.bpm[i]),
            bpm_source: self.bpm_source[i],
            folder: &self.folders.strings[self.folder[i] as usize],
            source: &self.sources.strings[self.source[i] as usize],
            sub: self.sub[i],
            comment: self.comment(i),
            composer: self.composer(i),
            original_date: self.original_date(i),
            texts: TextTag::SHOWN.map(|tag| self.text(tag, i)),
        }
    }

    pub fn has_lyrics(&self, row: usize) -> bool {
        self.lyrics_known(row) == Some(true)
    }

    fn lyrics_known(&self, row: usize) -> Option<bool> {
        crate::lyrics::held::known(self.lyrics[row].load(Ordering::Relaxed))
    }

    pub fn has_original_dates(&self) -> bool {
        self.original.is_some()
    }

    pub fn original_date(&self, row: usize) -> crate::year::Date {
        unpack_original(self.original.as_ref().map_or(0, |column| column[row]))
    }

    /// The original date where the track has one with a year, its own date otherwise. What
    /// the Original year sort and grouping go by.
    pub fn original_or_own(&self, row: usize) -> crate::year::Date {
        match self.original_date(row) {
            date if date.year != 0 => date,
            _ => crate::year::Date {
                year: self.year[row],
                month: self.month[row],
                day: self.day[row],
            },
        }
    }

    pub fn comment_sym(&self, row: usize) -> u32 {
        self.comment.as_ref().map_or(0, |column| column[row])
    }

    pub fn comment(&self, row: usize) -> &str {
        &self.comments.strings[self.comment_sym(row) as usize]
    }

    pub fn composer_sym(&self, row: usize) -> u32 {
        self.composer.as_ref().map_or(0, |column| column[row])
    }

    pub fn composer(&self, row: usize) -> &str {
        &self.composers.strings[self.composer_sym(row) as usize]
    }

    /// Whether any track has a value for `tag`.
    pub fn has_text(&self, tag: TextTag) -> bool {
        tag.slot().is_some_and(|at| self.text[at].is_some())
    }

    pub fn text_sym(&self, tag: TextTag, row: usize) -> u32 {
        tag.slot()
            .and_then(|at| self.text[at].as_ref())
            .map_or(0, |column| column[row])
    }

    pub fn text(&self, tag: TextTag, row: usize) -> &str {
        &self.text_table(tag).strings[self.text_sym(tag, row) as usize]
    }

    pub fn extra(&self, tag: ExtraTag, row: u32) -> &str {
        self.extras.get(tag).map_or("", |column| column.value(row))
    }

    pub fn extras(&self) -> &TagColumns {
        &self.extras
    }

    /// Every value of `tag`, whole. A tag outside `TextTag::SHOWN` has only the empty one.
    pub fn text_table(&self, tag: TextTag) -> &SymTable {
        static BLANK: OnceLock<SymTable> = OnceLock::new();

        match tag.slot() {
            Some(at) => &self.texts[at],
            None => BLANK.get_or_init(blank_comments),
        }
    }

    /// The single values inside every value of `tag`, split the way composers are.
    pub fn text_names(&self, tag: TextTag) -> &ComposerNames {
        static NONE: OnceLock<ComposerNames> = OnceLock::new();

        match tag.slot() {
            Some(at) => self.text_names[at]
                .get_or_init(|| Box::new(ComposerNames::new(&self.texts[at], self.fold))),

            None => NONE.get_or_init(|| ComposerNames::new(&blank_comments(), false)),
        }
    }

    /// The single names inside every composer string, for placing a track under each of them.
    pub fn composer_names(&self) -> &ComposerNames {
        self.composer_names
            .get_or_init(|| Box::new(ComposerNames::new(&self.composers, self.fold)))
    }

    pub fn title_sort(&self, row: usize) -> &str {
        match &self.title_sort {
            Some((display, _)) => display.get(row),
            None => "",
        }
    }

    fn title_sort_lowered(&self, row: usize) -> &str {
        match &self.title_sort {
            Some((_, lower)) => lower.get(row),
            None => "",
        }
    }

    pub fn title_sort_key(&self, row: usize) -> &str {
        match &self.title_sort {
            Some((_, lower)) => match lower.get(row) {
                "" => self.title_lower.get(row),
                s => s,
            },
            None => self.title_lower.get(row),
        }
    }

    pub fn span(&self, row: u32) -> Option<crate::cue::Span> {
        self.spans.get(&row).copied()
    }

    pub fn apply_upserts(
        &mut self,
        shard: Builder,
        index: &HashMap<i64, u32>,
        plays: &HashMap<i64, crate::listens::Played>,
        spans: &HashMap<i64, crate::cue::Span>,
    ) -> Option<Patch> {
        if shard.overflowed {
            return None;
        }
        if shard.db_id.is_empty() {
            return Some(Patch::default());
        }

        if self.title_sort.is_none() && !shard.title_sort.is_blank() {
            let mut display = Arena::default();
            let mut lower = Arena::default();
            for _ in 0..self.len() {
                display.push("");
                lower.push("");
            }
            self.title_sort = Some((display, lower));
        }

        let sort_fits = match &self.title_sort {
            Some((display, lower)) => {
                display.fits(shard.title_sort.bytes_len())
                    && lower.fits(shard.title_sort_lower.bytes_len())
            }
            None => true,
        };
        if !sort_fits
            || !self.title.fits(shard.title.bytes_len())
            || !self.title_lower.fits(shard.title_lower.bytes_len())
            || !self.file_name.fits(shard.file_name.bytes_len())
        {
            note_arena_overflow();
            return None;
        }

        let fold = self.fold;
        let mut sym = self.sym_index.take().unwrap_or_default();
        let a = absorb_shard(&mut self.artists, &mut sym.artists, fold, &shard.artists);
        let aa = absorb_shard(
            &mut self.album_artists,
            &mut sym.album_artists,
            fold,
            &shard.album_artists,
        );
        let b = absorb_shard(&mut self.albums, &mut sym.albums, fold, &shard.albums);
        let g = absorb_shard(&mut self.genres, &mut sym.genres, fold, &shard.genres);
        let c = absorb_shard(&mut self.codecs, &mut sym.codecs, false, &shard.codecs);
        let f = absorb_shard(&mut self.folders, &mut sym.folders, false, &shard.folders);
        let s = absorb_shard(&mut self.sources, &mut sym.sources, false, &shard.sources);
        let cm = absorb_shard(&mut self.comments, &mut sym.comments, fold, &shard.comments);
        let cp = absorb_shard(
            &mut self.composers,
            &mut sym.composers,
            fold,
            &shard.composers,
        );
        let text: Vec<builder::Absorbed> = (0..SHOWN)
            .map(|at| {
                absorb_shard(
                    &mut self.texts[at],
                    &mut sym.texts[at],
                    fold,
                    &shard.texts[at],
                )
            })
            .collect();
        self.sym_index = Some(sym);

        if self.comment.is_none() && shard.comments.table.iter().any(|c| !c.is_empty()) {
            self.comment = Some(vec![0; self.len()]);
        }
        if self.composer.is_none() && shard.composers.table.iter().any(|c| !c.is_empty()) {
            self.composer = Some(vec![0; self.len()]);
        }
        if self.original.is_none() && shard.original.iter().any(|&d| d != 0) {
            self.original = Some(vec![0; self.len()]);
        }
        for at in 0..SHOWN {
            if self.text[at].is_none() && shard.text[at].is_some() {
                self.text[at] = Some(vec![0; self.len()]);
            }
        }
        let tables = [&a, &aa, &b, &g, &c, &f, &s, &cm, &cp];
        let symbols_moved = tables.iter().copied().chain(&text).any(|t| t.moved);

        let reordered = tables.iter().copied().chain(&text).any(|t| t.reordered);
        let (map_a, map_aa, map_b, map_g, map_c, map_f, map_s, map_cm, map_cp) = (
            a.map, aa.map, b.map, g.map, c.map, f.map, s.map, cm.map, cp.map,
        );

        self.extras.absorb(shard.extras, self.db_id.len() as u32);

        let mut patch = Patch {
            reordered,
            ..Patch::default()
        };
        for i in 0..shard.db_id.len() {
            let id = shard.db_id[i];
            let row = self.db_id.len() as u32;
            self.db_id.push(id);

            self.title.push(shard.title.get(i));
            self.title_lower.push(shard.title_lower.get(i));
            self.file_name.push(shard.file_name.get(i));
            if let Some((display, lower)) = &mut self.title_sort {
                display.push(shard.title_sort.get(i));
                lower.push(shard.title_sort_lower.get(i));
            }
            self.artist.push(map_a[shard.artist[i] as usize]);
            self.album_artist
                .push(map_aa[shard.album_artist[i] as usize]);
            self.album.push(map_b[shard.album[i] as usize]);
            self.genre.push(map_g[shard.genre[i] as usize]);
            self.year.push(shard.year[i]);
            self.month.push(shard.month[i]);
            self.day.push(shard.day[i]);
            self.disc_no.push(shard.disc_no[i]);
            self.track_no.push(shard.track_no[i]);
            self.duration_ms.push(shard.duration_ms[i]);
            self.codec.push(map_c[shard.codec[i] as usize]);
            self.bitrate_kbps.push(shard.bitrate_kbps[i]);
            self.sample_rate_hz.push(shard.sample_rate_hz[i]);
            self.bit_depth.push(shard.bit_depth[i]);
            self.rating.push(AtomicU8::new(shard.rating[i]));
            let played = plays.get(&id).copied().unwrap_or_default();
            self.plays.push(AtomicU32::new(played.count));
            self.last_played.push(AtomicU32::new(played.last));
            self.added.push(shard.added[i]);
            self.modified.push(shard.modified[i]);
            self.intake.push(shard.intake[i]);
            self.lyrics.push(AtomicU8::new(shard.lyrics[i]));
            self.track_gain.push(shard.track_gain[i]);
            self.album_gain.push(shard.album_gain[i]);
            self.bpm.push(shard.bpm[i]);
            self.bpm_source.push(shard.bpm_source[i]);
            self.sub.push(shard.sub[i]);
            self.folder.push(map_f[shard.folder[i] as usize]);
            let source = map_s[shard.source[i] as usize];
            self.source.push(source);
            if let Some(column) = &mut self.comment {
                column.push(map_cm[shard.comment[i] as usize]);
            }
            if let Some(column) = &mut self.composer {
                column.push(map_cp[shard.composer[i] as usize]);
            }
            if let Some(column) = &mut self.original {
                column.push(shard.original[i]);
            }
            for (at, absorbed) in text.iter().enumerate() {
                if let Some(column) = &mut self.text[at] {
                    let from = shard.text[at].as_ref().map_or(0, |from| from[i]);
                    column.push(absorbed.map[from as usize]);
                }
            }
            self.dead.push(false);
            self.browsable.push(
                source_browsable(&self.sources.strings[source as usize])
                    && !self.source_hidden(source),
            );
            if let Some(&span) = spans.get(&id) {
                self.spans.insert(row, span);
            }
            if let Some(&old) = index.get(&id)
                && !self.dead[old as usize]
            {
                self.dead[old as usize] = true;
                self.dead_rows += 1;
                self.spans.remove(&old);
                patch.dropped.push(old);
            }
            patch.added.push(row);
        }
        self.invalidate(symbols_moved);
        Some(patch)
    }

    pub fn remove_ids(&mut self, ids: &[i64], index: &HashMap<i64, u32>) -> Patch {
        let mut patch = Patch::default();
        for &id in ids {
            let Some(&row) = index.get(&id) else {
                continue;
            };
            if self.dead[row as usize] {
                continue;
            }
            self.dead[row as usize] = true;
            self.dead_rows += 1;
            self.spans.remove(&row);
            patch.dropped.push(row);
            patch.gone.push(id);
        }
        if !patch.dropped.is_empty() {
            self.invalidate(false);
        }
        patch
    }

    pub fn patch_order(&self, order: &[u32], patch: &Patch) -> Vec<u32> {
        let canonical = self.canonical();
        let key = |row: u32| canonical(row as usize);

        let position_of = |row: u32| -> Option<usize> {
            let here = key(row);
            let start = order.partition_point(|&other| key(other) < here);
            for (at, &other) in order[start..].iter().enumerate() {
                if other == row {
                    return Some(start + at);
                }
                if key(other) != here {
                    break;
                }
            }
            order.iter().position(|&other| other == row)
        };

        let mut fresh: Vec<u32> = patch
            .added
            .iter()
            .copied()
            .filter(|&row| self.browsable[row as usize])
            .collect();
        fresh.sort_unstable_by_key(|&row| key(row));
        let mut events: Vec<(usize, Option<u32>)> =
            Vec::with_capacity(fresh.len() + patch.dropped.len());
        for &row in &fresh {
            let here = key(row);
            events.push((order.partition_point(|&other| key(other) < here), Some(row)));
        }
        for &row in &patch.dropped {
            if !self.browsable[row as usize] {
                continue;
            }
            if let Some(at) = position_of(row) {
                events.push((at, None));
            }
        }

        events.sort_by_key(|&(at, row)| (at, row.is_none()));

        let mut out = Vec::with_capacity(order.len() + patch.added.len());
        let mut cursor = 0;
        for (at, row) in events {
            if at > cursor {
                out.extend_from_slice(&order[cursor..at]);
                cursor = at;
            }
            match row {
                Some(row) => out.push(row),
                None => cursor = at + 1,
            }
        }
        out.extend_from_slice(&order[cursor.min(order.len())..]);
        out
    }

    fn invalidate(&mut self, symbols_moved: bool) {
        self.distinct_artists = OnceLock::new();
        self.distinct_albums = OnceLock::new();
        self.genre_terms = OnceLock::new();
        self.distinct_genres = OnceLock::new();
        self.file_name_ranks = OnceLock::new();
        if symbols_moved {
            self.artist_ranks = OnceLock::new();
            self.album_artist_ranks = OnceLock::new();
            self.album_ranks = OnceLock::new();
            self.genre_ranks = OnceLock::new();
            self.codec_ranks = OnceLock::new();
            self.comment_ranks = OnceLock::new();
            self.composer_ranks = OnceLock::new();
            self.composer_names = OnceLock::new();
            self.text_ranks = Default::default();
            self.text_names = Default::default();
            self.sort_ranks = OnceLock::new();
        }
    }

    pub fn heap_bytes(&self) -> usize {
        (self.db_id.capacity() + self.added.capacity()) * 8
            + self.title.heap_bytes()
            + self.title_lower.heap_bytes()
            + self.file_name.heap_bytes()
            + self.file_name_ranks.get().map_or(0, Vec::capacity) * 4
            + self
                .title_sort
                .as_ref()
                .map_or(0, |(d, l)| d.heap_bytes() + l.heap_bytes())
            + (self.artist.capacity()
                + self.album_artist.capacity()
                + self.album.capacity()
                + self.genre.capacity()
                + self.codec.capacity()
                + self.folder.capacity()
                + self.source.capacity()
                + self.comment.as_ref().map_or(0, Vec::capacity)
                + self.composer.as_ref().map_or(0, Vec::capacity)
                + self.original.as_ref().map_or(0, Vec::capacity)
                + self.text.iter().flatten().map(Vec::capacity).sum::<usize>())
                * 4
            + (self.year.capacity()
                + self.disc_no.capacity()
                + self.track_no.capacity()
                + self.bitrate_kbps.capacity())
                * 2
            + (self.duration_ms.capacity()
                + self.sample_rate_hz.capacity()
                + self.modified.capacity()
                + self.intake.capacity())
                * 4
            + self.rating.capacity()
            + self.lyrics.capacity()
            + self.month.capacity()
            + self.day.capacity()
            + self.bit_depth.capacity()
            + (self.plays.capacity() + self.last_played.capacity()) * 4
            + self.artists.heap_bytes()
            + self.album_artists.heap_bytes()
            + self.albums.heap_bytes()
            + self.genres.heap_bytes()
            + self.codecs.heap_bytes()
            + self.folders.heap_bytes()
            + self.sources.heap_bytes()
            + self.comments.heap_bytes()
            + self.composers.heap_bytes()
            + self.texts.iter().map(SymTable::heap_bytes).sum::<usize>()
            + self.extras.heap_bytes()
            + self.dead.capacity()
            + self.browsable.capacity()
            + self.hidden.capacity()
            + self.held_out.capacity()
            + self.saved.capacity() * std::mem::size_of::<u32>()
            + self.sym_index.as_ref().map_or(0, |i| i.heap_bytes())
    }
}

#[cfg(test)]
mod tests;

/// The single values inside a table of joined ones: composers, or a shown text tag's values.
pub struct ComposerNames {
    /// Each name once, in group order. An empty name, for tracks with no composer, sorts first.
    pub names: Vec<String>,
    /// Per composer symbol, the place in `names` of each name it holds.
    pub of: Vec<Box<[u32]>>,
}

impl ComposerNames {
    fn new(composers: &SymTable, fold: bool) -> Self {
        Self::of(composers.strings.iter().map(String::as_str), fold)
    }

    /// The single names inside each of `values`, a value's place being its symbol.
    pub(crate) fn of<'a>(values: impl Iterator<Item = &'a str>, fold: bool) -> Self {
        let norm = |s: &str| {
            if fold {
                crate::fold::fold(s)
            } else {
                s.to_string()
            }
        };

        // First casing seen wins the display, the way a folded library merges symbols.
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut names: Vec<String> = Vec::new();
        let mut held: Vec<Vec<usize>> = Vec::with_capacity(values.size_hint().0);
        for s in values {
            let mut items: Vec<&str> = composer_items(s).collect();
            if items.is_empty() {
                items.push("");
            }

            let mut ids: Vec<usize> = items
                .into_iter()
                .map(|item| {
                    *seen.entry(norm(item)).or_insert_with(|| {
                        names.push(item.to_string());
                        names.len() - 1
                    })
                })
                .collect();
            ids.sort_unstable();
            ids.dedup();
            held.push(ids);
        }

        let mut order: Vec<usize> = (0..names.len()).collect();
        order.sort_by_cached_key(|&id| crate::fold::fold(&names[id]));
        let mut rank = vec![0u32; names.len()];
        for (at, &id) in order.iter().enumerate() {
            rank[id] = at as u32;
        }

        ComposerNames {
            names: order.iter().map(|&id| names[id].clone()).collect(),
            of: held
                .into_iter()
                .map(|ids| ids.into_iter().map(|id| rank[id]).collect())
                .collect(),
        }
    }

    pub fn heap_bytes(&self) -> usize {
        self.names.iter().map(|n| n.capacity() + 24).sum::<usize>()
            + self.of.iter().map(|ids| ids.len() * 4 + 16).sum::<usize>()
    }
}
