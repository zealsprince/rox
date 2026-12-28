use super::*;

impl Projection {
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

    pub(super) fn source_hidden(&self, sym: u32) -> bool {
        self.hidden.get(sym as usize).copied().unwrap_or(false)
    }

    /// A track of the library that's a file on disk.
    pub fn is_file(&self, row: u32) -> bool {
        self.is_browsable(row) && self.resolve(row).source == "local"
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

    pub(super) fn browse_rows(&self) -> Vec<u32> {
        (0..self.len() as u32)
            .filter(|&row| self.is_browsable(row))
            .collect()
    }

    pub(super) fn live_rows(&self) -> Vec<u32> {
        (0..self.len() as u32)
            .filter(|&row| self.is_listed(row))
            .collect()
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

    /// The years original dates name, newest first: what an `originalyear:` search can match.
    pub fn distinct_original_years(&self) -> Vec<u16> {
        let Some(column) = &self.original else {
            return Vec::new();
        };

        let mut years: Vec<u16> = column
            .iter()
            .enumerate()
            .map(|(row, &packed)| (row, unpack_original(packed).year))
            .filter(|&(row, y)| y != 0 && self.is_browsable(row as u32))
            .map(|(_, y)| y)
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
            Sym {
                column: &'a [u32],
                ok: Vec<bool>,
            },
            Comment(Vec<bool>),
            Composer(Vec<bool>),
            Text(TextTag, Vec<bool>),
            /// By row, since few rows have any one of these tags.
            Extra(Vec<bool>),
            Year(Vec<bool>),
            OriginalYear(Vec<bool>),
        }

        let fold = self.fold;
        let sym_ok = |table: &SymTable, values: &[String]| -> Vec<bool> {
            table
                .strings
                .iter()
                .map(|s| values.iter().any(|v| crate::value_eq(v, s, fold)))
                .collect()
        };
        let artist_ok = |table: &SymTable, values: &[String]| -> Vec<bool> {
            table
                .strings
                .iter()
                .map(|s| values.iter().any(|v| artist_has(s, v, fold)))
                .collect()
        };
        let checks: Vec<Check> = filter
            .fields
            .iter()
            .filter(|(_, values)| !values.is_empty())
            .map(|(field, values)| match field {
                FilterField::Artist => Check::Sym {
                    column: &self.artist,
                    ok: artist_ok(&self.artists, values),
                },
                FilterField::AlbumArtist => Check::Sym {
                    column: &self.album_artist,
                    ok: artist_ok(&self.album_artists, values),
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
                FilterField::Composer => Check::Composer(
                    self.composers
                        .strings
                        .iter()
                        .map(|s| values.iter().any(|v| composer_has(s, v, fold)))
                        .collect(),
                ),
                FilterField::Year | FilterField::OriginalYear => {
                    let mut ok = vec![false; usize::from(u16::MAX) + 1];
                    for v in values {
                        if let Ok(y) = v.parse::<u16>() {
                            ok[y as usize] = true;
                        }
                    }

                    match field {
                        FilterField::Year => Check::Year(ok),
                        _ => Check::OriginalYear(ok),
                    }
                }

                crate::text_filter_fields!() => {
                    let tag = field.text().expect("each text field names a shown tag");

                    Check::Text(
                        tag,
                        self.text_table(tag)
                            .strings
                            .iter()
                            .map(|s| values.iter().any(|v| composer_has(s, v, fold)))
                            .collect(),
                    )
                }

                FilterField::Extra(tag) => {
                    let hit = |s: &str| values.iter().any(|v| composer_has(s, v, fold));
                    let none = hit("");

                    Check::Extra(match self.extras.get(*tag) {
                        Some(column) => column.matching(self.len(), none, hit),
                        None => vec![none; self.len()],
                    })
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
                        Check::Composer(ok) => ok[self.composer_sym(i) as usize],
                        Check::Text(tag, ok) => ok[self.text_sym(*tag, i) as usize],
                        Check::Extra(ok) => ok[i],
                        Check::Year(ok) => ok[self.year[i] as usize],
                        Check::OriginalYear(ok) => ok[self.original_or_own(i).year as usize],
                    })
                })
                .collect(),
        )
    }

