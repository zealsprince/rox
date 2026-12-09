use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::projection::{FilterSet, Projection, SortKey, SymTable};

const PAR_CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row {
    Track(u32),
    Head(u32, u8),
    Disc(u16),
}

#[derive(Debug)]
pub struct Group {
    pub first: u32,
    pub tracks: u32,
    pub key: u64,
    pub collapsed: bool,
    pub members: Range<usize>,
    pub total_ms: u64,
    pub codec: Option<u32>,
    pub min_kbps: u16,
    pub max_kbps: u16,
    pub bit_depth: Option<u8>,
    pub sample_rate_hz: Option<u32>,
    pub art: Option<Vec<PathBuf>>,
}

impl Group {
    pub fn codec_name<'a>(&self, projection: &'a Projection) -> Option<&'a str> {
        self.codec
            .map(|sym| projection.codecs.strings[sym as usize].as_str())
    }
}

#[derive(Clone, Copy)]
pub struct Grouping<'a> {
    pub head_rows: u8,
    pub pre_sort: Option<SortKey>,
    pub key: &'a dyn Fn(&Projection, u32) -> u64,
    pub discs: bool,
    pub solo_heads: bool,
    pub collapse: Option<&'a CollapseKeys>,
    /// Places a track in several groups: it pushes one key per group, and the keys order the
    /// groups. A track that pushes none drops out. None keeps one place per track, under `key`.
    pub items: Option<&'a ItemKeys>,
}

pub type ItemKeys = dyn Fn(&Projection, u32, &mut Vec<u64>);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroupKind {
    Album,
    Artist,
    Genre,
    Year,
    /// A track sits under each of its composers.
    Composer,
}

impl GroupKind {
    pub fn key(self, projection: &Projection, row: u32) -> u64 {
        let i = row as usize;
        match self {
            GroupKind::Album => {
                (projection.album_artist[i] as u64) << 32 | projection.album[i] as u64
            }
            GroupKind::Artist => projection.album_artist[i] as u64,
            GroupKind::Genre => projection.genre[i] as u64,
            GroupKind::Year => projection.year[i] as u64,
            GroupKind::Composer => {
                let names = projection.composer_names();
                let held = &names.of[projection.composer_sym(i) as usize];
                held.iter().copied().min().unwrap_or(0) as u64
            }
        }
    }

    pub fn sorted_by(self, key: SortKey) -> bool {
        let by_artist = matches!(
            key,
            SortKey::Artist | SortKey::ArtistSort | SortKey::AlbumArtist | SortKey::AlbumArtistSort
        );

        match self {
            GroupKind::Album => by_artist || matches!(key, SortKey::Album | SortKey::AlbumSort),
            GroupKind::Artist => by_artist,
            GroupKind::Genre => key == SortKey::Genre,
            GroupKind::Year => key == SortKey::Year,
            GroupKind::Composer => key == SortKey::Composer,
        }
    }

    pub fn name(self, projection: &Projection, row: u32) -> GroupName {
        let i = row as usize;
        let sym = |table: &SymTable, sym: u32| table.strings[sym as usize].clone();
        match self {
            GroupKind::Album => GroupName::Album(
                sym(&projection.album_artists, projection.album_artist[i]),
                sym(&projection.albums, projection.album[i]),
            ),
            GroupKind::Artist => {
                GroupName::Name(sym(&projection.album_artists, projection.album_artist[i]))
            }
            GroupKind::Genre => GroupName::Name(sym(&projection.genres, projection.genre[i])),
            GroupKind::Year => GroupName::Name(projection.year[i].to_string()),
            GroupKind::Composer => {
                let names = &projection.composer_names().names;
                GroupName::Name(names[self.key(projection, row) as usize].clone())
            }
        }
    }

    /// The name of a group as built, which for a track in several groups depends on which
    /// group it is.
    pub fn group_name(self, projection: &Projection, group: &Group) -> GroupName {
        match self {
            GroupKind::Composer => {
                let names = &projection.composer_names().names;
                GroupName::Name(names.get(group.key as usize).cloned().unwrap_or_default())
            }
            _ => self.name(projection, group.first),
        }
    }

