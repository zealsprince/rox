use super::*;

/// What asks for a track with nothing to count.
const NO_NUMBER: NumTerm = NumTerm {
    op: NumOp::Eq,
    value: 0,
};

impl Projection {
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

        // A name asked for on its own finds a track by several artists, once no track has that
        // name alone.
        if self.artists.any_joined() {
            for row in 0..self.len() as u32 {
                let i = row as usize;
                let sym = self.artist[i];
                if self.source[i] != local || !self.artists.is_joined(sym) || self.is_dead(row) {
                    continue;
                }

                for &name in self.artists.held(&sym) {
                    let key = (
                        self.artists.lower[name as usize].as_str(),
                        self.title_lower.get(i),
                    );
                    if let Some(slot @ None) = wanted.get_mut(&key) {
                        *slot = Some(row);
                    }
                }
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
            Composer(Vec<bool>),
            Text(TextTag, Vec<bool>),
            Rows(Vec<bool>),
            FileName(memmem::Finder<'a>),
            Year(Vec<bool>),
            OriginalYear(Vec<bool>),
            Num(QueryField, NumTerm),
            Unplayed,
            Undated(&'a [u32]),
            NoLyrics,
        }

        // A track with no date has no day to compare, so no comparison holds.
        let dated = |at: u32, num: &NumTerm| at != 0 && num.holds((now - i64::from(at)) / 86_400);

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
        // By row, since few rows have any one of these tags.
        let tagged = |tag: ExtraTag, hit: &dyn Fn(&str) -> bool| -> Vec<bool> {
            match self.extras.get(tag) {
                Some(column) => column.matching(self.len(), false, hit),
                None => vec![false; self.len()],
            }
        };
        let absent = |field: QueryField| -> Hits {
            if let Some(tag) = field.extra() {
                let mut rows = tagged(tag, &|_| true);
                rows.iter_mut().for_each(|has| *has = !*has);
                return Hits::Rows(rows);
            }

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
                QueryField::Composer => Hits::Composer(empty_syms(&self.composers)),
                QueryField::Text(tag) => Hits::Text(tag, empty_syms(self.text_table(tag))),
                QueryField::Year | QueryField::OriginalYear => {
                    let mut mask = vec![false; u16::MAX as usize + 1];
                    mask[0] = true;

                    match field {
                        QueryField::Year => Hits::Year(mask),
                        _ => Hits::OriginalYear(mask),
                    }
                }
                QueryField::LastPlayed => Hits::Unplayed,
                QueryField::Modified => Hits::Undated(&self.modified),
                QueryField::Intake => Hits::Undated(&self.intake),
                QueryField::Lyrics => Hits::NoLyrics,

                field => Hits::Num(field, NO_NUMBER),
            }
        };
        let hits: Vec<(bool, Hits)> = terms
            .iter()
            .map(|t| {
                let hit = match (t.mode, t.field) {
                    (TermMode::Absent | TermMode::Present, Some(field)) => absent(field),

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
                        Some(QueryField::Folder) if t.whole => Hits::Sym {
                            column: &self.folder,
                            mask: self
                                .folders
                                .lower
                                .par_iter()
                                .map(|folder| in_folder(folder, &t.needle))
                                .collect(),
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
                        Some(QueryField::Composer) => {
                            Hits::Composer(hit(&self.composers, &t.needle))
                        }
                        Some(field) if let Some(tag) = field.extra() => {
                            Hits::Rows(tagged(tag, &|value| {
                                crate::fold::fold(value).contains(&t.needle)
                            }))
                        }
                        // Always an extra tag, taken above.
                        Some(QueryField::Custom(_)) => Hits::Rows(Vec::new()),
                        // Has no value to match, only the two modes taken above.
                        Some(QueryField::Lyrics) => Hits::Rows(vec![false; self.len()]),
                        Some(QueryField::FileName) => {
                            Hits::FileName(memmem::Finder::new(t.needle.as_bytes()))
                        }
                        Some(QueryField::Text(tag)) => {
                            Hits::Text(tag, hit(self.text_table(tag), &t.needle))
                        }
                        Some(QueryField::Title) => {
                            Hits::Title(memmem::Finder::new(t.needle.as_bytes()))
                        }

                        Some(field @ (QueryField::Year | QueryField::OriginalYear)) => {
                            let years = year_strings();
                            let mask = (0..=u16::MAX as usize)
                                .map(|y| years.get(y).contains(&t.needle))
                                .collect();

                            match field {
                                QueryField::Year => Hits::Year(mask),
                                _ => Hits::OriginalYear(mask),
                            }
                        }
                        Some(
                            field @ (QueryField::Rating
                            | QueryField::Plays
                            | QueryField::LastPlayed
                            | QueryField::Added
                            | QueryField::Modified
                            | QueryField::Intake
                            | QueryField::TrackNo
                            | QueryField::DiscNo
                            | QueryField::Length
                            | QueryField::Bitrate
                            | QueryField::SampleRate
                            | QueryField::BitDepth
                            | QueryField::Bpm),
                        ) => Hits::Num(field, t.num.unwrap_or(NUM_NEVER)),
                    },
                };
                (t.negated() || t.mode == TermMode::Present, hit)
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
                    Hits::Composer(mask) => mask[self.composer_sym(i) as usize],
                    Hits::Text(tag, mask) => mask[self.text_sym(*tag, i) as usize],
                    Hits::Rows(rows) => rows[i],
                    Hits::FileName(finder) => finder
                        .find(crate::fold::fold(self.file_name.get(i)).as_bytes())
                        .is_some(),
                    Hits::Year(mask) => mask[self.year[i] as usize],
                    Hits::OriginalYear(mask) => mask[self.original_date(i).year as usize],
                    Hits::Unplayed => self.last_played[i].load(Ordering::Relaxed) == 0,
                    // A track never played has no day to compare, so no comparison holds.
                    Hits::Num(QueryField::LastPlayed, num) => {
                        match self.last_played[i].load(Ordering::Relaxed) {
                            0 => false,
                            at => num.holds((now - i64::from(at)) / 86_400),
                        }
                    }
                    Hits::Undated(dates) => dates[i] == 0,
                    Hits::NoLyrics => !self.has_lyrics(i),
                    Hits::Num(QueryField::Modified, num) => dated(self.modified[i], num),
                    Hits::Num(QueryField::Intake, num) => dated(self.intake[i], num),
                    Hits::Num(field, num) if field.measured() => match self.measure(*field, i) {
                        0 => *num == NO_NUMBER,
                        n => num.holds(n),
                    },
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

    /// The number a file states for `field`, 0 for none.
    fn measure(&self, field: QueryField, i: usize) -> i64 {
        match field {
            QueryField::TrackNo => self.track_no[i].into(),
            QueryField::DiscNo => self.disc_no[i].into(),
            QueryField::Length => (self.duration_ms[i] / 1000).into(),
            QueryField::Bitrate => self.bitrate_kbps[i].into(),
            QueryField::SampleRate => self.sample_rate_hz[i].into(),
            QueryField::BitDepth => self.bit_depth[i].into(),
            QueryField::Bpm => unpack_bpm(self.bpm[i]).map_or(0, |bpm| bpm.round() as i64),
            _ => 0,
        }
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

    /// The genres `query` names, each one that's exactly it first, then by how many tracks they
    /// have.
    pub fn search_genres(&self, query: &str) -> Vec<GenreHit> {
        let terms = parse_query(query);
        if terms.is_empty() {
            return Vec::new();
        }

        let names = self.genre_terms();
        let matches = |lower: &str| {
            terms.iter().all(|t| {
                if matches!(t.mode, TermMode::Absent | TermMode::Present) {
                    return false;
                }
                let hit = match t.field {
                    None | Some(QueryField::Genre) => lower.contains(&t.needle),
                    _ => return false,
                };
                hit != t.negated()
            })
        };
        let asked = terms
            .iter()
            .filter(|t| !t.negated())
            .map(|t| t.needle.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let pinned = terms.iter().all(|t| t.field.is_some());

        let mut hits: Vec<GenreHit> = self
            .distinct_genres()
            .iter()
            .filter(|h| matches(&names.lower[h.genre as usize]))
            .map(|h| GenreHit {
                leads: pinned || names.lower[h.genre as usize] == asked,
                ..*h
            })
            .collect();
        hits.sort_by(|a, b| {
            let (a_at, b_at) = (a.genre as usize, b.genre as usize);

            (names.lower[b_at] == asked)
                .cmp(&(names.lower[a_at] == asked))
                .then_with(|| b.tracks.cmp(&a.tracks))
                .then_with(|| names.strings[a_at].cmp(&names.strings[b_at]))
        });
        hits
    }

    pub fn search_artists(&self, query: &str) -> Vec<ArtistHit> {
        let terms = parse_query(query);
        if terms.is_empty() {
            return Vec::new();
        }

        let matches = |name_lower: &str, sort_lower: &str| {
            terms.iter().all(|t| {
                if matches!(t.mode, TermMode::Absent | TermMode::Present) {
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
                if matches!(t.mode, TermMode::Absent | TermMode::Present) {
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
}
