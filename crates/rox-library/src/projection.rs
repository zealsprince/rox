use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use memchr::memmem;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::store;

const CHUNK: usize = 65_536;

pub struct Arena {
    bytes: String,
    offsets: Vec<u32>,
}

impl Default for Arena {
    fn default() -> Self {
        Arena {
            bytes: String::new(),
            offsets: vec![0],
        }
    }
}

fn note_arena_overflow() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        log::error!(
            "projection: the title arena hit its 4 GiB ceiling; \
             rows are being dropped and incremental updates fall back to a full reload"
        );
    });
}

impl Arena {
    fn checked_end(current: usize, added: usize) -> Option<u32> {
        u32::try_from(current.checked_add(added)?).ok()
    }

    fn fits(&self, added: usize) -> bool {
        Self::checked_end(self.bytes.len(), added).is_some()
    }

    fn bytes_len(&self) -> usize {
        self.bytes.len()
    }

    /// On false the caller must drop the whole row: the columns are positional, so a partial row
    /// shifts every row after it.
    fn push(&mut self, s: &str) -> bool {
        let Some(end) = Self::checked_end(self.bytes.len(), s.len()) else {
            note_arena_overflow();
            return false;
        };
        self.bytes.push_str(s);
        self.offsets.push(end);
        true
    }

    fn push_folded(&mut self, s: &str) -> bool {
        if s.is_ascii() {
            if !self.fits(s.len()) {
                note_arena_overflow();
                return false;
            }
            self.bytes
                .extend(s.bytes().map(|b| b.to_ascii_lowercase() as char));
        } else {
            let folded = crate::fold::fold(s);
            if !self.fits(folded.len()) {
                note_arena_overflow();
                return false;
            }
            self.bytes.push_str(&folded);
        }
        self.offsets.push(self.bytes.len() as u32);
        true
    }

    fn pop(&mut self) {
        if self.offsets.len() > 1 {
            self.offsets.pop();
            let end = *self.offsets.last().expect("the base offset always stays");
            self.bytes.truncate(end as usize);
        }
    }

    fn is_blank(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn get(&self, i: usize) -> &str {
        &self.bytes[self.offsets[i] as usize..self.offsets[i + 1] as usize]
    }

    fn append(&mut self, other: &Arena) -> bool {
        let Some(_) = Self::checked_end(self.bytes.len(), other.bytes.len()) else {
            note_arena_overflow();
            return false;
        };
        let base = self.bytes.len() as u32;
        self.bytes.push_str(&other.bytes);
        self.offsets
            .extend(other.offsets[1..].iter().map(|o| o + base));
        true
    }

    pub fn heap_bytes(&self) -> usize {
        self.bytes.capacity() + self.offsets.capacity() * 4
    }
}

#[derive(Default)]
struct Interner {
    fold: bool,
    map: HashMap<Box<str>, u32>,
    table: Vec<String>,
    variants: Vec<HashMap<String, u32>>,
    sorts: Vec<HashMap<String, u32>>,
}

impl Interner {
    fn folded(fold: bool) -> Self {
        Interner {
            fold,
            ..Default::default()
        }
    }

    fn intern(&mut self, s: &str, sort: &str) -> u32 {
        self.intern_weighted(s, sort, 1)
    }

    fn intern_weighted(&mut self, s: &str, sort: &str, weight: u32) -> u32 {
        let sym = self.intern_name(s, weight);
        if !sort.is_empty() {
            *self.sorts[sym as usize]
                .entry(sort.to_string())
                .or_default() += weight;
        }
        sym
    }

    fn intern_name(&mut self, s: &str, weight: u32) -> u32 {
        if self.fold {
            let key = s.to_lowercase();
            if let Some(&sym) = self.map.get(key.as_str()) {
                *self.variants[sym as usize]
                    .entry(s.to_string())
                    .or_default() += weight;
                return sym;
            }
            let sym = self.table.len() as u32;
            self.map.insert(key.into_boxed_str(), sym);
            self.table.push(s.to_string());
            self.variants.push(HashMap::from([(s.to_string(), weight)]));
            self.sorts.push(HashMap::new());
            return sym;
        }
        if let Some(&sym) = self.map.get(s) {
            return sym;
        }
        let sym = self.table.len() as u32;
        self.map.insert(s.into(), sym);
        self.table.push(s.to_string());
        self.sorts.push(HashMap::new());
        sym
    }

    fn display(&self, sym: usize) -> &str {
        if self.fold {
            weighted_pick(&self.variants[sym])
                .map(String::as_str)
                .unwrap_or(&self.table[sym])
        } else {
            &self.table[sym]
        }
    }

    fn absorb(&mut self, other: &Interner) -> Vec<u32> {
        if !self.fold {
            return other
                .table
                .iter()
                .enumerate()
                .map(|(sym, s)| {
                    let mapped = self.intern_weighted(s, "", 1);
                    self.absorb_sorts(mapped, &other.sorts[sym]);
                    mapped
                })
                .collect();
        }
        other
            .table
            .iter()
            .enumerate()
            .map(|(sym, s)| {
                let mut mapped = self.intern_weighted(s, "", 0);
                for (variant, &weight) in &other.variants[sym] {
                    mapped = self.intern_weighted(variant, "", weight);
                }
                self.absorb_sorts(mapped, &other.sorts[sym]);
                mapped
            })
            .collect()
    }

    fn absorb_sorts(&mut self, sym: u32, sorts: &HashMap<String, u32>) {
        for (sort, &weight) in sorts {
            *self.sorts[sym as usize].entry(sort.clone()).or_default() += weight;
        }
    }
}

fn weighted_pick(counts: &HashMap<String, u32>) -> Option<&String> {
    counts
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(s, _)| s)
}

pub struct SymTable {
    pub strings: Vec<String>,
    pub lower: Vec<String>,
    pub sort: Vec<String>,
    pub sort_lower: Vec<String>,
}

impl From<Interner> for SymTable {
    fn from(mut interner: Interner) -> Self {
        let strings: Vec<String> = if interner.fold {
            std::mem::take(&mut interner.table)
                .into_iter()
                .zip(&interner.variants)
                .map(|(first, variants)| weighted_pick(variants).cloned().unwrap_or(first))
                .collect()
        } else {
            std::mem::take(&mut interner.table)
        };
        let lower = strings.par_iter().map(|s| crate::fold::fold(s)).collect();

        let sort: Vec<String> = interner
            .sorts
            .iter()
            .map(|sorts| weighted_pick(sorts).cloned().unwrap_or_default())
            .collect();
        let (sort, sort_lower) = if sort.iter().all(String::is_empty) {
            (Vec::new(), Vec::new())
        } else {
            let folded = sort.par_iter().map(|s| crate::fold::fold(s)).collect();
            (sort, folded)
        };
        SymTable {
            strings,
            lower,
            sort,
            sort_lower,
        }
    }
}

impl SymTable {
    fn heap_bytes(&self) -> usize {
        self.strings
            .iter()
            .chain(self.lower.iter())
            .chain(self.sort.iter())
            .chain(self.sort_lower.iter())
            .map(|s| s.capacity() + 24)
            .sum()
    }

    pub fn sort_name(&self, sym: usize) -> &str {
        self.sort.get(sym).map(String::as_str).unwrap_or("")
    }

    fn sort_lowered(&self, sym: usize) -> &str {
        self.sort_lower.get(sym).map(String::as_str).unwrap_or("")
    }

    fn lookup_key(&self, sym: usize, fold: bool) -> Box<str> {
        if fold {
            self.strings[sym].to_lowercase().into()
        } else {
            self.strings[sym].as_str().into()
        }
    }

    fn push_symbol(&mut self, display: &str, sort: &str) -> u32 {
        let sym = self.strings.len() as u32;

        if !self.sort.is_empty() || !sort.is_empty() {
            self.fill_sorts();
            self.sort.push(sort.to_string());
            self.sort_lower.push(crate::fold::fold(sort));
        }
        self.strings.push(display.to_string());
        self.lower.push(crate::fold::fold(display));
        sym
    }

    fn adopt_sort(&mut self, sym: usize, sort: &str) -> bool {
        if sort.is_empty() || !self.sort_name(sym).is_empty() {
            return false;
        }
        self.fill_sorts();
        self.sort[sym] = sort.to_string();
        self.sort_lower[sym] = crate::fold::fold(sort);
        true
    }

    fn fill_from_meta(&mut self, meta: &HashMap<String, String>) -> usize {
        let mut filled = 0;
        for sym in 0..self.strings.len() {
            if !self.sort_name(sym).is_empty() {
                continue;
            }

            let Some(sort) = meta.get(&self.strings[sym]).cloned() else {
                continue;
            };
            if self.adopt_sort(sym, &sort) {
                filled += 1;
            }
        }
        filled
    }