    /// The keys that place a track in several groups, for the kinds that do. Under a composer
    /// pin or a Composer pick in the filter, a track only sits under the names that match.
    pub fn items(self, query: &str, filter: &FilterSet) -> Option<Box<ItemKeys>> {
        if self != GroupKind::Composer {
            return None;
        }

        let pins: Vec<String> = crate::projection::parse_query(query)
            .into_iter()
            .filter(|term| {
                term.field == Some(crate::projection::QueryField::Composer)
                    && term.mode == crate::projection::TermMode::Match
            })
            .map(|term| term.needle)
            .collect();
        let picks: Vec<String> = filter
            .fields
            .iter()
            .filter(|(field, _)| *field == crate::projection::FilterField::Composer)
            .flat_map(|(_, values)| values.iter().cloned())
            .collect();

        Some(Box::new(
            move |projection: &Projection, row: u32, out: &mut Vec<u64>| {
                let names = projection.composer_names();
                let held = &names.of[projection.composer_sym(row as usize) as usize];
                let wanted = |name: &str| {
                    let pinned = pins.is_empty() || {
                        let folded = crate::fold::fold(name);
                        pins.iter().any(|pin| folded.contains(pin.as_str()))
                    };
                    let picked = picks.is_empty()
                        || picks
                            .iter()
                            .any(|pick| crate::value_eq(name, pick, projection.fold));
                    pinned && picked
                };

                out.extend(
                    held.iter()
                        .filter(|&&at| wanted(&names.names[at as usize]))
                        .map(|&at| at as u64),
                );

                // A pin can match across the "; " that joins two names, and then no single name
                // holds it. The track still matched, so it keeps every place.
                if out.is_empty() {
                    out.extend(held.iter().map(|&at| at as u64));
                }
            },
        ))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum GroupName {
    Album(String, String),
    Name(String),
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CollapseState {
    pub all: bool,

    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub except: Vec<GroupName>,
}

impl CollapseState {
    pub fn is_default(&self) -> bool {
        !self.all && self.except.is_empty()
    }

    pub fn flip(&mut self, name: GroupName) {
        match self.except.iter().position(|n| *n == name) {
            Some(ix) => {
                self.except.remove(ix);
            }
            None => self.except.push(name),
        }
    }

    pub fn keys(&self, kind: GroupKind, projection: &Projection) -> CollapseKeys {
        let fold = projection.fold;
        let norm = |s: &str| {
            if fold {
                crate::fold::fold(s)
            } else {
                s.to_string()
            }
        };
        let mut except = HashSet::new();
        match kind {
            GroupKind::Album => {
                let pairs: Vec<(String, String)> = self
                    .except
                    .iter()
                    .filter_map(|name| match name {
                        GroupName::Album(artist, album) => Some((norm(artist), norm(album))),
                        GroupName::Name(_) => None,
                    })
                    .collect();
                let artists = symbols(
                    &projection.album_artists,
                    fold,
                    pairs.iter().map(|(artist, _)| artist.as_str()),
                );
                let albums = symbols(
                    &projection.albums,
                    fold,
                    pairs.iter().map(|(_, album)| album.as_str()),
                );
                for (artist, album) in &pairs {
                    let (Some(artist_syms), Some(album_syms)) =
                        (artists.get(artist.as_str()), albums.get(album.as_str()))
                    else {
                        continue;
                    };
                    for &a in artist_syms {
                        except.extend(album_syms.iter().map(|&b| (a as u64) << 32 | b as u64));
                    }
                }
            }
            GroupKind::Artist | GroupKind::Genre => {
                let names: Vec<String> = self
                    .except
                    .iter()
                    .filter_map(|name| match name {
                        GroupName::Name(name) => Some(norm(name)),
                        GroupName::Album(..) => None,
                    })
                    .collect();
                let table = match kind {
                    GroupKind::Artist => &projection.album_artists,
                    _ => &projection.genres,
                };
                let found = symbols(table, fold, names.iter().map(String::as_str));
                except.extend(found.values().flatten().map(|&sym| sym as u64));
            }
            GroupKind::Year => {
                except.extend(self.except.iter().filter_map(|name| match name {
                    GroupName::Name(year) => year.parse::<u16>().ok().map(u64::from),
                    GroupName::Album(..) => None,
                }));
            }
            GroupKind::Composer => {
                let saved: HashSet<String> = self
                    .except
                    .iter()
                    .filter_map(|name| match name {
                        GroupName::Name(name) => Some(norm(name)),
                        GroupName::Album(..) => None,
                    })
                    .collect();
                let names = &projection.composer_names().names;
                except.extend(
                    names
                        .iter()
                        .enumerate()
                        .filter(|(_, name)| saved.contains(&norm(name)))
                        .map(|(at, _)| at as u64),
                );
            }
        }
        CollapseKeys {
            all: self.all,
            except,
        }
    }
}

fn symbols<'n>(
    table: &SymTable,
    fold: bool,
    names: impl Iterator<Item = &'n str>,
) -> HashMap<&'n str, Vec<u32>> {
    let names: HashSet<&str> = names.collect();
    let mut found: HashMap<&str, Vec<u32>> = HashMap::new();
    if names.is_empty() {
        return found;
    }

    let column = if fold { &table.lower } else { &table.strings };
    for (sym, s) in column.iter().enumerate() {
        if let Some(&name) = names.get(s.as_str()) {
            found.entry(name).or_default().push(sym as u32);
        }
    }
    found
}

#[derive(Debug, Default)]
pub struct CollapseKeys {
    pub all: bool,
    pub except: HashSet<u64>,
}

impl CollapseKeys {
    pub fn collapsed(&self, key: u64) -> bool {
        self.all != self.except.contains(&key)
    }
}

pub struct ViewSpec<'a> {
    pub query: &'a str,
    pub filter: &'a FilterSet,
    pub similar: Option<(&'a HashMap<i64, f32>, bool)>,
    pub sort: Option<(SortKey, bool)>,
    pub grouping: Option<Grouping<'a>>,
}

pub struct View {
    pub rows: Arc<Vec<Row>>,
    pub groups: Vec<Group>,
    pub order: Arc<Vec<u32>>,
    pub collapsible: bool,
    /// Some track sits in more than one group, so `order` and the rows hold it more than once.
    pub repeats: bool,
}

pub fn view_for(
    projection: &Projection,
    order: Arc<Vec<u32>>,
    spec: &ViewSpec,
) -> (Arc<Vec<Row>>, Vec<Group>) {
    let view = view_with_order(projection, order, spec);
    (view.rows, view.groups)
}

pub fn view_with_order(projection: &Projection, order: Arc<Vec<u32>>, spec: &ViewSpec) -> View {
    let base = if spec.query.is_empty() {
        order
    } else {
        Arc::new(projection.search(spec.query))
    };

    let base = match projection.filter_mask(spec.filter) {
        Some(mask) => Arc::new(
            base.par_iter()
                .with_min_len(PAR_CHUNK)
                .copied()
                .filter(|&row| mask[row as usize])
                .collect(),
        ),
        None => base,
    };

    if let Some((scores, desc)) = spec.similar {
        let mut rows: Vec<u32> = base.iter().copied().collect();
        rows.sort_by(|a, b| {
            let (a, b) = (
                scores.get(&projection.db_id[*a as usize]),
                scores.get(&projection.db_id[*b as usize]),
            );
            match (a, b) {
                (Some(a), Some(b)) => {
                    if desc {
                        b.total_cmp(a)
                    } else {
                        a.total_cmp(b)
                    }
                }
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
        });
        return flat(Arc::new(rows));
    }
    match spec.sort {
        Some((key, desc)) => {
            let sorted = Arc::new(projection.sort_view(&base, key, desc));
            match &spec.grouping {
                Some(grouping) => {
                    let solo_heads = grouping.solo_heads || !spec.query.is_empty();
                    let grouping = Grouping {
                        collapse: None,
                        ..*grouping
                    };
                    lay_out(sorted, projection, &grouping, solo_heads, false)
                }
                _ => flat(sorted),
            }
        }
        None => match &spec.grouping {
            Some(grouping) => {
                let base = match grouping.pre_sort {
                    Some(key) => Arc::new(projection.sort_view(&base, key, false)),
                    None => base,
                };

                let collapsible = spec.query.is_empty();
                let grouping = Grouping {
                    collapse: grouping.collapse.filter(|_| collapsible),
                    ..*grouping
                };
                lay_out(base, projection, &grouping, true, collapsible)
            }
            _ => flat(base),
        },
    }
}

fn flat(order: Arc<Vec<u32>>) -> View {
    View {
        rows: Arc::new(
            order
                .par_iter()
                .with_min_len(PAR_CHUNK)
                .copied()
                .map(Row::Track)
                .collect(),
        ),
        groups: Vec::new(),
        order,
        collapsible: false,
        repeats: false,
    }
}

fn lay_out(
    order: Arc<Vec<u32>>,
    projection: &Projection,
    grouping: &Grouping,
    solo_heads: bool,
    collapsible: bool,
) -> View {
    let (order, keys, repeats) = match grouping.items {
        Some(items) => {
            let (order, keys, repeats) = spread(&order, projection, items);
            (Arc::new(order), Some(keys), repeats)
        }
        None => (order, None, false),
    };

    let (rows, groups) =
        group_rows_keyed(&order, keys.as_deref(), projection, grouping, solo_heads);
    View {
        rows: Arc::new(rows),
        groups,
        order,
        collapsible,
        repeats,
    }
}

/// Lays each track out once per key, then sorts by key so every group is one run. The sort is
/// stable, so inside a group the tracks keep the order they came in.
pub fn spread(
    order: &[u32],
    projection: &Projection,
    items: &ItemKeys,
) -> (Vec<u32>, Vec<u64>, bool) {
    let mut pairs: Vec<(u64, u32)> = Vec::with_capacity(order.len());
    let mut keys = Vec::new();
    let mut repeats = false;
    for &row in order {
        keys.clear();
        items(projection, row, &mut keys);
        repeats |= keys.len() > 1;
        pairs.extend(keys.iter().map(|&key| (key, row)));
    }

    pairs.par_sort_by_key(|&(key, _)| key);
    let (keys, order) = pairs.into_iter().unzip();
    (order, keys, repeats)
}

pub fn group_rows(
    order: &[u32],
    projection: &Projection,
    grouping: &Grouping,
    solo_heads: bool,
) -> (Vec<Row>, Vec<Group>) {
    group_rows_keyed(order, None, projection, grouping, solo_heads)
}

/// `keys`, when given, holds each position's group key, for an order where a track repeats.
fn group_rows_keyed(
    order: &[u32],
    keys: Option<&[u64]>,
    projection: &Projection,
    grouping: &Grouping,
    solo_heads: bool,
) -> (Vec<Row>, Vec<Group>) {
    let mut rows = Vec::with_capacity(order.len() + order.len() / 8);
    let mut groups: Vec<Group> = Vec::new();
    let key = |at: usize| -> u64 {
        match keys {
            Some(keys) => keys[at],
            None => (grouping.key)(projection, order[at]),
        }
    };
    let mut i = 0;
    while i < order.len() {
        let mut j = i + 1;
        while j < order.len() && key(j) == key(i) {
            j += 1;
        }
        let members = i..j;
        let run = &order[i..j];
        i = j;

        if run.len() == 1 && !solo_heads {
            rows.push(Row::Track(run[0]));
            continue;
        }

        let g = groups.len() as u32;
        let run_key = key(members.start);
        let collapsed = grouping
            .collapse
            .is_some_and(|collapse| collapse.collapsed(run_key));
        groups.push(Group {
            first: run[0],
            tracks: 0,
            key: run_key,
            collapsed,
            members,
            total_ms: 0,
            codec: Some(projection.codec[run[0] as usize]),
            min_kbps: 0,
            max_kbps: 0,
            bit_depth: Some(projection.bit_depth[run[0] as usize]),
            sample_rate_hz: Some(projection.sample_rate_hz[run[0] as usize]),
            art: None,
        });
        for line in 0..grouping.head_rows {
            rows.push(Row::Head(g, line));
        }
        let disc = |row: u32| projection.disc_no[row as usize];
        let multi_disc = !collapsed
            && grouping.discs
            && run.iter().any(|&row| disc(row) != disc(run[0]))
            && run.windows(2).all(|pair| disc(pair[0]) <= disc(pair[1]));
        let mut last_disc = None;
        for &row in run {
            if multi_disc && disc(row) > 0 && last_disc != Some(disc(row)) {
                rows.push(Row::Disc(disc(row)));
                last_disc = Some(disc(row));
            }
            let group = groups.last_mut().unwrap();
            group.tracks += 1;
            group.total_ms += projection.duration_ms[row as usize] as u64;
            if group.codec != Some(projection.codec[row as usize]) {
                group.codec = None;
            }
            if group.bit_depth != Some(projection.bit_depth[row as usize]) {
                group.bit_depth = None;
            }
            if group.sample_rate_hz != Some(projection.sample_rate_hz[row as usize]) {
                group.sample_rate_hz = None;
            }
            let kbps = projection.bitrate_kbps[row as usize];
            if kbps > 0 {
                group.min_kbps = if group.min_kbps == 0 {
                    kbps
                } else {
                    group.min_kbps.min(kbps)
                };
                group.max_kbps = group.max_kbps.max(kbps);
            }
            if !collapsed {
                rows.push(Row::Track(row));
            }
        }
    }
    (rows, groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TrackRow, store};

    #[allow(clippy::too_many_arguments)]
    fn track(
        path: &str,
        album_artist: &str,
        album: &str,
        disc_no: u16,
        track_no: u16,
        duration_ms: u32,
        codec: &str,
        bitrate_kbps: u16,
        sample_rate_hz: u32,
        bit_depth: u8,
    ) -> TrackRow {
        TrackRow {
            remote_url: String::new(),
            remote_live: false,
            title_sort: String::new(),
            artist_sort: String::new(),
            album_artist_sort: String::new(),
            album_sort: String::new(),
            sub: 0,
            cue: None,
            path: path.into(),
            title: path.into(),
            artist: album_artist.into(),
            album_artist: album_artist.into(),
            album: album.into(),
            genre: String::new(),
            comment: String::new(),
            composer: String::new(),
            recording_id: String::new(),
            isrc: String::new(),
            month: 0,
            day: 0,
            year: 0,
            disc_no,
            track_no,
            duration_ms,
            codec: codec.into(),
            bitrate_kbps,
            sample_rate_hz,
            bit_depth,
            rating: 0,
            replay_gain: Default::default(),
            bpm: None,
            size: 0,
            mtime: 0,
        }
    }

    fn projection(rows: &[TrackRow]) -> Projection {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, rows).unwrap();
        Projection::load_serial(&conn, false).unwrap()
    }

    fn projection_with_a_station(rows: &[TrackRow]) -> Projection {
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, rows).unwrap();
        crate::stations::put(
            &mut conn,
            &[crate::stations::Station {
                url: "http://127.0.0.1:8768/stream".into(),
                name: "Noise FM - EDM Radio".into(),
                genre: "EDM".into(),
            }],
        )
        .unwrap();
        Projection::load_serial(&conn, false).unwrap()
    }

