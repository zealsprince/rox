use super::*;

#[derive(Default)]
pub struct Builder {
    pub(super) db_id: Vec<i64>,
    pub(super) title: Arena,
    pub(super) title_lower: Arena,
    pub(super) title_sort: Arena,
    pub(super) title_sort_lower: Arena,
    pub(super) file_name: Arena,
    pub(super) artist: Vec<u32>,
    pub(super) album_artist: Vec<u32>,
    pub(super) album: Vec<u32>,
    pub(super) genre: Vec<u32>,
    pub(super) year: Vec<u16>,
    pub(super) month: Vec<u8>,
    pub(super) day: Vec<u8>,
    pub(super) disc_no: Vec<u16>,
    pub(super) track_no: Vec<u16>,
    pub(super) duration_ms: Vec<u32>,
    pub(super) codec: Vec<u32>,
    pub(super) bitrate_kbps: Vec<u16>,
    pub(super) sample_rate_hz: Vec<u32>,
    pub(super) bit_depth: Vec<u8>,
    pub(super) rating: Vec<u8>,
    pub(super) added: Vec<i64>,
    pub(super) modified: Vec<u32>,
    pub(super) intake: Vec<u32>,
    pub(super) lyrics: Vec<u8>,
    pub(super) track_gain: Vec<i16>,
    pub(super) album_gain: Vec<i16>,
    pub(super) bpm: Vec<u16>,
    pub(super) bpm_source: Vec<crate::tempo::Source>,
    pub(super) sub: Vec<u16>,
    pub(super) folder: Vec<u32>,
    pub(super) source: Vec<u32>,
    pub(super) comment: Vec<u32>,
    pub(super) composer: Vec<u32>,
    /// Packed by `pack_original`, 0 where a track has none.
    pub(super) original: Vec<u32>,
    pub(super) artists: Interner,
    pub(super) album_artists: Interner,
    pub(super) albums: Interner,
    pub(super) genres: Interner,
    pub(super) codecs: Interner,
    pub(super) folders: Interner,
    pub(super) sources: Interner,
    pub(super) comments: Interner,
    pub(super) composers: Interner,
    /// Per shown text tag, absent until a row has a value. Symbol 0 is the empty value.
    pub(super) text: [Option<Vec<u32>>; SHOWN],
    pub(super) texts: [Interner; SHOWN],
    pub(super) extras: crate::extra_tags::TagColumns,
    pub(super) overflowed: bool,
}

impl Builder {
    pub(super) fn new(fold: bool) -> Self {
        Builder {
            artists: Interner::names(fold),
            album_artists: Interner::names(fold),
            albums: Interner::folded(fold),
            genres: Interner::folded(fold),
            comments: Interner::folded(fold),
            composers: Interner::folded(fold),
            texts: text_interners(fold),
            ..Default::default()
        }
    }

    /// Reads the extra tags of the rows pushed so far, all of them from `ranges`.
    pub(super) fn lay_extras(
        &mut self,
        conn: &rusqlite::Connection,
        ranges: impl Iterator<Item = (i64, i64)>,
    ) -> rusqlite::Result<()> {
        self.extras = crate::extra_tags::load(conn, &self.db_id, ranges)?;
        Ok(())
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

    fn push_text(&mut self, title: &str, title_sort: &str, file_name: &str) -> bool {
        if self.title.push(title) {
            if self.title_lower.push_folded(title) {
                if self.title_sort.push(title_sort) {
                    if self.title_sort_lower.push_folded(title_sort) {
                        if self.file_name.push(file_name) {
                            return true;
                        }
                        self.title_sort_lower.pop();
                    }
                    self.title_sort.pop();
                }
                self.title_lower.pop();
            }
            self.title.pop();
        }
        false
    }

    pub(super) fn push(&mut self, row: store::ScanRow<'_>) -> bool {
        let file_name = match row.source == crate::cue::LOCAL {
            true => Path::new(row.path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(""),

            false => "",
        };
        if !self.push_text(row.title, row.title_sort, file_name) {
            self.overflowed = true;
            return false;
        }
        self.db_id.push(row.id);

        let owned = crate::cue::Origin::of(row.source) != crate::cue::Origin::Plugin;
        self.artist
            .push(self.artists.intern_row(row.artist, row.artist_sort, owned));
        self.album_artist.push(self.album_artists.intern_row(
            row.album_artist,
            row.album_artist_sort,
            owned,
        ));
        self.album
            .push(self.albums.intern_row(row.album, row.album_sort, owned));
        self.genre
            .push(self.genres.intern_row(row.genre, "", owned));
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
        self.modified.push(row.modified);
        self.intake.push(row.intake);
        self.lyrics.push(row.lyrics);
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
        self.comment
            .push(self.comments.intern_row(row.comment, "", owned));
        self.composer
            .push(self.composers.intern_row(row.composer, "", owned));
        self.original.push(pack_original(row.original_date));

        let rows = self.db_id.len();
        for (at, value) in row.texts.into_iter().enumerate() {
            let sym = self.texts[at].intern_row(value, "", owned);

            match &mut self.text[at] {
                Some(column) => column.push(sym),

                None if sym != 0 => {
                    let mut column = vec![0; rows - 1];
                    column.push(sym);
                    self.text[at] = Some(column);
                }

                None => {}
            }
        }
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

/// One interner per shown text tag, each holding the empty value as symbol 0 so a column made
/// late can be filled with zeros for the rows before it.
pub(super) fn text_interners(fold: bool) -> [Interner; SHOWN] {
    std::array::from_fn(|_| {
        let mut interner = Interner::folded(fold);
        interner.intern("", "");
        interner
    })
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

pub(super) fn absorb_shard(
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
        let (sort, foreign) = other.pick_sort(sym);
        let elsewhere = other.elsewhere(sym);
        let key: Box<str> = if fold {
            display.to_lowercase().into()
        } else {
            display.as_str().into()
        };
        let target = match map.get(&key) {
            Some(&known) => {
                // An owned row takes a name only plugins carried, its casing with it.
                let taken = !elsewhere && table.is_elsewhere(known as usize);
                if taken && table.recase(known as usize, &display) {
                    absorbed.moved = true;
                    absorbed.reordered = true;
                }
                if table.settle_sort(known as usize, &sort, foreign, !elsewhere) {
                    absorbed.moved = true;

                    absorbed.reordered = true;
                }
                known
            }
            None => {
                let fresh = table.push_named(&display, &sort, elsewhere);
                map.insert(key, fresh);
                absorbed.moved = true;
                fresh
            }
        };
        absorbed.map.push(target);
    }

    // After the loop, since a value's names can come after it in the shard.
    for (sym, &target) in absorbed.map.iter().enumerate() {
        if other.splits(&other.table[sym]) && !table.is_joined(target) {
            table.link_parts(target, fold, map);
        }
    }
    if table.any_joined() {
        table.sort_joined();
    }
    absorbed
}

pub(super) struct Absorbed {
    pub(super) map: Vec<u32>,
    pub(super) moved: bool,
    pub(super) reordered: bool,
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
    shard.lay_extras(conn, ids.iter().map(|&id| (id - 1, id)))?;
    Ok(shard)
}

pub(super) fn source_browsable(source: &str) -> bool {
    !matches!(
        crate::cue::Origin::of(source),
        crate::cue::Origin::Radio | crate::cue::Origin::Unknown
    )
}