    fn fill_sorts(&mut self) {
        if self.sort.len() < self.strings.len() {
            self.sort.resize(self.strings.len(), String::new());
            self.sort_lower.resize(self.strings.len(), String::new());
        }
    }

    pub fn sort_key(&self, sym: usize) -> &str {
        match self.sort_lower.get(sym) {
            Some(s) if !s.is_empty() => s,
            _ => &self.lower[sym],
        }
    }
}

pub const NO_GAIN: i16 = i16::MIN;

fn pack_gain(db: Option<f32>) -> i16 {
    match db {
        Some(db) if db.is_finite() => {
            let cdb = (db * 100.).round();
            if cdb <= NO_GAIN as f32 + 1. || cdb >= i16::MAX as f32 {
                NO_GAIN
            } else {
                cdb as i16
            }
        }
        _ => NO_GAIN,
    }
}

pub fn unpack_gain(cdb: i16) -> Option<f32> {
    (cdb != NO_GAIN).then(|| cdb as f32 / 100.)
}

pub const NO_BPM: u16 = 0;

fn pack_bpm(bpm: Option<f32>) -> u16 {
    match bpm {
        Some(bpm) if (crate::tempo::SLOWEST..=crate::tempo::FASTEST).contains(&bpm) => {
            (bpm * 100.).round() as u16
        }
        _ => NO_BPM,
    }
}

pub fn unpack_bpm(cbpm: u16) -> Option<f32> {
    (cbpm != NO_BPM).then(|| cbpm as f32 / 100.)
}

#[derive(Default)]
pub struct Builder {
    db_id: Vec<i64>,
    title: Arena,
    title_lower: Arena,
    title_sort: Arena,
    title_sort_lower: Arena,
    artist: Vec<u32>,
    album_artist: Vec<u32>,
    album: Vec<u32>,
    genre: Vec<u32>,
    year: Vec<u16>,
    month: Vec<u8>,
    day: Vec<u8>,
    disc_no: Vec<u16>,
    track_no: Vec<u16>,
    duration_ms: Vec<u32>,
    codec: Vec<u32>,
    bitrate_kbps: Vec<u16>,
    sample_rate_hz: Vec<u32>,
    bit_depth: Vec<u8>,
    rating: Vec<u8>,
    added: Vec<i64>,
    track_gain: Vec<i16>,
    album_gain: Vec<i16>,
    bpm: Vec<u16>,
    bpm_source: Vec<crate::tempo::Source>,
    sub: Vec<u16>,
    folder: Vec<u32>,
    source: Vec<u32>,
    comment: Vec<u32>,
    artists: Interner,
    album_artists: Interner,
    albums: Interner,
    genres: Interner,
    codecs: Interner,
    folders: Interner,
    sources: Interner,
    comments: Interner,
    overflowed: bool,
}

impl Builder {
    fn new(fold: bool) -> Self {
        Builder {
            artists: Interner::folded(fold),
            album_artists: Interner::folded(fold),
            albums: Interner::folded(fold),
            genres: Interner::folded(fold),
            comments: Interner::folded(fold),
            ..Default::default()
        }
    }

    fn lay_meta_sorts(&mut self, conn: &rusqlite::Connection) -> rusqlite::Result<()> {
        if self.db_id.is_empty() {
            return Ok(());
        }
        let artists = crate::artist_meta::load_all(conn)?;
        lay_over(&mut self.artists, &artists);
        lay_over(&mut self.album_artists, &artists);
        let albums = crate::album_meta::load_all(conn)?;
        lay_over(&mut self.albums, &albums);
        let titles = meta_titles_for(conn, &self.db_id)?;
        self.lay_meta_titles(&titles);
        Ok(())
    }

    fn lay_meta_titles(&mut self, meta: &HashMap<i64, String>) {
        if meta.is_empty() {
            return;
        }
        let mut display = Arena::default();
        let mut lower = Arena::default();
        for i in 0..self.db_id.len() {
            let from_file = self.title_sort.get(i);
            let sort = if from_file.is_empty() {
                meta.get(&self.db_id[i]).map(String::as_str).unwrap_or("")
            } else {
                from_file
            };
            if !display.push(sort) || !lower.push_folded(sort) {
                return;
            }
        }
        self.title_sort = display;
        self.title_sort_lower = lower;
    }

    fn push_text(&mut self, title: &str, title_sort: &str) -> bool {
        if self.title.push(title) {
            if self.title_lower.push_folded(title) {
                if self.title_sort.push(title_sort) {
                    if self.title_sort_lower.push_folded(title_sort) {
                        return true;
                    }
                    self.title_sort.pop();
                }
                self.title_lower.pop();
            }
            self.title.pop();
        }
        false
    }

    fn push(&mut self, row: store::ScanRow<'_>) -> bool {
        if !self.push_text(row.title, row.title_sort) {
            self.overflowed = true;
            return false;
        }
        self.db_id.push(row.id);
        self.artist
            .push(self.artists.intern(row.artist, row.artist_sort));
        self.album_artist.push(
            self.album_artists
                .intern(row.album_artist, row.album_artist_sort),
        );
        self.album
            .push(self.albums.intern(row.album, row.album_sort));
        self.genre.push(self.genres.intern(row.genre, ""));
        self.year.push(row.year);
        self.month.push(row.month);
        self.day.push(row.day);
        self.disc_no.push(row.disc_no);
        self.track_no.push(row.track_no);
        self.duration_ms.push(row.duration_ms);
        self.codec.push(self.codecs.intern(row.codec, ""));
        self.bitrate_kbps.push(row.bitrate_kbps);
        self.sample_rate_hz.push(row.sample_rate_hz);
        self.bit_depth.push(row.bit_depth);
        self.rating.push(row.rating);
        self.added.push(row.added);
        self.track_gain.push(pack_gain(row.track_gain_db));
        self.album_gain.push(pack_gain(row.album_gain_db));
        self.bpm.push(pack_bpm(row.bpm));
        self.bpm_source.push(row.bpm_source);
        self.sub.push(row.sub);

        let folder = if row.source == crate::cue::LOCAL {
            Path::new(row.path)
                .parent()
                .map(|p| p.to_string_lossy())
                .unwrap_or_default()
        } else {
            std::borrow::Cow::Borrowed("")
        };
        self.folder.push(self.folders.intern(&folder, ""));
        self.source.push(self.sources.intern(row.source, ""));
        self.comment.push(self.comments.intern(row.comment, ""));
        true
    }

    pub fn len(&self) -> usize {
        self.db_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.db_id.is_empty()
    }

    pub fn ids(&self) -> &[i64] {
        &self.db_id
    }
}

fn lay_over(interner: &mut Interner, meta: &HashMap<String, String>) {
    if meta.is_empty() {
        return;
    }
    for sym in 0..interner.table.len() {
        if !interner.sorts[sym].is_empty() {
            continue;
        }
        let Some(sort) = meta.get(interner.display(sym)).cloned() else {
            continue;
        };
        interner.sorts[sym].insert(sort, 1);
    }
}

fn meta_titles_for(
    conn: &rusqlite::Connection,
    ids: &[i64],
) -> rusqlite::Result<HashMap<i64, String>> {
    let mut stmt = conn.prepare_cached("SELECT title_sort FROM track_meta WHERE track_id = ?1")?;
    let mut out = HashMap::new();
    for &id in ids {
        let sort: Option<String> =
            stmt.query_row([id], |row| row.get(0))
                .or_else(|err| match err {
                    rusqlite::Error::QueryReturnedNoRows => Ok(None),
                    other => Err(other),
                })?;
        if let Some(sort) = sort.filter(|s| !s.is_empty()) {
            out.insert(id, sort);
        }
    }
    Ok(out)
}

fn absorb_shard(
    table: &mut SymTable,
    slot: &mut Option<HashMap<Box<str>, u32>>,
    fold: bool,
    other: &Interner,
) -> Absorbed {
    let map = slot.get_or_insert_with(|| {
        (0..table.strings.len())
            .map(|sym| (table.lookup_key(sym, fold), sym as u32))
            .collect()
    });
    let mut absorbed = Absorbed {
        map: Vec::with_capacity(other.table.len()),
        moved: false,
        reordered: false,
    };
    for sym in 0..other.table.len() {
        let display = other.display(sym).to_string();
        let sort = weighted_pick(&other.sorts[sym])
            .cloned()
            .unwrap_or_default();
        let key: Box<str> = if fold {
            display.to_lowercase().into()
        } else {
            display.as_str().into()
        };
        let target = match map.get(&key) {
            Some(&known) => {
                if table.adopt_sort(known as usize, &sort) {
                    absorbed.moved = true;

                    absorbed.reordered = true;
                }
                known
            }
            None => {
                let fresh = table.push_symbol(&display, &sort);
                map.insert(key, fresh);
                absorbed.moved = true;
                fresh
            }
        };
        absorbed.map.push(target);
    }
    absorbed
}