    fn by_album(projection: &Projection, row: u32) -> u64 {
        let i = row as usize;
        (projection.album_artist[i] as u64) << 32 | projection.album[i] as u64
    }

    fn grouping(head_rows: u8) -> Grouping<'static> {
        Grouping {
            head_rows,
            pre_sort: None,
            key: &by_album,
            discs: true,
            solo_heads: false,
            collapse: None,
            items: None,
        }
    }

    #[test]
    fn a_header_block_opens_every_run_and_the_stats_collapse() {
        let p = projection(&[
            track("/m/a1.flac", "A", "One", 1, 1, 1000, "flac", 900, 44100, 16),
            track("/m/a2.flac", "A", "One", 1, 2, 2000, "flac", 700, 44100, 16),
            track("/m/b1.mp3", "B", "Two", 0, 1, 3000, "mp3", 320, 48000, 0),
        ]);
        let order = p.sort_canonical();
        let (rows, groups) = group_rows(&order, &p, &grouping(2), true);

        assert_eq!(groups.len(), 2);
        assert_eq!(
            rows.iter().filter(|r| matches!(r, Row::Head(0, _))).count(),
            2
        );
        assert_eq!(
            rows.iter().filter(|r| matches!(r, Row::Track(_))).count(),
            3
        );

        let a = groups
            .iter()
            .find(|g| p.resolve(g.first).album == "One")
            .expect("the A group");
        assert_eq!(a.tracks, 2);
        assert_eq!(a.total_ms, 3000);
        assert_eq!(a.codec_name(&p), Some("flac"));
        assert_eq!((a.min_kbps, a.max_kbps), (700, 900));
        assert_eq!(a.bit_depth, Some(16));
        assert_eq!(a.sample_rate_hz, Some(44100));
    }

    #[test]
    fn a_mixed_run_drops_the_shape_it_cannot_name() {
        let p = projection(&[
            track("/m/1.flac", "A", "One", 1, 1, 0, "flac", 900, 44100, 16),
            track("/m/2.mp3", "A", "One", 1, 2, 0, "mp3", 320, 48000, 24),
        ]);
        let order = p.sort_canonical();
        let (_, groups) = group_rows(&order, &p, &grouping(1), true);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].codec_name(&p), None);
        assert_eq!(groups[0].bit_depth, None);
        assert_eq!(groups[0].sample_rate_hz, None);
    }

    #[test]
    fn an_unread_shape_agrees_with_itself() {
        let p = projection(&[
            track("/m/1.mp3", "A", "One", 0, 1, 0, "mp3", 320, 0, 0),
            track("/m/2.mp3", "A", "One", 0, 2, 0, "mp3", 320, 0, 0),
        ]);
        let order = p.sort_canonical();
        let (_, groups) = group_rows(&order, &p, &grouping(1), true);
        assert_eq!(groups[0].bit_depth, Some(0));
        assert_eq!(groups[0].sample_rate_hz, Some(0));
    }

    #[test]
    fn a_multi_disc_run_gets_a_divider_over_each_numbered_disc() {
        let p = projection(&[
            track("/m/1.flac", "A", "One", 1, 1, 0, "flac", 900, 44100, 16),
            track("/m/2.flac", "A", "One", 2, 1, 0, "flac", 900, 44100, 16),
        ]);
        let order = p.sort_canonical();
        let (rows, _) = group_rows(&order, &p, &grouping(1), true);
        let discs: Vec<u16> = rows
            .iter()
            .filter_map(|r| match r {
                Row::Disc(d) => Some(*d),
                _ => None,
            })
            .collect();
        assert_eq!(discs, vec![1, 2]);

        let flat = projection(&[
            track("/m/1.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/2.flac", "A", "One", 0, 2, 0, "flac", 900, 44100, 16),
        ]);
        let order = flat.sort_canonical();
        let (rows, _) = group_rows(&order, &flat, &grouping(1), true);
        assert!(!rows.iter().any(|r| matches!(r, Row::Disc(_))));

        let p = projection(&[
            track("/m/1.flac", "A", "One", 1, 1, 0, "flac", 900, 44100, 16),
            track("/m/2.flac", "A", "One", 2, 1, 0, "flac", 900, 44100, 16),
        ]);
        let order: Vec<u32> = p.sort_canonical().into_iter().rev().collect();
        let (rows, _) = group_rows(&order, &p, &grouping(1), true);
        assert!(!rows.iter().any(|r| matches!(r, Row::Disc(_))));
    }

    #[test]
    fn a_sorted_view_heads_its_runs_and_leaves_loners_bare() {
        let p = projection(&[
            track("/m/a.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/b.flac", "A", "One", 0, 2, 0, "flac", 900, 44100, 16),
            track("/m/c.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/d.flac", "B", "Two", 0, 2, 0, "flac", 900, 44100, 16),
            track("/m/e.flac", "C", "Three", 0, 1, 0, "flac", 900, 44100, 16),
        ]);
        let order = Arc::new(p.sort_canonical());
        let filter = FilterSet::default();
        let sorted = ViewSpec {
            query: "",
            filter: &filter,
            similar: None,
            sort: Some((SortKey::Title, false)),
            grouping: Some(grouping(1)),
        };
        let (rows, groups) = view_for(&p, order, &sorted);
        assert_eq!(groups.len(), 2);
        assert_eq!(
            groups.iter().map(|g| g.tracks).collect::<Vec<_>>(),
            vec![2, 2]
        );
        assert_eq!(rows.len(), 7);
        match rows.last() {
            Some(&Row::Track(r)) => assert_eq!(p.resolve(r).title, "/m/e.flac"),
            other => panic!("expected the bare loner last, got {other:?}"),
        }
    }

    #[test]
    fn a_sort_on_the_groups_own_field_heads_its_loners() {
        let p = projection(&[
            track("/m/a.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/b.flac", "A", "One", 0, 2, 0, "flac", 900, 44100, 16),
            track("/m/c.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/d.flac", "C", "Three", 0, 1, 0, "flac", 900, 44100, 16),
        ]);
        let order = Arc::new(p.sort_canonical());
        let filter = FilterSet::default();
        let by_artist = |projection: &Projection, row: u32| GroupKind::Artist.key(projection, row);
        let sort = SortKey::Artist;
        assert!(GroupKind::Artist.sorted_by(sort));
        let spec = ViewSpec {
            query: "",
            filter: &filter,
            similar: None,
            sort: Some((sort, false)),
            grouping: Some(Grouping {
                key: &by_artist,
                solo_heads: GroupKind::Artist.sorted_by(sort),
                ..grouping(1)
            }),
        };

        let (rows, groups) = view_for(&p, order, &spec);
        assert_eq!(
            groups.iter().map(|g| g.tracks).collect::<Vec<_>>(),
            vec![2, 1, 1]
        );
        assert_eq!(rows.len(), 7);
        assert!(matches!(rows[3], Row::Head(1, 0)));
        assert!(matches!(rows[5], Row::Head(2, 0)));

        assert!(!GroupKind::Artist.sorted_by(SortKey::Title));
        assert!(!GroupKind::Album.sorted_by(SortKey::Year));
        assert!(GroupKind::Album.sorted_by(SortKey::AlbumSort));
        assert!(GroupKind::Year.sorted_by(SortKey::Year));
        assert!(!GroupKind::Genre.sorted_by(SortKey::Artist));
    }

    #[test]
    fn a_searched_view_groups_only_when_requested() {
        let p = projection(&[
            track("/m/one.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/two.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16),
        ]);
        let order = Arc::new(p.sort_canonical());
        let filter = FilterSet::default();
        let grouped = ViewSpec {
            query: "",
            filter: &filter,
            similar: None,
            sort: None,
            grouping: Some(grouping(1)),
        };
        let (rows, groups) = view_for(&p, order.clone(), &grouped);
        assert_eq!(groups.len(), 2);
        assert_eq!(rows.len(), 4);

        let searched = ViewSpec {
            query: "one",
            filter: &filter,
            similar: None,
            sort: None,
            grouping: Some(grouping(1)),
        };
        let (rows, groups) = view_for(&p, order.clone(), &searched);
        assert_eq!(groups.len(), 1);
        assert_eq!(rows.len(), 2);
        assert!(matches!(rows[0], Row::Head(0, 0)));
        assert!(matches!(rows[1], Row::Track(_)));

        let flat = ViewSpec {
            grouping: None,
            ..searched
        };
        let (rows, groups) = view_for(&p, order, &flat);
        assert!(groups.is_empty());
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn a_sorted_search_keeps_a_singleton_header() {
        let p = projection(&[
            track("/m/a.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/b.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16),
        ]);
        let order = Arc::new(p.sort_canonical());
        let filter = FilterSet::default();
        let spec = ViewSpec {
            query: "a.flac",
            filter: &filter,
            similar: None,
            sort: Some((SortKey::Title, false)),
            grouping: Some(grouping(1)),
        };
        let (rows, groups) = view_for(&p, order, &spec);
        assert_eq!(groups.len(), 1);
        assert_eq!(rows.len(), 2);
        assert!(matches!(rows[0], Row::Head(0, 0)));
        assert!(matches!(rows[1], Row::Track(_)));
    }

    #[test]
    fn unscored_tracks_sink_under_the_similarity_sort() {
        let p = projection(&[
            track("/m/1.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/2.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/3.flac", "C", "Three", 0, 1, 0, "flac", 900, 44100, 16),
        ]);
        let order = Arc::new(p.sort_canonical());
        let filter = FilterSet::default();
        let scores: HashMap<i64, f32> =
            [(p.db_id[0], 0.2), (p.db_id[2], 0.9)].into_iter().collect();
        let spec = ViewSpec {
            query: "",
            filter: &filter,
            similar: Some((&scores, true)),
            sort: Some((SortKey::Title, false)),
            grouping: Some(grouping(1)),
        };
        let (rows, groups) = view_for(&p, order, &spec);
        assert!(groups.is_empty());
        let ids: Vec<i64> = rows
            .iter()
            .map(|r| match r {
                Row::Track(row) => p.db_id[*row as usize],
                other => panic!("expected a track row, got {other:?}"),
            })
            .collect();
        assert_eq!(ids, vec![p.db_id[2], p.db_id[0], p.db_id[1]]);
    }

    #[test]
    fn a_collapsed_run_keeps_its_header_and_drops_its_rows() {
        let p = projection(&[
            track("/m/a1.flac", "A", "One", 1, 1, 1000, "flac", 900, 44100, 16),
            track("/m/a2.flac", "A", "One", 2, 1, 2000, "flac", 700, 44100, 16),
            track("/m/b1.flac", "B", "Two", 0, 1, 3000, "flac", 900, 44100, 16),
        ]);
        let order = p.sort_canonical();
        let mut state = CollapseState::default();
        state.flip(GroupName::Album("A".into(), "One".into()));
        let keys = state.keys(GroupKind::Album, &p);
        let spec = Grouping {
            collapse: Some(&keys),
            ..grouping(2)
        };
        let (rows, groups) = group_rows(&order, &p, &spec, true);

        let b = order[2];
        assert_eq!(
            rows,
            vec![
                Row::Head(0, 0),
                Row::Head(0, 1),
                Row::Head(1, 0),
                Row::Head(1, 1),
                Row::Track(b),
            ],
            "the folded album keeps its block and loses its discs and tracks"
        );

        assert!(groups[0].collapsed);
        assert_eq!(groups[0].members, 0..2);
        assert_eq!(groups[0].tracks, 2);
        assert_eq!(groups[0].total_ms, 3000);
        assert_eq!((groups[0].min_kbps, groups[0].max_kbps), (700, 900));

        assert!(!groups[1].collapsed);
        assert_eq!(groups[1].members, 2..3);
        assert_eq!(&order[groups[1].members.clone()], &[b]);
    }

    #[test]
    fn collapse_all_folds_everything_but_the_exceptions() {
        let p = projection(&[
            track("/m/a.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/b.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16),
        ]);
        let order = p.sort_canonical();
        let mut state = CollapseState {
            all: true,
            except: Vec::new(),
        };
        state.flip(GroupName::Album("B".into(), "Two".into()));
        let keys = state.keys(GroupKind::Album, &p);
        let spec = Grouping {
            collapse: Some(&keys),
            ..grouping(1)
        };
        let (rows, groups) = group_rows(&order, &p, &spec, true);

        assert_eq!(
            rows,
            vec![Row::Head(0, 0), Row::Head(1, 0), Row::Track(order[1])]
        );
        assert!(groups[0].collapsed);
        assert!(!groups[1].collapsed);

        state.flip(GroupName::Album("B".into(), "Two".into()));
        assert!(state.except.is_empty());
        assert!(!state.is_default());
    }

    #[test]
    fn saved_names_map_back_onto_this_builds_keys() {
        let mut a = track("/m/a.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16);
        a.genre = "Jazz".into();
        a.year = 1999;
        a.composer = "Bach".into();
        let mut b = track("/m/b.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16);
        b.genre = "Rock".into();
        b.year = 2001;
        b.composer = "Telemann".into();
        let p = projection(&[a, b]);
        assert!(GroupKind::Composer.sorted_by(SortKey::Composer));

        for kind in [
            GroupKind::Album,
            GroupKind::Artist,
            GroupKind::Genre,
            GroupKind::Year,
            GroupKind::Composer,
        ] {
            for row in 0..p.len() as u32 {
                let mut state = CollapseState::default();
                state.flip(kind.name(&p, row));
                let keys = state.keys(kind, &p);
                assert_eq!(
                    keys.except,
                    HashSet::from([kind.key(&p, row)]),
                    "{kind:?} row {row}"
                );
            }
        }

        let state = CollapseState {
            all: false,
            except: vec![
                GroupName::Album("A".into(), "Gone".into()),
                GroupName::Album("A".into(), "One".into()),
                GroupName::Name("Gone".into()),
            ],
        };
        let one = (0..p.len() as u32)
            .find(|&r| p.resolve(r).album == "One")
            .unwrap();
        assert_eq!(
            state.keys(GroupKind::Album, &p).except,
            HashSet::from([GroupKind::Album.key(&p, one)])
        );
        assert!(state.keys(GroupKind::Artist, &p).except.is_empty());
        assert!(state.keys(GroupKind::Year, &p).except.is_empty());
    }

    #[test]
    fn a_folding_projection_matches_names_case_blind() {
        let air = track(
            "/m/a.flac",
            "Air",
            "Moon Safari",
            0,
            1,
            0,
            "flac",
            900,
            44100,
            16,
        );
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[air]).unwrap();
        let p = Projection::load_serial(&conn, true).unwrap();

        let state = CollapseState {
            all: false,
            except: vec![GroupName::Album("AIR".into(), "moon safari".into())],
        };
        assert_eq!(
            state.keys(GroupKind::Album, &p).except,
            HashSet::from([GroupKind::Album.key(&p, 0)])
        );
    }

    #[test]
    fn group_names_save_as_plain_json() {
        let state = CollapseState {
            all: false,
            except: vec![
                GroupName::Album("A".into(), "One".into()),
                GroupName::Name("Jazz".into()),
            ],
        };
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "all": false, "except": [["A", "One"], "Jazz"] })
        );
        let back: CollapseState = serde_json::from_value(json).unwrap();
        assert_eq!(back, state);
        let empty: CollapseState = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(empty.is_default());
    }

    #[test]
    fn only_the_canonical_order_collapses() {
        let p = projection(&[
            track("/m/a1.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/a2.flac", "A", "One", 0, 2, 0, "flac", 900, 44100, 16),
            track("/m/b1.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16),
        ]);
        let order = Arc::new(p.sort_canonical());
        let filter = FilterSet::default();
        let keys = CollapseKeys {
            all: true,
            except: HashSet::new(),
        };
        let spec = |query: &'static str, sort: Option<(SortKey, bool)>| ViewSpec {
            query,
            filter: &filter,
            similar: None,
            sort,
            grouping: Some(Grouping {
                collapse: Some(&keys),
                ..grouping(1)
            }),
        };

        let view = view_with_order(&p, order.clone(), &spec("", None));
        assert!(view.collapsible);
        assert_eq!(view.rows.len(), 2, "two folded headers");
        assert_eq!(view.order.len(), 3, "the order keeps every track");
        assert!(view.groups.iter().all(|g| g.collapsed));

        for (query, sort) in [("a", None), ("", Some((SortKey::Title, false)))] {
            let view = view_with_order(&p, order.clone(), &spec(query, sort));
            assert!(!view.collapsible, "{query:?} {sort:?}");
            assert!(view.groups.iter().all(|g| !g.collapsed));
            assert_eq!(
                view.rows
                    .iter()
                    .filter(|r| matches!(r, Row::Track(_)))
                    .count(),
                view.order.len()
            );
        }
    }

    #[test]
    fn a_station_never_reaches_the_track_list() {
        let p = projection_with_a_station(&[
            track("/m/a1.flac", "A", "One", 1, 1, 1000, "flac", 900, 44100, 16),
            track("/m/a2.flac", "A", "One", 1, 2, 2000, "flac", 700, 44100, 16),
        ]);
        assert_eq!(p.len(), 3, "the station is in the projection");

        let empty = FilterSet::default();
        let spec = |query: &'static str| ViewSpec {
            query,
            filter: &empty,
            similar: None,
            sort: None,
            grouping: None,
        };
        let order = Arc::new(p.sort_canonical());
        let (rows, _) = view_for(&p, order.clone(), &spec(""));
        assert_eq!(rows.len(), 2);

        let (rows, groups) = view_for(
            &p,
            order,
            &ViewSpec {
                grouping: Some(grouping(1)),
                ..spec("")
            },
        );
        assert_eq!(groups.len(), 1, "one album, no Unknown beside it");
        assert_eq!(
            rows.iter().filter(|r| matches!(r, Row::Track(_))).count(),
            2
        );

        let (rows, _) = view_for(&p, Arc::new(p.sort_canonical()), &spec("noise"));
        assert!(rows.is_empty());
    }

    /// faed239d's view building, copied verbatim, so the four one-place groupings can be held
    /// to it byte for byte.
    mod before {
        use std::sync::Arc;

        use rayon::prelude::*;

        use crate::projection::Projection;
        use crate::view::{Group, Grouping, PAR_CHUNK, Row, ViewSpec};

        #[derive(Debug)]
        pub(super) struct Before {
            pub rows: Arc<Vec<Row>>,
            pub groups: Vec<Group>,
            pub order: Arc<Vec<u32>>,
            pub collapsible: bool,
        }

        pub(super) fn view_with_order(
            projection: &Projection,
            order: Arc<Vec<u32>>,
            spec: &ViewSpec,
        ) -> Before {
            let base = if spec.query.is_empty() {
                order
            } else {
                Arc::new(projection.search(spec.query))
            };

            let base = match projection.filter_mask(spec.filter) {
                Some(mask) => Arc::new(
                    base.par_iter()
                        .with_min_len(PAR_CHUNK)
                        .copied()
                        .filter(|&row| mask[row as usize])
                        .collect(),
                ),
                None => base,
            };

            if let Some((scores, desc)) = spec.similar {
                let mut rows: Vec<u32> = base.iter().copied().collect();
                rows.sort_by(|a, b| {
                    let (a, b) = (
                        scores.get(&projection.db_id[*a as usize]),
                        scores.get(&projection.db_id[*b as usize]),
                    );
                    match (a, b) {
                        (Some(a), Some(b)) => {
                            if desc {
                                b.total_cmp(a)
                            } else {
                                a.total_cmp(b)
                            }
                        }
                        (Some(_), None) => std::cmp::Ordering::Less,
                        (None, Some(_)) => std::cmp::Ordering::Greater,
                        (None, None) => std::cmp::Ordering::Equal,
                    }
                });
                return flat(Arc::new(rows));
            }
            match spec.sort {
                Some((key, desc)) => {
                    let sorted = Arc::new(projection.sort_view(&base, key, desc));
                    match &spec.grouping {
                        Some(grouping) => {
                            let solo_heads = grouping.solo_heads || !spec.query.is_empty();
                            let grouping = Grouping {
                                collapse: None,
                                ..*grouping
                            };
                            let (rows, groups) =
                                group_rows(&sorted, projection, &grouping, solo_heads);
                            Before {
                                rows: Arc::new(rows),
                                groups,
                                order: sorted,
                                collapsible: false,
                            }
                        }
                        _ => flat(sorted),
                    }
                }
                None => match &spec.grouping {
                    Some(grouping) => {
                        let base = match grouping.pre_sort {
                            Some(key) => Arc::new(projection.sort_view(&base, key, false)),
                            None => base,
                        };

                        let collapsible = spec.query.is_empty();
                        let grouping = Grouping {
                            collapse: grouping.collapse.filter(|_| collapsible),
                            ..*grouping
                        };
                        let (rows, groups) = group_rows(&base, projection, &grouping, true);
                        Before {
                            rows: Arc::new(rows),
                            groups,
                            order: base,
                            collapsible,
                        }
                    }
                    _ => flat(base),
                },
            }
        }

        fn flat(order: Arc<Vec<u32>>) -> Before {
            Before {
                rows: Arc::new(
                    order
                        .par_iter()
                        .with_min_len(PAR_CHUNK)
                        .copied()
                        .map(Row::Track)
                        .collect(),
                ),
                groups: Vec::new(),
                order,
                collapsible: false,
            }
        }

        fn group_rows(
            order: &[u32],
            projection: &Projection,
            grouping: &Grouping,
            solo_heads: bool,
        ) -> (Vec<Row>, Vec<Group>) {
            let mut rows = Vec::with_capacity(order.len() + order.len() / 8);
            let mut groups: Vec<Group> = Vec::new();
            let key = |row: u32| -> u64 { (grouping.key)(projection, row) };
            let mut i = 0;
            while i < order.len() {
                let mut j = i + 1;
                while j < order.len() && key(order[j]) == key(order[i]) {
                    j += 1;
                }
                let members = i..j;
                let run = &order[i..j];
                i = j;

                if run.len() == 1 && !solo_heads {
                    rows.push(Row::Track(run[0]));
                    continue;
                }

                let g = groups.len() as u32;
                let run_key = key(run[0]);
                let collapsed = grouping
                    .collapse
                    .is_some_and(|collapse| collapse.collapsed(run_key));
                groups.push(Group {
                    first: run[0],
                    tracks: 0,
                    key: run_key,
                    collapsed,
                    members,
                    total_ms: 0,
                    codec: Some(projection.codec[run[0] as usize]),
                    min_kbps: 0,
                    max_kbps: 0,
                    bit_depth: Some(projection.bit_depth[run[0] as usize]),
                    sample_rate_hz: Some(projection.sample_rate_hz[run[0] as usize]),
                    art: None,
                });
                for line in 0..grouping.head_rows {
                    rows.push(Row::Head(g, line));
                }
                let disc = |row: u32| projection.disc_no[row as usize];
                let multi_disc = !collapsed
                    && grouping.discs
                    && run.iter().any(|&row| disc(row) != disc(run[0]))
                    && run.windows(2).all(|pair| disc(pair[0]) <= disc(pair[1]));
                let mut last_disc = None;
                for &row in run {
                    if multi_disc && disc(row) > 0 && last_disc != Some(disc(row)) {
                        rows.push(Row::Disc(disc(row)));
                        last_disc = Some(disc(row));
                    }
                    let group = groups.last_mut().unwrap();
                    group.tracks += 1;
                    group.total_ms += projection.duration_ms[row as usize] as u64;
                    if group.codec != Some(projection.codec[row as usize]) {
                        group.codec = None;
                    }
                    if group.bit_depth != Some(projection.bit_depth[row as usize]) {
                        group.bit_depth = None;
                    }
                    if group.sample_rate_hz != Some(projection.sample_rate_hz[row as usize]) {
                        group.sample_rate_hz = None;
                    }
                    let kbps = projection.bitrate_kbps[row as usize];
                    if kbps > 0 {
                        group.min_kbps = if group.min_kbps == 0 {
                            kbps
                        } else {
                            group.min_kbps.min(kbps)
                        };
                        group.max_kbps = group.max_kbps.max(kbps);
                    }
                    if !collapsed {
                        rows.push(Row::Track(row));
                    }
                }
            }
            (rows, groups)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn shaped(
        path: &str,
        album_artist: &str,
        album: &str,
        title: &str,
        genre: &str,
        year: u16,
        composer: &str,
        track_no: u16,
    ) -> TrackRow {
        TrackRow {
            title: title.into(),
            genre: genre.into(),
            year,
            composer: composer.into(),
            ..track(
                path,
                album_artist,
                album,
                1,
                track_no,
                1000,
                "flac",
                900,
                44100,
                16,
            )
        }
    }

    fn mixed() -> Projection {
        projection(&[
            shaped(
                "/m/1.flac",
                "Ann",
                "One",
                "Hymn",
                "Rock; Pop",
                1990,
                "Alpha; Beta",
                1,
            ),
            shaped("/m/2.flac", "Ann", "One", "Aria", "Rock", 1990, "Beta", 2),
            shaped("/m/3.flac", "Bo", "Two", "Song", "", 2001, "", 1),
            shaped(
                "/m/4.flac",
                "Bo",
                "Two",
                "Etude",
                "Pop",
                2001,
                "Gamma; Alpha",
                2,
            ),
            shaped(
                "/m/5.flac",
                "Cy",
                "Three",
                "Ode",
                "Rock; Pop",
                0,
                "Alpha",
                1,
            ),
        ])
    }

    #[test]
    fn the_four_one_place_groupings_lay_out_as_they_did_before_items() {
        let p = mixed();
        let order = Arc::new(p.sort_canonical());
        let filter = FilterSet::default();
        let cases: [(&str, Option<(SortKey, bool)>); 5] = [
            ("", None),
            ("one", None),
            ("", Some((SortKey::Title, true))),
            ("", Some((SortKey::Artist, false))),
            ("o", Some((SortKey::Year, false))),
        ];

        for kind in [
            GroupKind::Album,
            GroupKind::Artist,
            GroupKind::Genre,
            GroupKind::Year,
        ] {
            let key = move |projection: &Projection, row: u32| kind.key(projection, row);
            let mut state = CollapseState {
                all: true,
                except: Vec::new(),
            };
            state.flip(kind.name(&p, order[0]));
            let collapse = state.keys(kind, &p);

            for folded in [None, Some(&collapse)] {
                for (query, sort) in cases {
                    let pre_sort = match (kind, query.is_empty()) {
                        (GroupKind::Genre, _) => Some(SortKey::Genre),
                        (GroupKind::Year, _) => Some(SortKey::Year),
                        (_, true) => None,
                        (_, false) => Some(SortKey::AlbumArtist),
                    };
                    let spec = ViewSpec {
                        query,
                        filter: &filter,
                        similar: None,
                        sort,
                        grouping: Some(Grouping {
                            head_rows: 2,
                            pre_sort,
                            key: &key,
                            discs: kind == GroupKind::Album,
                            solo_heads: sort.is_some_and(|(sort, _)| kind.sorted_by(sort)),
                            collapse: folded,
                            items: None,
                        }),
                    };

                    let now = view_with_order(&p, order.clone(), &spec);
                    let then = before::view_with_order(&p, order.clone(), &spec);
                    let case = format!("{kind:?} {query:?} {sort:?} folded {}", folded.is_some());
                    assert!(!now.repeats, "{case}");
                    assert_eq!(now.rows, then.rows, "{case}");
                    assert_eq!(now.order, then.order, "{case}");
                    assert_eq!(now.collapsible, then.collapsible, "{case}");
                    assert_eq!(
                        format!("{:?}", now.groups),
                        format!("{:?}", then.groups),
                        "{case}"
                    );
                }
            }
        }
    }

    /// Splits the composer the way the scanner joins it and keys each name by its place in
    /// `names`, standing in for the real item table.
    fn by_composer<'n>(names: &'n [&'n str]) -> impl Fn(&Projection, u32, &mut Vec<u64>) + 'n {
        move |projection: &Projection, row: u32, out: &mut Vec<u64>| {
            let s = projection.composer(row as usize);
            out.extend(
                crate::projection::composer_items(s)
                    .filter_map(|item| names.iter().position(|name| *name == item))
                    .map(|at| at as u64),
            );
            if out.is_empty() {
                out.push(0);
            }
        }
    }

    const NAMES: [&str; 4] = ["", "Alpha", "Beta", "Gamma"];

    fn spread_spec<'a>(
        filter: &'a FilterSet,
        key: &'a dyn Fn(&Projection, u32) -> u64,
        items: &'a ItemKeys,
        sort: Option<(SortKey, bool)>,
    ) -> ViewSpec<'a> {
        ViewSpec {
            query: "",
            filter,
            similar: None,
            sort,
            grouping: Some(Grouping {
                head_rows: 1,
                pre_sort: None,
                key,
                discs: false,
                solo_heads: true,
                collapse: None,
                items: Some(items),
            }),
        }
    }

    fn titles(p: &Projection, rows: &[u32]) -> Vec<String> {
        rows.iter()
            .map(|&row| p.resolve(row).title.to_string())
            .collect()
    }

    #[test]
    fn a_track_with_two_composers_sits_in_both_groups() {
        let p = mixed();
        let order = Arc::new(p.sort_canonical());
        let filter = FilterSet::default();
        let items = by_composer(&NAMES);
        let unused = |_: &Projection, _: u32| 0;

        let view = view_with_order(&p, order, &spread_spec(&filter, &unused, &items, None));

        assert!(view.repeats);
        assert_eq!(
            view.groups.iter().map(|g| g.key).collect::<Vec<_>>(),
            [0, 1, 2, 3],
            "Unknown first, then the names in order"
        );
        let members: Vec<Vec<String>> = view
            .groups
            .iter()
            .map(|g| titles(&p, &view.order[g.members.clone()]))
            .collect();
        assert_eq!(
            members,
            [
                vec!["Song"],
                vec!["Hymn", "Etude", "Ode"],
                vec!["Hymn", "Aria"],
                vec!["Etude"],
            ],
            "each group keeps the library order"
        );
        assert_eq!(
            view.groups.iter().map(|g| g.tracks).collect::<Vec<_>>(),
            [1, 3, 2, 1],
            "a header counts its own rows"
        );
        assert_eq!(
            view.groups.iter().map(|g| g.total_ms).collect::<Vec<_>>(),
            [1000, 3000, 2000, 1000]
        );
        let shown = view
            .rows
            .iter()
            .filter(|r| matches!(r, Row::Track(_)))
            .count();
        assert_eq!(shown, 7, "five tracks, two of them twice");
    }

    #[test]
    fn a_column_sort_keeps_each_group_one_run() {
        let p = mixed();
        let order = Arc::new(p.sort_canonical());
        let filter = FilterSet::default();
        let items = by_composer(&NAMES);
        let unused = |_: &Projection, _: u32| 0;
        let sort = Some((SortKey::Title, true));

        let view = view_with_order(&p, order, &spread_spec(&filter, &unused, &items, sort));

        assert_eq!(
            view.groups.iter().map(|g| g.key).collect::<Vec<_>>(),
            [0, 1, 2, 3],
            "no name splits into two runs"
        );
        let alpha = &view.groups[1];
        assert_eq!(
            titles(&p, &view.order[alpha.members.clone()]),
            ["Ode", "Hymn", "Etude"],
            "inside a group the column sort holds"
        );
    }

    #[test]
    fn spread_drops_a_track_that_names_no_group() {
        let p = mixed();
        let order = p.sort_canonical();
        let only_beta = |projection: &Projection, row: u32, out: &mut Vec<u64>| {
            if projection.composer(row as usize).contains("Beta") {
                out.push(2);
            }
        };

        let (rows, keys, repeats) = spread(&order, &p, &only_beta);

        assert_eq!(titles(&p, &rows), ["Hymn", "Aria"]);
        assert_eq!(keys, [2, 2]);
        assert!(!repeats);
    }

    /// Run with `--release -- --ignored --nocapture`. One track in four has two composers.
    #[test]
    #[ignore]
    fn composer_grouping_cost_against_genre_at_50k() {
        const TRACKS: usize = 50_000;
        let rows: Vec<TrackRow> = (0..TRACKS)
            .map(|i| {
                let composer = if i % 4 == 0 {
                    format!("Composer {}; Composer {}", i % 1999, (i * 7) % 1999)
                } else {
                    format!("Composer {}", i % 1999)
                };
                shaped(
                    &format!("/m/{i}.flac"),
                    &format!("Artist {}", i % 3001),
                    &format!("Album {}", i % 5003),
                    &format!("Title {i}"),
                    &format!("Genre {}", i % 211),
                    1950 + (i % 70) as u16,
                    &composer,
                    (i % 20) as u16 + 1,
                )
            })
            .collect();
        let p = projection(&rows);
        let order = Arc::new(p.sort_canonical());
        let filter = FilterSet::default();

        let started = std::time::Instant::now();
        let names = p.composer_names();
        let table_ms = started.elapsed().as_secs_f64() * 1e3;
        println!(
            "item table: {} names, {} composer strings, {:.1} ms to build, {} KiB",
            names.names.len(),
            names.of.len(),
            table_ms,
            names.heap_bytes() / 1024
        );

        let median = |kind: GroupKind, pre_sort: Option<SortKey>| -> (f64, usize) {
            let key = move |projection: &Projection, row: u32| kind.key(projection, row);
            let items = kind.items("", &filter);
            let spec = ViewSpec {
                query: "",
                filter: &filter,
                similar: None,
                sort: None,
                grouping: Some(Grouping {
                    head_rows: 2,
                    pre_sort,
                    key: &key,
                    discs: false,
                    solo_heads: false,
                    collapse: None,
                    items: items.as_deref(),
                }),
            };

            let mut times = Vec::new();
            let mut rows = 0;
            for _ in 0..21 {
                let started = std::time::Instant::now();
                let view = view_with_order(&p, order.clone(), &spec);
                times.push(started.elapsed().as_secs_f64() * 1e3);
                rows = view.rows.len();
            }
            times.sort_by(f64::total_cmp);
            (times[times.len() / 2], rows)
        };

        let (genre, genre_rows) = median(GroupKind::Genre, Some(SortKey::Genre));
        let (composer, composer_rows) = median(GroupKind::Composer, None);
        println!("genre:    {genre:.2} ms median of 21, {genre_rows} rows");
        println!("composer: {composer:.2} ms median of 21, {composer_rows} rows");
        println!("composer / genre: {:.2}x", composer / genre);
    }
}
