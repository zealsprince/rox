use super::*;

impl Projection {
    pub(super) fn ranks(table: &SymTable) -> Vec<u32> {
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

    pub(super) fn album_artist_ranks(&self) -> &[u32] {
        self.album_artist_ranks
            .get_or_init(|| Self::ranks(&self.album_artists))
    }
    pub(super) fn album_ranks(&self) -> &[u32] {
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
    fn composer_ranks(&self) -> &[u32] {
        self.composer_ranks
            .get_or_init(|| Self::ranks(&self.composers))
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
            SortKey::Composer => {
                let rank = self.composer_ranks();
                self.order_view(view, descending, move |i| {
                    rank[self.composer_sym(i) as usize]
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
}