struct Absorbed {
    map: Vec<u32>,
    moved: bool,
    reordered: bool,
}

pub fn shard_for_ids(
    conn: &rusqlite::Connection,
    ids: &[i64],
    fold: bool,
) -> rusqlite::Result<Builder> {
    let mut ids: Vec<i64> = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let mut shard = Builder::new(fold);
    store::rows_for_ids(conn, &ids, |row| {
        shard.push(row);
    })?;
    shard.lay_meta_sorts(conn)?;
    Ok(shard)
}

fn source_browsable(source: &str) -> bool {
    !matches!(
        crate::cue::Origin::of(source),
        crate::cue::Origin::Radio | crate::cue::Origin::Unknown
    )
}

pub struct Projection {
    pub fold: bool,
    pub db_id: Vec<i64>,
    pub title: Arena,
    pub title_lower: Arena,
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
    pub rating: Vec<AtomicU8>,
    pub plays: Vec<AtomicU32>,
    pub track_gain: Vec<i16>,
    pub album_gain: Vec<i16>,
    pub bpm: Vec<u16>,
    pub bpm_source: Vec<crate::tempo::Source>,
    pub sub: Vec<u16>,
    pub spans: HashMap<u32, crate::cue::Span>,
    pub folder: Vec<u32>,
    pub source: Vec<u32>,
    comment: Option<Vec<u32>>,
    pub artists: SymTable,
    pub album_artists: SymTable,
    pub albums: SymTable,
    pub genres: SymTable,
    pub codecs: SymTable,
    pub folders: SymTable,
    pub sources: SymTable,
    pub comments: SymTable,
    artist_ranks: OnceLock<Vec<u32>>,
    album_artist_ranks: OnceLock<Vec<u32>>,
    album_ranks: OnceLock<Vec<u32>>,
    genre_ranks: OnceLock<Vec<u32>>,
    codec_ranks: OnceLock<Vec<u32>>,
    comment_ranks: OnceLock<Vec<u32>>,
    sort_ranks: OnceLock<Box<SortRanks>>,
    distinct_artists: OnceLock<Vec<ArtistHit>>,
    distinct_albums: OnceLock<Vec<AlbumHit>>,
    genre_terms: OnceLock<Box<SymTable>>,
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
        ]
        .into_iter()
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
    pub track_gain_db: Option<f32>,
    pub album_gain_db: Option<f32>,
    pub bpm: Option<f32>,
    pub bpm_source: crate::tempo::Source,
    pub folder: &'a str,
    pub source: &'a str,
    pub sub: u16,
    pub comment: &'a str,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchScope {
    Browse,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryField {
    Title,
    Artist,
    AlbumArtist,
    Album,
    Genre,
    Year,
    Folder,
    Codec,
    Source,
    Comment,
    Rating,
    Plays,
    Added,
}

impl QueryField {
    pub fn numeric(self) -> bool {
        matches!(
            self,
            QueryField::Rating | QueryField::Plays | QueryField::Added
        )
    }

    pub fn absence(self) -> bool {
        !matches!(
            self,
            QueryField::Folder | QueryField::Codec | QueryField::Source | QueryField::Added
        )
    }
}