    /// Whether each genre tag, by its symbol, holds `genre`.
    pub fn tags_holding(&self, genre: &str) -> Vec<bool> {
        self.genres
            .strings
            .iter()
            .map(|s| crate::genre::has(s, genre, self.fold))
            .collect()
    }

    /// The genre called `name` as [`Self::genre_terms`] spells it. A genre merged into another is
    /// that other one.
    pub fn genre_named(&self, name: &str) -> Option<&str> {
        let terms = self.genre_terms();
        let at = terms.find(&crate::genre::resolve(name), self.fold)?;

        Some(&terms.strings[at as usize])
    }

    /// The genre `name` spells in any casing, also where the library tells casings apart. Of
    /// several it's the one with the most tracks.
    pub fn genre_in_any_case(&self, name: &str) -> Option<&str> {
        let name = crate::genre::resolve(name).to_lowercase();
        let spelled = |hit: &GenreHit| self.genre_terms().strings[hit.genre as usize].as_str();

        self.distinct_genres()
            .iter()
            .filter(|hit| spelled(hit).to_lowercase() == name)
            .max_by_key(|hit| hit.tracks)
            .map(spelled)
    }

    pub fn filter_genre(&self, genre: &str) -> Vec<u32> {
        let ok = self.tags_holding(genre);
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

    pub(super) fn scan_rows_in(
        &self,
        scope: SearchScope,
        pred: impl Fn(usize) -> bool + Sync,
    ) -> Vec<u32> {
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

    pub(super) fn distinct_artists(&self) -> &[ArtistHit] {
        self.distinct_artists.get_or_init(|| {
            let mut seen: HashSet<u32> = HashSet::new();
            let mut out: Vec<ArtistHit> = Vec::new();
            for row in 0..self.len() as u32 {
                if !self.is_browsable(row) {
                    continue;
                }
                for &sym in self.album_artists.held(&self.album_artist[row as usize]) {
                    if seen.insert(sym) {
                        out.push(ArtistHit {
                            album_artist: sym,
                            row,
                        });
                    }
                }
            }
            out
        })
    }

    /// How many browsable rows wear each genre tag, by its symbol.
    fn genre_rows(&self) -> Vec<u32> {
        let mut rows = vec![0u32; self.genres.strings.len()];
        for (row, &sym) in self.genre.iter().enumerate() {
            if self.is_browsable(row as u32) {
                rows[sym as usize] += 1;
            }
        }
        rows
    }

    /// Every genre in [`Self::genre_terms`] with its tracks. A track counts once for a genre its
    /// tag names twice.
    pub fn distinct_genres(&self) -> &[GenreHit] {
        self.distinct_genres.get_or_init(|| {
            let spelled = |part: &str| match self.fold {
                true => part.to_lowercase(),
                false => part.to_string(),
            };

            let mut hits: Vec<GenreHit> = Vec::new();
            let mut at: HashMap<String, usize> = HashMap::new();
            for (genre, name) in self.genre_terms().strings.iter().enumerate() {
                at.insert(spelled(name), genre);
                hits.push(GenreHit {
                    genre: genre as u32,
                    tracks: 0,
                    leads: false,
                });
            }

            for (tag, rows) in self.genres.strings.iter().zip(self.genre_rows()) {
                if rows == 0 {
                    continue;
                }

                let held: HashSet<usize> = crate::genre::split(tag)
                    .filter_map(|part| at.get(&spelled(&crate::genre::resolve(part))).copied())
                    .collect();
                for genre in held {
                    hits[genre].tracks += rows;
                }
            }
            hits
        })
    }

    pub fn genre_terms(&self) -> &SymTable {
        self.genre_terms.get_or_init(|| {
            let rows = self.genre_rows();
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
                    elsewhere: Vec::new(),
                    parts: HashMap::new(),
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
                elsewhere: Vec::new(),
                parts: HashMap::new(),
            })
        })
    }

    pub(super) fn distinct_albums(&self) -> &[AlbumHit] {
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
}