pub const QUERY_FIELDS: &[(&str, QueryField)] = &[
    ("title", QueryField::Title),
    ("artist", QueryField::Artist),
    ("albumartist", QueryField::AlbumArtist),
    ("album", QueryField::Album),
    ("genre", QueryField::Genre),
    ("year", QueryField::Year),
    ("folder", QueryField::Folder),
    ("codec", QueryField::Codec),
    ("source", QueryField::Source),
    ("comment", QueryField::Comment),
    ("rating", QueryField::Rating),
    ("plays", QueryField::Plays),
    ("added", QueryField::Added),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumOp {
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumTerm {
    pub op: NumOp,
    pub value: i64,
}

const NUM_NEVER: NumTerm = NumTerm {
    op: NumOp::Lt,
    value: i64::MIN,
};

impl NumTerm {
    pub fn holds(&self, n: i64) -> bool {
        match self.op {
            NumOp::Eq => n == self.value,
            NumOp::Lt => n < self.value,
            NumOp::Le => n <= self.value,
            NumOp::Gt => n > self.value,
            NumOp::Ge => n >= self.value,
        }
    }
}

fn parse_num(value: &str) -> Option<NumTerm> {
    let value = value.trim();
    let (op, rest) = if let Some(rest) = value.strip_prefix(">=") {
        (NumOp::Ge, rest)
    } else if let Some(rest) = value.strip_prefix("<=") {
        (NumOp::Le, rest)
    } else if let Some(rest) = value.strip_prefix('>') {
        (NumOp::Gt, rest)
    } else if let Some(rest) = value.strip_prefix('<') {
        (NumOp::Lt, rest)
    } else if let Some(rest) = value.strip_prefix('=') {
        (NumOp::Eq, rest)
    } else {
        (NumOp::Eq, value)
    };
    let rest = rest.trim();
    let digits = rest.strip_suffix('d').unwrap_or(rest);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().map(|value| NumTerm { op, value })
}

fn rating_stars(value: u8) -> i64 {
    if value == 0 {
        0
    } else {
        crate::rating::stars(value) as i64
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TermMode {
    Match,
    Exclude,
    Absent,
}

pub struct Term {
    pub field: Option<QueryField>,
    pub needle: String,
    pub num: Option<NumTerm>,
    pub mode: TermMode,
}

impl Term {
    fn negated(&self) -> bool {
        self.mode == TermMode::Exclude
    }
}

pub fn parse_query(query: &str) -> Vec<Term> {
    let mut tokens: Vec<String> = Vec::new();
    let mut token = String::new();
    let mut in_quotes = false;
    for c in query.chars() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                token.push(c);
            }
            c if c.is_whitespace() && !in_quotes => {
                if !token.is_empty() {
                    tokens.push(std::mem::take(&mut token));
                }
            }
            c => token.push(c),
        }
    }
    if !token.is_empty() {
        tokens.push(token);
    }

    let strip = |s: &str| -> String { s.chars().filter(|&c| c != '"').collect() };
    let pin = |body: &str, mode: TermMode| -> Option<Term> {
        let i = body.find(':')?;
        let name = &body[..i];
        if name.contains('"') {
            return None;
        }
        let name = name.to_lowercase();
        let &(_, field) = QUERY_FIELDS.iter().find(|(n, _)| *n == name)?;
        let needle = crate::fold::fold(&strip(&body[i + 1..]));
        let num = field.numeric().then(|| parse_num(&needle));
        if matches!(num, Some(None)) {
            return None;
        }
        Some(Term {
            field: Some(field),
            needle,
            num: num.flatten(),
            mode,
        })
    };
    tokens
        .iter()
        .map(|raw| {
            match raw.strip_prefix('-') {
                Some(body) => {
                    if let Some(term) = pin(body, TermMode::Exclude) {
                        return term;
                    }
                    let name = body.to_lowercase();
                    if let Some(&(_, field)) = QUERY_FIELDS.iter().find(|(n, _)| *n == name)
                        && field.absence()
                    {
                        return Term {
                            field: Some(field),
                            needle: String::new(),
                            num: None,
                            mode: TermMode::Absent,
                        };
                    }
                }
                None => {
                    if let Some(term) = pin(raw, TermMode::Match) {
                        return term;
                    }
                }
            }
            Term {
                field: None,
                needle: crate::fold::fold(&strip(raw)),
                num: None,
                mode: TermMode::Match,
            }
        })
        .filter(|t| t.mode == TermMode::Absent || !t.needle.is_empty())
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterField {
    Artist,
    AlbumArtist,
    Album,
    Genre,
    Year,
    Folder,
    Source,
    Comment,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilterSet {
    pub fields: Vec<(FilterField, Vec<String>)>,
    pub ids: Option<std::collections::HashSet<i64>>,
}

impl FilterSet {
    pub fn is_empty(&self) -> bool {
        self.ids.is_none() && self.fields.iter().all(|(_, values)| values.is_empty())
    }

    pub fn fields_empty(&self) -> bool {
        self.fields.iter().all(|(_, values)| values.is_empty())
    }

    pub fn with_ids(ids: Vec<i64>) -> Self {
        FilterSet {
            fields: Vec::new(),
            ids: Some(ids.into_iter().collect()),
        }
    }

    fn id_ok(&self, db_id: Option<i64>) -> bool {
        match (&self.ids, db_id) {
            (Some(ids), Some(db_id)) => ids.contains(&db_id),
            (Some(_), None) => false,
            (None, _) => true,
        }
    }

    pub fn values(&self, field: FilterField) -> &[String] {
        self.fields
            .iter()
            .find(|(f, _)| *f == field)
            .map(|(_, values)| values.as_slice())
            .unwrap_or(&[])
    }

    pub fn toggle(&mut self, field: FilterField, value: &str) {
        match self.fields.iter_mut().find(|(f, _)| *f == field) {
            Some((_, values)) => match values.iter().position(|v| v == value) {
                Some(i) => {
                    values.remove(i);
                }
                None => values.push(value.to_string()),
            },
            None => self.fields.push((field, vec![value.to_string()])),
        }
        self.fields.retain(|(_, values)| !values.is_empty());
    }

    pub fn clear(&mut self, field: FilterField) {
        self.fields.retain(|(f, _)| *f != field);
    }

    pub fn matches(&self, fields: &TrackFields, fold: bool) -> bool {
        if !self.id_ok(fields.db_id) {
            return false;
        }
        self.fields.iter().all(|(field, values)| {
            if values.is_empty() {
                return true;
            }
            match field {
                FilterField::Artist => values
                    .iter()
                    .any(|v| crate::value_eq(v, fields.artist, fold)),
                FilterField::AlbumArtist => values
                    .iter()
                    .any(|v| crate::value_eq(v, fields.album_artist, fold)),
                FilterField::Album => values
                    .iter()
                    .any(|v| crate::value_eq(v, fields.album, fold)),
                FilterField::Genre => values
                    .iter()
                    .any(|v| crate::genre::has(fields.genre, v, fold)),
                FilterField::Folder => {
                    let folder = fields.folder();
                    values.iter().any(|v| folder_in_subtree(&folder, v))
                }
                FilterField::Year => values.contains(&fields.year.to_string()),
                FilterField::Source => values.iter().any(|v| v == fields.source),
                FilterField::Comment => false,
            }
        })
    }
}

pub struct TrackFields<'a> {
    pub db_id: Option<i64>,
    pub title: &'a str,
    pub artist: &'a str,
    pub album_artist: &'a str,
    pub album: &'a str,
    pub genre: &'a str,
    pub year: u16,
    pub codec: &'a str,
    pub path: &'a str,
    pub source: &'a str,
}

pub fn comment_items(s: &str) -> impl Iterator<Item = &str> {
    s.split([',', ';'])
        .map(str::trim)
        .filter(|item| !item.is_empty())
}

pub fn comment_has(s: &str, pick: &str, fold: bool) -> bool {
    if pick.is_empty() {
        return comment_items(s).next().is_none();
    }

    comment_items(s).any(|item| crate::value_eq(item, pick, fold))
}

fn blank_comments() -> SymTable {
    SymTable {
        strings: vec![String::new()],
        lower: vec![String::new()],
        sort: Vec::new(),
        sort_lower: Vec::new(),
    }
}

fn folder_in_subtree(folder: &str, pick: &str) -> bool {
    folder
        .strip_prefix(pick)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(std::path::MAIN_SEPARATOR))
}

impl TrackFields<'_> {
    fn folder(&self) -> String {
        Path::new(self.path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

fn year_strings() -> &'static Arena {
    static YEARS: OnceLock<Arena> = OnceLock::new();
    YEARS.get_or_init(|| {
        let mut arena = Arena::default();
        let mut buf = [0u8; 5];
        for y in 0..=u16::MAX {
            let mut n = y;
            let mut i = buf.len();
            loop {
                i -= 1;
                buf[i] = b'0' + (n % 10) as u8;
                n /= 10;
                if n == 0 {
                    break;
                }
            }
            arena.push(std::str::from_utf8(&buf[i..]).unwrap());
        }
        arena
    })
}

fn contains_fold(haystack: &str, needle_folded: &str) -> bool {
    needle_folded.is_empty() || crate::fold::fold(haystack).contains(needle_folded)
}

fn source_hit(source: &str, needle_folded: &str) -> bool {
    contains_fold(source, needle_folded)
        || contains_fold(&crate::cue::source_label(source), needle_folded)
}

pub trait Filterable {
    fn fields(&self) -> TrackFields<'_>;

    fn passes(&self, terms: &[Term], filter: &FilterSet, fold: bool) -> bool {
        let fields = self.fields();
        track_matches(terms, &fields) && filter.matches(&fields, fold)
    }
}

pub fn track_matches(terms: &[Term], fields: &TrackFields) -> bool {
    terms.iter().all(|t| {
        if t.field
            .is_some_and(|f| f.numeric() || f == QueryField::Comment)
        {
            return false;
        }
        if t.mode == TermMode::Absent {
            return match t.field {
                Some(QueryField::Title) => fields.title.is_empty(),
                Some(QueryField::Artist) => fields.artist.is_empty(),
                Some(QueryField::AlbumArtist) => fields.album_artist.is_empty(),
                Some(QueryField::Album) => fields.album.is_empty(),
                Some(QueryField::Genre) => fields.genre.is_empty(),
                Some(QueryField::Year) => fields.year == 0,
                _ => false,
            };
        }
        let hit = match t.field {
            None => {
                contains_fold(fields.title, &t.needle)
                    || contains_fold(fields.artist, &t.needle)
                    || contains_fold(fields.album_artist, &t.needle)
                    || contains_fold(fields.album, &t.needle)
                    || contains_fold(fields.genre, &t.needle)
            }
            Some(QueryField::Title) => contains_fold(fields.title, &t.needle),
            Some(QueryField::Artist) => contains_fold(fields.artist, &t.needle),
            Some(QueryField::AlbumArtist) => contains_fold(fields.album_artist, &t.needle),
            Some(QueryField::Album) => contains_fold(fields.album, &t.needle),
            Some(QueryField::Genre) => contains_fold(fields.genre, &t.needle),
            Some(QueryField::Folder) => contains_fold(&fields.folder(), &t.needle),
            Some(QueryField::Codec) => contains_fold(fields.codec, &t.needle),
            Some(QueryField::Source) => source_hit(fields.source, &t.needle),
            Some(QueryField::Year) => fields.year.to_string().contains(t.needle.as_str()),
            Some(
                QueryField::Rating | QueryField::Plays | QueryField::Added | QueryField::Comment,
            ) => false,
        };
        hit != t.negated()
    })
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
}

fn valued_group(descending: bool) -> u8 {
    u8::from(descending)
}

fn empty_group(descending: bool) -> u8 {
    u8::from(!descending)
}

fn sort_only_key(table: &SymTable, rank: &[u32], sym: usize, descending: bool) -> (u8, u32) {
    if table.sort_lowered(sym).is_empty() {
        (empty_group(descending), 0)
    } else {
        (valued_group(descending), rank[sym])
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

    /// Run on a fresh load before the canonical order is taken: that order is built off the mask.
    pub fn hide_sources(&mut self, hide: impl Fn(&str) -> bool) {
        let hidden: Vec<bool> = self.sources.strings.iter().map(|s| hide(s)).collect();
        self.hidden = if hidden.contains(&true) {
            hidden
        } else {
            Vec::new()
        };

        for (row, &sym) in self.source.iter().enumerate() {
            let source = &self.sources.strings[sym as usize];
            self.browsable[row] = source_browsable(source) && !self.source_hidden(sym);
        }
    }

    /// Run after hide_sources, which rebuilds the browse mask, and before the canonical order.
    pub fn hide_rows(&mut self, rows: impl IntoIterator<Item = u32>) {
        self.held_out = Vec::new();
        for row in rows {
            let i = row as usize;
            if i >= self.browsable.len() {
                continue;
            }

            if self.held_out.is_empty() {
                self.held_out = vec![false; self.browsable.len()];
            }
            self.held_out[i] = true;
            self.browsable[i] = false;
        }
    }

    pub fn mark_saved(&mut self, rows: impl IntoIterator<Item = u32>) {
        self.saved = rows.into_iter().collect();
    }

    pub fn is_saved(&self, row: u32) -> bool {
        self.saved.contains(&row)
    }

    pub fn browse_sources(&self) -> impl Iterator<Item = &str> {
        self.sources
            .strings
            .iter()
            .enumerate()
            .filter(|(sym, s)| source_browsable(s) && !self.source_hidden(*sym as u32))
            .map(|(_, s)| s.as_str())
    }

    fn source_hidden(&self, sym: u32) -> bool {
        self.hidden.get(sym as usize).copied().unwrap_or(false)
    }

    fn is_listed(&self, row: u32) -> bool {
        if self.is_dead(row) || self.held_out.get(row as usize).copied().unwrap_or(false) {
            return false;
        }

        self.hidden.is_empty() || !self.source_hidden(self.source[row as usize])
    }

    pub fn dead_rows(&self) -> usize {
        self.dead_rows
    }

    pub fn dead_fraction(&self) -> f64 {
        if self.db_id.is_empty() {
            return 0.;
        }
        self.dead_rows as f64 / self.db_id.len() as f64
    }

    fn browse_rows(&self) -> Vec<u32> {
        (0..self.len() as u32)
            .filter(|&row| self.is_browsable(row))
            .collect()
    }

    fn live_rows(&self) -> Vec<u32> {
        (0..self.len() as u32)
            .filter(|&row| self.is_listed(row))
            .collect()
    }

    pub fn load_serial(conn: &rusqlite::Connection, fold: bool) -> rusqlite::Result<Self> {
        let max = store::max_rowid(conn)?;
        let mut b = Builder::new(fold);
        store::scan_range(conn, 0, max, |row| {
            b.push(row);
        })?;
        let mut projection = Self::merge(vec![b], fold);
        projection.fill_artist_sorts(conn)?;
        projection.fill_album_sorts(conn)?;
        projection.fill_track_sorts(conn)?;
        projection.fill_plays(conn)?;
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
        projection.fill_spans(&conn)?;
        Ok(projection)
    }

    fn fill_artist_sorts(&mut self, conn: &rusqlite::Connection) -> rusqlite::Result<()> {
        let meta = crate::artist_meta::load_all(conn)?;

        if meta.is_empty() {
            return Ok(());
        }
        self.artists.fill_from_meta(&meta);
        self.album_artists.fill_from_meta(&meta);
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
        if counts.is_empty() {
            return Ok(());
        }
        crate::links::fold_counts(conn, &mut counts)?;
        for (i, id) in self.db_id.iter().enumerate() {
            if let Some(&n) = counts.get(id) {
                self.plays[i].store(n, Ordering::Relaxed);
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
        let mut artists = Interner::folded(fold);
        let mut album_artists = Interner::folded(fold);
        let mut albums = Interner::folded(fold);
        let mut genres = Interner::folded(fold);
        let mut codecs = Interner::default();
        let mut folders = Interner::default();
        let mut sources = Interner::default();
        let mut comments = Interner::folded(fold);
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
        out.track_gain.reserve(total);
        out.album_gain.reserve(total);
        out.bpm.reserve(total);
        out.bpm_source.reserve(total);
        out.sub.reserve(total);
        out.folder.reserve(total);
        out.source.reserve(total);
        out.comment.reserve(total);

        for shard in shards {
            if !out.title.fits(shard.title.bytes_len())
                || !out.title_lower.fits(shard.title_lower.bytes_len())
                || !out.title_sort.fits(shard.title_sort.bytes_len())
                || !out
                    .title_sort_lower
                    .fits(shard.title_sort_lower.bytes_len())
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
            out.db_id.extend_from_slice(&shard.db_id);
            out.title.append(&shard.title);
            out.title_lower.append(&shard.title_lower);
            out.title_sort.append(&shard.title_sort);
            out.title_sort_lower.append(&shard.title_sort_lower);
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
        }

        let rows = out.db_id.len();
        let plays = (0..rows).map(|_| AtomicU32::new(0)).collect();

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
            db_id: out.db_id,
            title: out.title,
            title_lower: out.title_lower,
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
            track_gain: out.track_gain,
            album_gain: out.album_gain,
            bpm: out.bpm,
            bpm_source: out.bpm_source,
            sub: out.sub,
            spans: HashMap::new(),
            rating: out.rating.into_iter().map(AtomicU8::new).collect(),
            plays,
            folder: out.folder,
            source: out.source,
            comment,
            artists: SymTable::from(artists),
            album_artists: SymTable::from(album_artists),
            albums: SymTable::from(albums),
            genres: SymTable::from(genres),
            codecs: SymTable::from(codecs),
            folders: SymTable::from(folders),
            sources,
            comments,
            artist_ranks: OnceLock::new(),
            album_artist_ranks: OnceLock::new(),
            album_ranks: OnceLock::new(),
            genre_ranks: OnceLock::new(),
            codec_ranks: OnceLock::new(),
            comment_ranks: OnceLock::new(),
            sort_ranks: OnceLock::new(),
            distinct_artists: OnceLock::new(),
            distinct_albums: OnceLock::new(),
            genre_terms: OnceLock::new(),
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
            track_gain_db: unpack_gain(self.track_gain[i]),
            album_gain_db: unpack_gain(self.album_gain[i]),
            bpm: unpack_bpm(self.bpm[i]),
            bpm_source: self.bpm_source[i],
            folder: &self.folders.strings[self.folder[i] as usize],
            source: &self.sources.strings[self.source[i] as usize],
            sub: self.sub[i],
            comment: self.comment(i),
        }
    }

    pub fn comment_sym(&self, row: usize) -> u32 {
        self.comment.as_ref().map_or(0, |column| column[row])
    }

    pub fn comment(&self, row: usize) -> &str {
        &self.comments.strings[self.comment_sym(row) as usize]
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

    pub fn search(&self, query: &str) -> Vec<u32> {
        self.search_at(query, now_secs())
    }

    pub fn search_all(&self, query: &str) -> Vec<u32> {
        self.search_all_at(query, now_secs())
    }

    pub fn search_all_at(&self, query: &str, now: i64) -> Vec<u32> {
        let rows = self.search_scoped_at(query, now, SearchScope::All);
        let (mut tracks, stations): (Vec<u32>, Vec<u32>) =
            rows.into_iter().partition(|&row| self.is_browsable(row));
        tracks.extend(stations);
        tracks
    }

    pub fn find_locals(&self, names: &[(&str, &str)]) -> Vec<Option<u32>> {
        let folded: Vec<Option<(String, String)>> = names
            .iter()
            .map(|(artist, title)| {
                let artist = crate::fold::fold(artist.trim());
                let title = crate::fold::fold(title.trim());
                (!artist.is_empty() && !title.is_empty()).then_some((artist, title))
            })
            .collect();

        let mut wanted: HashMap<(&str, &str), Option<u32>> = folded
            .iter()
            .flatten()
            .map(|(artist, title)| ((artist.as_str(), title.as_str()), None))
            .collect();
        let Some(local) = self
            .sources
            .strings
            .iter()
            .position(|source| source == crate::cue::LOCAL)
        else {
            return vec![None; names.len()];
        };
        if wanted.is_empty() {
            return vec![None; names.len()];
        }

        let asked: HashSet<&str> = wanted.keys().map(|(artist, _)| *artist).collect();
        let by_artist: Vec<bool> = self
            .artists
            .lower
            .iter()
            .map(|lower| asked.contains(lower.as_str()))
            .collect();

        let local = local as u32;
        for row in 0..self.len() as u32 {
            let i = row as usize;
            if self.source[i] != local || !by_artist[self.artist[i] as usize] || self.is_dead(row) {
                continue;
            }
            let key = (
                self.artists.lower[self.artist[i] as usize].as_str(),
                self.title_lower.get(i),
            );
            if let Some(slot @ None) = wanted.get_mut(&key) {
                *slot = Some(row);
            }
        }

        folded
            .iter()
            .map(|pair| {
                let (artist, title) = pair.as_ref()?;
                wanted.get(&(artist.as_str(), title.as_str())).copied()?
            })
            .collect()
    }

    pub fn search_at(&self, query: &str, now: i64) -> Vec<u32> {
        self.search_scoped_at(query, now, SearchScope::Browse)
    }

    fn search_scoped_at(&self, query: &str, now: i64, scope: SearchScope) -> Vec<u32> {
        let terms = parse_query(query);
        if terms.is_empty() {
            return match scope {
                SearchScope::Browse => self.browse_rows(),
                SearchScope::All => self.live_rows(),
            };
        }

        enum Hits<'a> {
            Any {
                a: Vec<bool>,
                aa: Vec<bool>,
                b: Vec<bool>,
                g: Vec<bool>,
                finder: memmem::Finder<'a>,
            },
            Sym {
                column: &'a [u32],
                mask: Vec<bool>,
            },
            Title(memmem::Finder<'a>),
            TitleEmpty,
            Comment(Vec<bool>),
            Year(Vec<bool>),
            Num(QueryField, NumTerm),
        }

        let hit = |table: &SymTable, q: &str| -> Vec<bool> {
            if table.sort_lower.is_empty() {
                return table.lower.par_iter().map(|s| s.contains(q)).collect();
            }
            table
                .lower
                .par_iter()
                .zip(table.sort_lower.par_iter())
                .map(|(s, sort)| s.contains(q) || sort.contains(q))
                .collect()
        };

        let empty_syms = |table: &SymTable| -> Vec<bool> {
            table.strings.iter().map(|s| s.is_empty()).collect()
        };
        let absent = |field: QueryField| -> Hits {
            match field {
                QueryField::Title => Hits::TitleEmpty,
                QueryField::Artist => Hits::Sym {
                    column: &self.artist,
                    mask: empty_syms(&self.artists),
                },
                QueryField::AlbumArtist => Hits::Sym {
                    column: &self.album_artist,
                    mask: empty_syms(&self.album_artists),
                },
                QueryField::Album => Hits::Sym {
                    column: &self.album,
                    mask: empty_syms(&self.albums),
                },
                QueryField::Genre => Hits::Sym {
                    column: &self.genre,
                    mask: empty_syms(&self.genres),
                },
                QueryField::Comment => Hits::Comment(empty_syms(&self.comments)),
                QueryField::Year => {
                    let mut mask = vec![false; u16::MAX as usize + 1];
                    mask[0] = true;
                    Hits::Year(mask)
                }

                field => Hits::Num(
                    field,
                    NumTerm {
                        op: NumOp::Eq,
                        value: 0,
                    },
                ),
            }
        };
        let hits: Vec<(bool, Hits)> = terms
            .iter()
            .map(|t| {
                let hit = match (t.mode, t.field) {
                    (TermMode::Absent, Some(field)) => absent(field),

                    _ => match t.field {
                        None => Hits::Any {
                            a: hit(&self.artists, &t.needle),
                            aa: hit(&self.album_artists, &t.needle),
                            b: hit(&self.albums, &t.needle),
                            g: hit(&self.genres, &t.needle),
                            finder: memmem::Finder::new(t.needle.as_bytes()),
                        },
                        Some(QueryField::Artist) => Hits::Sym {
                            column: &self.artist,
                            mask: hit(&self.artists, &t.needle),
                        },
                        Some(QueryField::AlbumArtist) => Hits::Sym {
                            column: &self.album_artist,
                            mask: hit(&self.album_artists, &t.needle),
                        },
                        Some(QueryField::Album) => Hits::Sym {
                            column: &self.album,
                            mask: hit(&self.albums, &t.needle),
                        },
                        Some(QueryField::Genre) => Hits::Sym {
                            column: &self.genre,
                            mask: hit(&self.genres, &t.needle),
                        },
                        Some(QueryField::Folder) => Hits::Sym {
                            column: &self.folder,
                            mask: hit(&self.folders, &t.needle),
                        },
                        Some(QueryField::Codec) => Hits::Sym {
                            column: &self.codec,
                            mask: hit(&self.codecs, &t.needle),
                        },
                        Some(QueryField::Source) => Hits::Sym {
                            column: &self.source,
                            mask: self
                                .sources
                                .strings
                                .iter()
                                .map(|s| source_hit(s, &t.needle))
                                .collect(),
                        },
                        Some(QueryField::Comment) => Hits::Comment(hit(&self.comments, &t.needle)),
                        Some(QueryField::Title) => {
                            Hits::Title(memmem::Finder::new(t.needle.as_bytes()))
                        }

                        Some(QueryField::Year) => {
                            let years = year_strings();
                            Hits::Year(
                                (0..=u16::MAX as usize)
                                    .map(|y| years.get(y).contains(&t.needle))
                                    .collect(),
                            )
                        }
                        Some(
                            field @ (QueryField::Rating | QueryField::Plays | QueryField::Added),
                        ) => Hits::Num(field, t.num.unwrap_or(NUM_NEVER)),
                    },
                };
                (t.negated(), hit)
            })
            .collect();

        self.scan_rows_in(scope, |i| {
            hits.iter().all(|(negated, h)| {
                let hit = match h {
                    Hits::Any {
                        a,
                        aa,
                        b,
                        g,
                        finder,
                    } => {
                        a[self.artist[i] as usize]
                            || aa[self.album_artist[i] as usize]
                            || b[self.album[i] as usize]
                            || g[self.genre[i] as usize]
                            || self.title_hit(finder, i)
                    }
                    Hits::Sym { column, mask } => mask[column[i] as usize],
                    Hits::Title(finder) => self.title_hit(finder, i),
                    Hits::TitleEmpty => self.title_lower.get(i).is_empty(),
                    Hits::Comment(mask) => mask[self.comment_sym(i) as usize],
                    Hits::Year(mask) => mask[self.year[i] as usize],
                    Hits::Num(field, num) => num.holds(match field {
                        QueryField::Rating => rating_stars(self.rating[i].load(Ordering::Relaxed)),
                        QueryField::Plays => self.plays[i].load(Ordering::Relaxed) as i64,
                        _ => (now - self.added[i]) / 86_400,
                    }),
                };
                hit != *negated
            })
        })
    }

    fn title_hit(&self, finder: &memmem::Finder<'_>, i: usize) -> bool {
        if finder.find(self.title_lower.get(i).as_bytes()).is_some() {
            return true;
        }
        match &self.title_sort {
            Some((_, lower)) => finder.find(lower.get(i).as_bytes()).is_some(),
            None => false,
        }
    }

    pub fn search_artists(&self, query: &str) -> Vec<ArtistHit> {
        let terms = parse_query(query);
        if terms.is_empty() {
            return Vec::new();
        }

        let matches = |name_lower: &str, sort_lower: &str| {
            terms.iter().all(|t| {
                if t.mode == TermMode::Absent {
                    return false;
                }
                let hit = match t.field {
                    None | Some(QueryField::Artist) | Some(QueryField::AlbumArtist) => {
                        name_lower.contains(&t.needle) || sort_lower.contains(&t.needle)
                    }
                    _ => return false,
                };
                hit != t.negated()
            })
        };
        let mut hits: Vec<ArtistHit> = self
            .distinct_artists()
            .iter()
            .filter(|h| {
                let sym = h.album_artist as usize;
                !self.album_artists.strings[sym].is_empty()
                    && matches(
                        &self.album_artists.lower[sym],
                        self.album_artists.sort_lowered(sym),
                    )
            })
            .copied()
            .collect();
        hits.sort_by(|a, b| {
            self.album_artists.strings[a.album_artist as usize]
                .cmp(&self.album_artists.strings[b.album_artist as usize])
        });
        hits
    }

    pub fn search_albums(&self, query: &str) -> Vec<AlbumHit> {
        let terms = parse_query(query);
        if terms.is_empty() {
            return Vec::new();
        }
        let matches = |artist_lower: &str,
                       artist_sort: &str,
                       album_lower: &str,
                       album_sort: &str| {
            let artist = |n: &str| artist_lower.contains(n) || artist_sort.contains(n);
            let album = |n: &str| album_lower.contains(n) || album_sort.contains(n);
            terms.iter().all(|t| {
                if t.mode == TermMode::Absent {
                    return false;
                }
                let hit = match t.field {
                    None => artist(&t.needle) || album(&t.needle),
                    Some(QueryField::Album) => album(&t.needle),
                    Some(QueryField::Artist) | Some(QueryField::AlbumArtist) => artist(&t.needle),
                    _ => return false,
                };
                hit != t.negated()
            })
        };
        let mut hits: Vec<AlbumHit> = self
            .distinct_albums()
            .iter()
            .filter(|h| {
                let album = h.album as usize;
                !self.albums.strings[album].is_empty()
                    && matches(
                        &self.album_artists.lower[h.album_artist as usize],
                        self.album_artists.sort_lowered(h.album_artist as usize),
                        &self.albums.lower[album],
                        self.albums.sort_lowered(album),
                    )
            })
            .copied()
            .collect();
        hits.sort_by(|a, b| {
            let artist = self.album_artists.strings[a.album_artist as usize]
                .cmp(&self.album_artists.strings[b.album_artist as usize]);
            artist.then_with(|| {
                self.albums.strings[a.album as usize].cmp(&self.albums.strings[b.album as usize])
            })
        });
        hits
    }

    pub fn distinct_years(&self) -> Vec<u16> {
        let mut years: Vec<u16> = self
            .year
            .iter()
            .enumerate()
            .filter(|&(row, &y)| y != 0 && self.is_browsable(row as u32))
            .map(|(_, &y)| y)
            .collect();
        years.sort_unstable_by(|a, b| b.cmp(a));
        years.dedup();
        years
    }

    pub fn filter_mask(&self, filter: &FilterSet) -> Option<Vec<bool>> {
        if filter.is_empty() {
            return None;
        }

        enum Check<'a> {
            Sym { column: &'a [u32], ok: Vec<bool> },
            Comment(Vec<bool>),
            Year(Vec<bool>),
        }

        let fold = self.fold;
        let sym_ok = |table: &SymTable, values: &[String]| -> Vec<bool> {
            table
                .strings
                .iter()
                .map(|s| values.iter().any(|v| crate::value_eq(v, s, fold)))
                .collect()
        };
        let checks: Vec<Check> = filter
            .fields
            .iter()
            .filter(|(_, values)| !values.is_empty())
            .map(|(field, values)| match field {
                FilterField::Artist => Check::Sym {
                    column: &self.artist,
                    ok: sym_ok(&self.artists, values),
                },
                FilterField::AlbumArtist => Check::Sym {
                    column: &self.album_artist,
                    ok: sym_ok(&self.album_artists, values),
                },
                FilterField::Album => Check::Sym {
                    column: &self.album,
                    ok: sym_ok(&self.albums, values),
                },
                FilterField::Genre => Check::Sym {
                    column: &self.genre,
                    ok: self
                        .genres
                        .strings
                        .iter()
                        .map(|s| values.iter().any(|v| crate::genre::has(s, v, fold)))
                        .collect(),
                },
                FilterField::Folder => Check::Sym {
                    column: &self.folder,
                    ok: self
                        .folders
                        .strings
                        .iter()
                        .map(|s| values.iter().any(|v| folder_in_subtree(s, v)))
                        .collect(),
                },
                FilterField::Source => Check::Sym {
                    column: &self.source,
                    ok: self
                        .sources
                        .strings
                        .iter()
                        .map(|s| values.iter().any(|v| v == s))
                        .collect(),
                },
                FilterField::Comment => Check::Comment(
                    self.comments
                        .strings
                        .iter()
                        .map(|s| values.iter().any(|v| comment_has(s, v, fold)))
                        .collect(),
                ),
                FilterField::Year => {
                    let mut ok = vec![false; usize::from(u16::MAX) + 1];
                    for v in values {
                        if let Ok(y) = v.parse::<u16>() {
                            ok[y as usize] = true;
                        }
                    }
                    Check::Year(ok)
                }
            })
            .collect();

        let pinned = filter.ids.as_ref();

        Some(
            (0..self.len())
                .into_par_iter()
                .map(|i| {
                    if !self.is_browsable(i as u32) {
                        return false;
                    }
                    if let Some(pinned) = pinned
                        && !pinned.contains(&self.db_id[i])
                    {
                        return false;
                    }
                    checks.iter().all(|c| match c {
                        Check::Sym { column, ok } => ok[column[i] as usize],
                        Check::Comment(ok) => ok[self.comment_sym(i) as usize],
                        Check::Year(ok) => ok[self.year[i] as usize],
                    })
                })
                .collect(),
        )
    }

    pub fn filter_genre(&self, genre: &str) -> Vec<u32> {
        let ok: Vec<bool> = self
            .genres
            .strings
            .iter()
            .map(|s| crate::genre::has(s, genre, self.fold))
            .collect();
        if !ok.contains(&true) {
            return Vec::new();
        }
        self.scan_rows(|i| ok[self.genre[i] as usize])
    }

    pub fn filter_year(&self, lo: u16, hi: u16) -> Vec<u32> {
        self.scan_rows(|i| (lo..=hi).contains(&self.year[i]))
    }

    fn scan_rows(&self, pred: impl Fn(usize) -> bool + Sync) -> Vec<u32> {
        self.scan_rows_in(SearchScope::Browse, pred)
    }

    fn scan_rows_in(&self, scope: SearchScope, pred: impl Fn(usize) -> bool + Sync) -> Vec<u32> {
        let n = self.len();
        let live = |i: usize| match scope {
            SearchScope::Browse => self.is_browsable(i as u32),
            SearchScope::All => self.is_listed(i as u32),
        };
        let chunks = n.div_ceil(CHUNK);
        let per: Vec<Vec<u32>> = (0..chunks)
            .into_par_iter()
            .map(|c| {
                let start = c * CHUNK;
                let end = (start + CHUNK).min(n);
                let mut out = Vec::new();
                for i in start..end {
                    if live(i) && pred(i) {
                        out.push(i as u32);
                    }
                }
                out
            })
            .collect();
        let mut flat = Vec::with_capacity(per.iter().map(Vec::len).sum());
        for v in per {
            flat.extend_from_slice(&v);
        }
        flat
    }

    fn ranks(table: &SymTable) -> Vec<u32> {
        let mut order: Vec<u32> = (0..table.strings.len() as u32).collect();
        order.par_sort_unstable_by(|&a, &b| {
            table.sort_key(a as usize).cmp(table.sort_key(b as usize))
        });
        let mut rank = vec![0u32; order.len()];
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
            table
                .sort_lowered(a as usize)
                .cmp(table.sort_lowered(b as usize))
                .then(a.cmp(&b))
        });
        let mut rank = vec![0u32; table.strings.len()];
        for (pos, &sym) in order.iter().enumerate() {
            rank[sym as usize] = pos as u32;
        }
        rank
    }

    fn album_artist_ranks(&self) -> &[u32] {
        self.album_artist_ranks
            .get_or_init(|| Self::ranks(&self.album_artists))
    }
    fn album_ranks(&self) -> &[u32] {
        self.album_ranks.get_or_init(|| Self::ranks(&self.albums))
    }
    fn artist_ranks(&self) -> &[u32] {
        self.artist_ranks.get_or_init(|| Self::ranks(&self.artists))
    }
    fn genre_ranks(&self) -> &[u32] {
        self.genre_ranks.get_or_init(|| Self::ranks(&self.genres))
    }
    fn codec_ranks(&self) -> &[u32] {
        self.codec_ranks.get_or_init(|| Self::ranks(&self.codecs))
    }
    fn comment_ranks(&self) -> &[u32] {
        self.comment_ranks
            .get_or_init(|| Self::ranks(&self.comments))
    }

    fn source_ranks(&self) -> Vec<u32> {
        let names: Vec<String> = self
            .sources
            .strings
            .iter()
            .map(|s| crate::fold::fold(&crate::cue::source_label(s)))
            .collect();

        let mut order: Vec<u32> = (0..names.len() as u32).collect();
        order.sort_by(|&a, &b| names[a as usize].cmp(&names[b as usize]));

        let mut rank = vec![0u32; order.len()];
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

    fn distinct_artists(&self) -> &[ArtistHit] {
        self.distinct_artists.get_or_init(|| {
            let mut seen: HashSet<u32> = HashSet::new();
            let mut out: Vec<ArtistHit> = Vec::new();
            for row in 0..self.len() as u32 {
                if !self.is_browsable(row) {
                    continue;
                }
                let sym = self.album_artist[row as usize];
                if seen.insert(sym) {
                    out.push(ArtistHit {
                        album_artist: sym,
                        row,
                    });
                }
            }
            out
        })
    }

    pub fn genre_terms(&self) -> &SymTable {
        self.genre_terms.get_or_init(|| {
            let mut rows = vec![0u32; self.genres.strings.len()];
            for (row, &sym) in self.genre.iter().enumerate() {
                if self.is_browsable(row as u32) {
                    rows[sym as usize] += 1;
                }
            }
            if !self.fold {
                let mut seen: HashSet<String> = HashSet::new();
                let mut strings: Vec<String> = Vec::new();
                for (sym, s) in self.genres.strings.iter().enumerate() {
                    if rows[sym] == 0 {
                        continue;
                    }
                    for part in crate::genre::split(s) {
                        let part = crate::genre::resolve(part);
                        if seen.insert(part.clone()) {
                            strings.push(part);
                        }
                    }
                }
                let lower = strings.iter().map(|s| crate::fold::fold(s)).collect();
                return Box::new(SymTable {
                    strings,
                    lower,
                    sort: Vec::new(),
                    sort_lower: Vec::new(),
                });
            }
            let mut order: Vec<String> = Vec::new();
            let mut casings: HashMap<String, HashMap<String, u32>> = HashMap::new();
            for (sym, s) in self.genres.strings.iter().enumerate() {
                if rows[sym] == 0 {
                    continue;
                }
                for part in crate::genre::split(s) {
                    let part = crate::genre::resolve(part);
                    let key = part.to_lowercase();
                    let entry = casings.entry(key.clone()).or_insert_with(|| {
                        order.push(key);
                        HashMap::new()
                    });
                    *entry.entry(part).or_default() += rows[sym];
                }
            }
            let strings: Vec<String> = order
                .iter()
                .map(|key| {
                    casings[key]
                        .iter()
                        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
                        .map(|(s, _)| s.to_string())
                        .expect("every ordered key has at least one casing")
                })
                .collect();
            let lower = strings.iter().map(|s| crate::fold::fold(s)).collect();
            Box::new(SymTable {
                strings,
                lower,
                sort: Vec::new(),
                sort_lower: Vec::new(),
            })
        })
    }

    fn distinct_albums(&self) -> &[AlbumHit] {
        self.distinct_albums.get_or_init(|| {
            let mut seen: HashSet<u64> = HashSet::new();
            let mut out: Vec<AlbumHit> = Vec::new();
            for row in 0..self.len() as u32 {
                if !self.is_browsable(row) {
                    continue;
                }
                let i = row as usize;
                let album_artist = self.album_artist[i];
                let album = self.album[i];
                let key = (album_artist as u64) << 32 | album as u64;
                if seen.insert(key) {
                    out.push(AlbumHit {
                        album_artist,
                        album,
                        row,
                    });
                }
            }
            out
        })
    }

    pub fn sort_canonical(&self) -> Vec<u32> {
        let a_rank = self.album_artist_ranks();
        let b_rank = self.album_ranks();
        let mut idx = self.browse_rows();
        idx.par_sort_unstable_by_key(|&i| {
            let i = i as usize;
            (
                a_rank[self.album_artist[i] as usize],
                b_rank[self.album[i] as usize],
                self.disc_no[i],
                self.track_no[i],
            )
        });
        idx
    }

    pub fn canonical_key(&self, row: usize) -> (u32, u32, u16, u16) {
        (
            self.album_artist_ranks()[self.album_artist[row] as usize],
            self.album_ranks()[self.album[row] as usize],
            self.disc_no[row],
            self.track_no[row],
        )
    }

    pub fn sort_title(&self) -> Vec<u32> {
        let mut idx = self.browse_rows();
        idx.par_sort_unstable_by(|&a, &b| {
            self.title_sort_key(a as usize)
                .cmp(self.title_sort_key(b as usize))
        });
        idx
    }

    pub fn sort_year(&self) -> Vec<u32> {
        let mut idx = self.browse_rows();
        idx.par_sort_unstable_by_key(|&i| self.year[i as usize]);
        idx
    }

    pub fn sort_view(&self, view: &[u32], key: SortKey, descending: bool) -> Vec<u32> {
        match key {
            SortKey::Title => self.order_view(view, descending, |i| self.title_sort_key(i)),
            SortKey::TitleSort => self.order_view(view, descending, move |i| {
                let sort = self.title_sort_lowered(i);
                if sort.is_empty() {
                    (empty_group(descending), "")
                } else {
                    (valued_group(descending), sort)
                }
            }),
            SortKey::Artist => {
                let rank = self.artist_ranks();
                self.order_view(view, descending, move |i| rank[self.artist[i] as usize])
            }
            SortKey::ArtistSort => {
                let rank = self.artist_sort_ranks();
                self.order_view(view, descending, move |i| {
                    sort_only_key(&self.artists, rank, self.artist[i] as usize, descending)
                })
            }
            SortKey::AlbumArtist => {
                let rank = self.album_artist_ranks();
                self.order_view(view, descending, move |i| {
                    rank[self.album_artist[i] as usize]
                })
            }
            SortKey::AlbumArtistSort => {
                let rank = self.album_artist_sort_ranks();
                self.order_view(view, descending, move |i| {
                    sort_only_key(
                        &self.album_artists,
                        rank,
                        self.album_artist[i] as usize,
                        descending,
                    )
                })
            }
            SortKey::Album => {
                let rank = self.album_ranks();
                self.order_view(view, descending, move |i| rank[self.album[i] as usize])
            }
            SortKey::AlbumSort => {
                let rank = self.album_sort_ranks();
                self.order_view(view, descending, move |i| {
                    sort_only_key(&self.albums, rank, self.album[i] as usize, descending)
                })
            }
            SortKey::Genre => {
                let rank = self.genre_ranks();
                self.order_view(view, descending, move |i| rank[self.genre[i] as usize])
            }
            SortKey::Year => self.order_view(view, descending, |i| self.year[i]),
            SortKey::TrackNo => self.order_view(view, descending, |i| self.track_no[i]),
            SortKey::Duration => self.order_view(view, descending, |i| self.duration_ms[i]),
            SortKey::Codec => {
                let rank = self.codec_ranks();
                self.order_view(view, descending, move |i| rank[self.codec[i] as usize])
            }
            SortKey::Source => {
                let rank = self.source_ranks();
                self.order_view(view, descending, move |i| rank[self.source[i] as usize])
            }
            SortKey::Comment => {
                let rank = self.comment_ranks();
                self.order_view(view, descending, move |i| {
                    rank[self.comment_sym(i) as usize]
                })
            }
            SortKey::Bitrate => self.order_view(view, descending, |i| self.bitrate_kbps[i]),
            SortKey::SampleRate => self.order_view(view, descending, |i| self.sample_rate_hz[i]),
            SortKey::BitDepth => self.order_view(view, descending, |i| self.bit_depth[i]),
            SortKey::Rating => {
                self.order_view(view, descending, |i| self.rating[i].load(Ordering::Relaxed))
            }
            SortKey::Plays => {
                self.order_view(view, descending, |i| self.plays[i].load(Ordering::Relaxed))
            }
            SortKey::Added => self.order_view(view, descending, |i| self.added[i]),
            SortKey::TrackGain => self.order_view(view, descending, |i| self.gain_key(i, false)),
            SortKey::AlbumGain => self.order_view(view, descending, |i| self.gain_key(i, true)),
            SortKey::Bpm => self.order_view(view, descending, |i| self.bpm[i]),
        }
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

    fn order_view<K, F>(&self, view: &[u32], descending: bool, primary: F) -> Vec<u32>
    where
        K: Ord,
        F: Fn(usize) -> K + Sync,
    {
        let a_rank = self.album_artist_ranks();
        let b_rank = self.album_ranks();
        let canonical = |i: usize| {
            (
                a_rank[self.album_artist[i] as usize],
                b_rank[self.album[i] as usize],
                self.disc_no[i],
                self.track_no[i],
            )
        };

        let mut idx: Vec<u32> = if self.dead_rows == 0 {
            view.to_vec()
        } else {
            view.iter()
                .copied()
                .filter(|&row| !self.dead[row as usize])
                .collect()
        };
        idx.par_sort_unstable_by(|&a, &b| {
            let (a, b) = (a as usize, b as usize);
            let ord = primary(a).cmp(&primary(b));
            let ord = if descending { ord.reverse() } else { ord };
            ord.then_with(|| canonical(a).cmp(&canonical(b)))
        });
        idx
    }

    pub fn apply_upserts(
        &mut self,
        shard: Builder,
        index: &HashMap<i64, u32>,
        plays: &HashMap<i64, u32>,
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
        self.sym_index = Some(sym);

        if self.comment.is_none() && shard.comments.table.iter().any(|c| !c.is_empty()) {
            self.comment = Some(vec![0; self.len()]);
        }
        let tables = [&a, &aa, &b, &g, &c, &f, &s, &cm];
        let symbols_moved = tables.iter().any(|t| t.moved);

        let reordered = tables.iter().any(|t| t.reordered);
        let (map_a, map_aa, map_b, map_g, map_c, map_f, map_s, map_cm) =
            (a.map, aa.map, b.map, g.map, c.map, f.map, s.map, cm.map);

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
            self.plays
                .push(AtomicU32::new(plays.get(&id).copied().unwrap_or(0)));
            self.added.push(shard.added[i]);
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
        let a_rank = self.album_artist_ranks();
        let b_rank = self.album_ranks();
        let key = |row: u32| {
            let i = row as usize;
            (
                a_rank[self.album_artist[i] as usize],
                b_rank[self.album[i] as usize],
                self.disc_no[i],
                self.track_no[i],
            )
        };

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
        if symbols_moved {
            self.artist_ranks = OnceLock::new();
            self.album_artist_ranks = OnceLock::new();
            self.album_ranks = OnceLock::new();
            self.genre_ranks = OnceLock::new();
            self.codec_ranks = OnceLock::new();
            self.comment_ranks = OnceLock::new();
            self.sort_ranks = OnceLock::new();
        }
    }

    pub fn heap_bytes(&self) -> usize {
        (self.db_id.capacity() + self.added.capacity()) * 8
            + self.title.heap_bytes()
            + self.title_lower.heap_bytes()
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
                + self.comment.as_ref().map_or(0, Vec::capacity))
                * 4
            + (self.year.capacity()
                + self.disc_no.capacity()
                + self.track_no.capacity()
                + self.bitrate_kbps.capacity())
                * 2
            + (self.duration_ms.capacity() + self.sample_rate_hz.capacity()) * 4
            + self.rating.capacity()
            + self.month.capacity()
            + self.day.capacity()
            + self.bit_depth.capacity()
            + self.plays.capacity() * 4
            + self.artists.heap_bytes()
            + self.album_artists.heap_bytes()
            + self.albums.heap_bytes()
            + self.genres.heap_bytes()
            + self.codecs.heap_bytes()
            + self.folders.heap_bytes()
            + self.sources.heap_bytes()
            + self.comments.heap_bytes()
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
