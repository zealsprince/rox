use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::order::{Cut, Kind, Order, Run, Units};
use crate::projection::{
    ComposerNames, FilterField, FilterSet, Projection, QueryField, SymTable, TermMode,
};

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

/// Headings over a list of tracks: the units they gather into, and the order of those.
#[derive(Clone, Copy)]
pub struct Grouping<'a> {
    pub units: &'a Units,
    pub order: &'a Order,
    pub head_rows: u8,
    pub collapse: Option<&'a CollapseKeys>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum GroupName {
    Album(String, String),
    Name(String),
}

/// What a heading of `kind` is called, from the key its group has.
pub fn group_name(kind: Kind, projection: &Projection, key: u64) -> GroupName {
    let named = |table: &SymTable, sym: u64| table.strings[sym as usize].clone();

    match kind {
        Kind::Album => GroupName::Album(
            named(&projection.album_artists, key >> 32),
            named(&projection.albums, key as u32 as u64),
        ),

        Kind::Artist => GroupName::Name(named(&projection.album_artists, key)),

        Kind::Genre => GroupName::Name(named(&projection.genres, key)),

        Kind::Year | Kind::OriginalYear => GroupName::Name(key.to_string()),

        Kind::Composer | crate::text_kinds!() => {
            let names = split_names(projection, kind).map_or(&[][..], |names| &names.names);

            GroupName::Name(names.get(key as usize).cloned().unwrap_or_default())
        }

        Kind::Track | Kind::Extra(_) => GroupName::Name(String::new()),
    }
}

/// The single values a kind's joined ones split into: composers, or a shown text tag's.
fn split_names(projection: &Projection, kind: Kind) -> Option<&ComposerNames> {
    match kind {
        Kind::Composer => Some(projection.composer_names()),
        kind => kind.text().map(|tag| projection.text_names(tag)),
    }
}

/// What a row holds under a kind that splits its values, as a symbol of that kind's table.
fn split_sym(projection: &Projection, kind: Kind, row: usize) -> u32 {
    match kind.text() {
        Some(tag) => projection.text_sym(tag, row),
        None => projection.composer_sym(row),
    }
}

/// Which single values of `kind` a search or a filter singles out, as a test on a value's
/// place among the names. `None` when neither names one.
fn split_picks(
    projection: &Projection,
    kind: Kind,
    query: &str,
    filter: &FilterSet,
) -> Option<Vec<bool>> {
    let (query_field, filter_field) = match kind.text() {
        Some(tag) => (QueryField::Text(tag), FilterField::of_text(tag)?),
        None => (QueryField::Composer, FilterField::Composer),
    };
    let wanted = wanted_names(projection, query_field, filter_field, query, filter)?;

    Some(
        split_names(projection, kind)?
            .names
            .iter()
            .map(|name| wanted(name))
            .collect(),
    )
}

/// As `split_picks` for a cut by artist: the keys of the units it singles out.
fn artist_picks(
    projection: &Projection,
    units: &Units,
    names: &SymTable,
    query: &str,
    filter: &FilterSet,
) -> Option<HashSet<u64>> {
    let (query_field, filter_field) = match units.cut() {
        Cut::TrackArtist => (QueryField::Artist, FilterField::Artist),
        _ => (QueryField::AlbumArtist, FilterField::AlbumArtist),
    };
    let wanted = wanted_names(projection, query_field, filter_field, query, filter)?;

    Some(
        (0..names.strings.len() as u32)
            .filter(|&sym| !names.is_joined(sym) && wanted(&names.strings[sym as usize]))
            .map(|sym| units.artist_key(sym))
            .collect(),
    )
}

/// The test on a single name a search or a filter on these fields makes, `None` when neither
/// names one.
fn wanted_names<'a>(
    projection: &Projection,
    query_field: QueryField,
    filter_field: FilterField,
    query: &str,
    filter: &'a FilterSet,
) -> Option<impl Fn(&str) -> bool + 'a> {
    let pins: Vec<String> = crate::projection::parse_query(query)
        .into_iter()
        .filter(|term| term.field == Some(query_field) && term.mode == TermMode::Match)
        .map(|term| term.needle)
        .collect();
    let picks: Vec<&String> = filter
        .fields
        .iter()
        .filter(|(field, _)| *field == filter_field)
        .flat_map(|(_, values)| values.iter())
        .collect();
    if pins.is_empty() && picks.is_empty() {
        return None;
    }

    let fold = projection.fold;
    Some(move |name: &str| {
        let pinned = pins.is_empty() || {
            let folded = crate::fold::fold(name);
            pins.iter().any(|pin| folded.contains(pin.as_str()))
        };
        let picked = picks.is_empty() || picks.iter().any(|pick| crate::value_eq(name, pick, fold));

        pinned && picked
    })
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

    pub fn keys(&self, kind: Kind, projection: &Projection) -> CollapseKeys {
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
            Kind::Track | Kind::Extra(_) => {}

            Kind::Album => {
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

            Kind::Artist | Kind::Genre => {
                let names: Vec<String> = self
                    .except
                    .iter()
                    .filter_map(|name| match name {
                        GroupName::Name(name) => Some(norm(name)),
                        GroupName::Album(..) => None,
                    })
                    .collect();
                let table = match kind {
                    Kind::Artist => &projection.album_artists,
                    _ => &projection.genres,
                };
                let found = symbols(table, fold, names.iter().map(String::as_str));
                except.extend(found.values().flatten().map(|&sym| sym as u64));
            }

            Kind::Year | Kind::OriginalYear => {
                except.extend(self.except.iter().filter_map(|name| match name {
                    GroupName::Name(year) => year.parse::<u16>().ok().map(u64::from),
                    GroupName::Album(..) => None,
                }));
            }

            Kind::Composer | crate::text_kinds!() => {
                let saved: HashSet<String> = self
                    .except
                    .iter()
                    .filter_map(|name| match name {
                        GroupName::Name(name) => Some(norm(name)),
                        GroupName::Album(..) => None,
                    })
                    .collect();
                let names = split_names(projection, kind).map_or(&[][..], |names| &names.names);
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
    /// The order of the tracks: of the whole list, or under a grouping of each group's own.
    pub tracks: &'a Order,
    pub grouping: Option<Grouping<'a>>,
}

pub struct View {
    pub rows: Arc<Vec<Row>>,
    pub groups: Vec<Group>,
    pub order: Arc<Vec<u32>>,
    pub collapsible: bool,
    /// Some track is in more than one group, so `order` and the rows hold it more than once.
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
    let mask = projection.filter_mask(spec.filter);

    if let (Some(grouping), None) = (&spec.grouping, spec.similar) {
        return grouped(projection, &order, spec, grouping, mask);
    }

    let base = if spec.query.is_empty() {
        order
    } else {
        Arc::new(projection.search(spec.query))
    };

    let base = match mask {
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

    // A search with no order of its own lists its hits the way the search returned them.
    if spec.tracks.is_base() {
        return flat(base);
    }

    flat(Arc::new(projection.order_rows(&base, spec.tracks)))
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

/// Every group whole and under its heading: the groups in the grouping's order, each one's
/// tracks in the track order.
fn grouped(
    projection: &Projection,
    order: &[u32],
    spec: &ViewSpec,
    grouping: &Grouping,
    mask: Option<Vec<bool>>,
) -> View {
    let units = grouping.units;

    let hit: Option<Vec<bool>> = if spec.query.is_empty() {
        mask
    } else {
        let mut hit = vec![false; projection.len()];
        for row in projection.search(spec.query) {
            hit[row as usize] = mask.as_ref().is_none_or(|mask| mask[row as usize]);
        }
        Some(hit)
    };
    let taken = |row: u32| hit.as_ref().is_none_or(|hit| hit[row as usize]);

    let repeats = units.repeats(projection);

    // Under a search or a filter that singles composers or a tag's values out, a track shows
    // under those alone, and so for a track's several artists. A pin can match across the "; "
    // joining two names, and then no single name holds it: that track matched all the same, so
    // it keeps every place.
    let split = matches!(units.cut(), Cut::Composer | Cut::Text(_)).then(|| units.kind());
    let picks = split.and_then(|kind| {
        let picks = split_picks(projection, kind, spec.query, spec.filter)?;
        Some((kind, split_names(projection, kind)?, picks))
    });

    let artist_picks = units
        .cut()
        .artists(projection)
        .filter(|_| repeats)
        .and_then(|(column, names)| {
            let picks = artist_picks(projection, units, names, spec.query, spec.filter)?;
            Some((column, names, picks))
        });

    let (rows, mut runs) = match (&picks, &artist_picks) {
        (_, Some((column, names, picks))) => units.cut_where(|unit, row| {
            let held = names.held(&column[row as usize]);

            taken(row)
                && (picks.contains(&units.key(unit))
                    || !held
                        .iter()
                        .any(|&sym| picks.contains(&units.artist_key(sym))))
        }),

        (Some((kind, names, picks)), None) => {
            let kind = *kind;
            let held = |row: u32| &names.of[split_sym(projection, kind, row as usize) as usize];

            units.cut_where(|unit, row| {
                taken(row)
                    && (picks[units.key(unit) as usize]
                        || !held(row).iter().any(|&at| picks[at as usize]))
            })
        }

        (None, None) => units.cut_rows(hit.as_deref()),
    };

    let repeats = repeats && rows.len() > order.iter().filter(|&&row| taken(row)).count();

    let rows = if grouping.order.is_base() && spec.tracks.is_base() {
        rows
    } else {
        units.sort_by(projection, grouping.order, &mut runs, |run| run.unit);

        let compare = (!spec.tracks.is_base()).then(|| projection.row_order(spec.tracks));
        let mut laid = Vec::with_capacity(rows.len());
        for run in &mut runs {
            let start = laid.len();
            laid.extend_from_slice(&rows[run.start..run.start + run.len as usize]);

            if let Some(compare) = &compare {
                let own = &mut laid[start..];
                if own.len() > PAR_CHUNK {
                    own.par_sort_unstable_by(|&a, &b| compare(a, b));
                } else {
                    own.sort_unstable_by(|&a, &b| compare(a, b));
                }
            }
            run.start = start;
        }

        Arc::new(laid)
    };

    let collapsible = spec.query.is_empty();
    let collapse = grouping.collapse.filter(|_| collapsible);
    let (laid, groups) = lay_out(projection, &rows, &runs, grouping, collapse);

    View {
        rows: Arc::new(laid),
        groups,
        order: rows,
        collapsible,
        repeats,
    }
}

fn lay_out(
    projection: &Projection,
    order: &[u32],
    runs: &[Run],
    grouping: &Grouping,
    collapse: Option<&CollapseKeys>,
) -> (Vec<Row>, Vec<Group>) {
    let units = grouping.units;
    let discs = units.cut() == Cut::Album;
    let mut rows = Vec::with_capacity(order.len() + order.len() / 8);
    let mut groups: Vec<Group> = Vec::with_capacity(runs.len());

    for at in runs {
        let members = at.start..at.start + at.len as usize;
        let run = &order[members.clone()];
        let key = units.key(at.unit);
        let collapsed = collapse.is_some_and(|collapse| collapse.collapsed(key));

        let g = groups.len() as u32;
        groups.push(Group {
            first: run[0],
            tracks: 0,
            key,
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
            && discs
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
    use crate::order::Index;
    use crate::projection::SortKey;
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
            ..Default::default()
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

    /// A projection with its canonical order and the cuts of it.
    struct Shelf {
        p: Projection,
        index: Index,
        base: Order,
        nothing: FilterSet,
    }

    impl Shelf {
        fn of(p: Projection) -> Self {
            let index = Index::new(Arc::new(p.sort_canonical()));

            Self {
                p,
                index,
                base: Order::default(),
                nothing: FilterSet::default(),
            }
        }

        fn order(&self) -> Arc<Vec<u32>> {
            self.index.order().clone()
        }

        fn grouping(&self, kind: Kind, head_rows: u8) -> Grouping<'_> {
            Grouping {
                units: self.index.units(&self.p, Cut::of(kind).unwrap()),
                order: &self.base,
                head_rows,
                collapse: None,
            }
        }

        fn spec<'a>(&'a self, grouping: Option<Grouping<'a>>) -> ViewSpec<'a> {
            ViewSpec {
                query: "",
                filter: &self.nothing,
                similar: None,
                tracks: &self.base,
                grouping,
            }
        }

        fn view(&self, spec: &ViewSpec) -> View {
            view_with_order(&self.p, self.order(), spec)
        }

        fn albums(&self, head_rows: u8) -> View {
            self.view(&self.spec(Some(self.grouping(Kind::Album, head_rows))))
        }

        fn titles(&self, rows: &[u32]) -> Vec<String> {
            rows.iter()
                .map(|&row| self.p.resolve(row).title.to_string())
                .collect()
        }

        /// Each group's name with the titles under it.
        fn laid(&self, kind: Kind, view: &View) -> Vec<(String, Vec<String>)> {
            view.groups
                .iter()
                .map(|group| {
                    let name = match group_name(kind, &self.p, group.key) {
                        GroupName::Album(_, album) => album,

                        GroupName::Name(name) => name,
                    };

                    (name, self.titles(&view.order[group.members.clone()]))
                })
                .collect()
        }
    }

    fn named(laid: &[(String, Vec<String>)]) -> Vec<(&str, Vec<&str>)> {
        laid.iter()
            .map(|(name, titles)| (name.as_str(), titles.iter().map(String::as_str).collect()))
            .collect()
    }

    #[test]
    fn a_header_block_opens_every_group_and_the_stats_add_up() {
        let shelf = Shelf::of(projection(&[
            track("/m/a1.flac", "A", "One", 1, 1, 1000, "flac", 900, 44100, 16),
            track("/m/a2.flac", "A", "One", 1, 2, 2000, "flac", 700, 44100, 16),
            track("/m/b1.mp3", "B", "Two", 0, 1, 3000, "mp3", 320, 48000, 0),
        ]));
        let p = &shelf.p;
        let view = shelf.albums(2);
        let (rows, groups) = (&view.rows, &view.groups);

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
        assert_eq!(a.codec_name(p), Some("flac"));
        assert_eq!((a.min_kbps, a.max_kbps), (700, 900));
        assert_eq!(a.bit_depth, Some(16));
        assert_eq!(a.sample_rate_hz, Some(44100));
    }

    #[test]
    fn a_mixed_group_drops_the_shape_it_cannot_name() {
        let shelf = Shelf::of(projection(&[
            track("/m/1.flac", "A", "One", 1, 1, 0, "flac", 900, 44100, 16),
            track("/m/2.mp3", "A", "One", 1, 2, 0, "mp3", 320, 48000, 24),
        ]));
        let groups = shelf.albums(1).groups;

        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].codec_name(&shelf.p), None);
        assert_eq!(groups[0].bit_depth, None);
        assert_eq!(groups[0].sample_rate_hz, None);
    }

    #[test]
    fn an_unread_shape_agrees_with_itself() {
        let shelf = Shelf::of(projection(&[
            track("/m/1.mp3", "A", "One", 0, 1, 0, "mp3", 320, 0, 0),
            track("/m/2.mp3", "A", "One", 0, 2, 0, "mp3", 320, 0, 0),
        ]));
        let groups = shelf.albums(1).groups;

        assert_eq!(groups[0].bit_depth, Some(0));
        assert_eq!(groups[0].sample_rate_hz, Some(0));
    }

    fn discs(view: &View) -> Vec<u16> {
        view.rows
            .iter()
            .filter_map(|r| match r {
                Row::Disc(d) => Some(*d),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_multi_disc_album_gets_a_divider_over_each_numbered_disc() {
        let shelf = Shelf::of(projection(&[
            track("/m/1.flac", "A", "One", 1, 1, 0, "flac", 900, 44100, 16),
            track("/m/2.flac", "A", "One", 2, 1, 0, "flac", 900, 44100, 16),
        ]));
        assert_eq!(discs(&shelf.albums(1)), [1, 2]);

        let by_artist = shelf.view(&shelf.spec(Some(shelf.grouping(Kind::Artist, 1))));
        assert!(discs(&by_artist).is_empty(), "only an album has discs");

        let backwards = Order::by(SortKey::Title, true);
        let view = shelf.view(&ViewSpec {
            tracks: &backwards,
            ..shelf.spec(Some(shelf.grouping(Kind::Album, 1)))
        });
        assert!(
            discs(&view).is_empty(),
            "a track order that runs the discs out of turn leaves them unmarked"
        );

        let unnumbered = Shelf::of(projection(&[
            track("/m/1.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/2.flac", "A", "One", 0, 2, 0, "flac", 900, 44100, 16),
        ]));
        assert!(discs(&unnumbered.albums(1)).is_empty());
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
    fn a_track_order_sorts_inside_each_group_and_leaves_the_groups_whole() {
        let shelf = Shelf::of(mixed());
        let by_title = Order::by(SortKey::Title, false);
        let view = shelf.view(&ViewSpec {
            tracks: &by_title,
            ..shelf.spec(Some(shelf.grouping(Kind::Album, 1)))
        });

        assert_eq!(
            named(&shelf.laid(Kind::Album, &view)),
            [
                ("One", vec!["Aria", "Hymn"]),
                ("Two", vec!["Etude", "Song"]),
                ("Three", vec!["Ode"]),
            ],
        );
        assert_eq!(
            view.rows
                .iter()
                .filter(|r| matches!(r, Row::Head(..)))
                .count(),
            3,
            "one heading an album, a lone track's included"
        );
        assert!(view.collapsible);
    }

    #[test]
    fn a_group_order_moves_whole_groups() {
        let shelf = Shelf::of(mixed());
        let newest = Order::by(SortKey::Year, true);
        let view = shelf.view(&shelf.spec(Some(Grouping {
            order: &newest,
            ..shelf.grouping(Kind::Album, 1)
        })));

        assert_eq!(
            named(&shelf.laid(Kind::Album, &view)),
            [
                ("Two", vec!["Song", "Etude"]),
                ("One", vec!["Hymn", "Aria"]),
                ("Three", vec!["Ode"]),
            ],
            "newest first, the undated album last, each album's tracks in their own order"
        );
        assert_eq!(view.groups[1].members, 2..4);

        let by_title = Order::by(SortKey::Title, true);
        let both = shelf.view(&ViewSpec {
            tracks: &by_title,
            ..shelf.spec(Some(Grouping {
                order: &newest,
                ..shelf.grouping(Kind::Album, 1)
            }))
        });
        assert_eq!(
            named(&shelf.laid(Kind::Album, &both)),
            [
                ("Two", vec!["Song", "Etude"]),
                ("One", vec!["Hymn", "Aria"]),
                ("Three", vec!["Ode"]),
            ],
        );

        let fewest = Order::by(SortKey::Tracks, false);
        let by_genre = shelf.view(&shelf.spec(Some(Grouping {
            order: &fewest,
            ..shelf.grouping(Kind::Genre, 1)
        })));
        assert_eq!(
            named(&shelf.laid(Kind::Genre, &by_genre)),
            [
                ("", vec!["Song"]),
                ("Pop", vec!["Etude"]),
                ("Rock", vec!["Aria"]),
                ("Rock; Pop", vec!["Hymn", "Ode"]),
            ],
            "the one-track genres keep base order among themselves"
        );
    }

    #[test]
    fn groups_come_in_base_order_with_the_nameless_first() {
        let shelf = Shelf::of(mixed());

        let genres = shelf.view(&shelf.spec(Some(shelf.grouping(Kind::Genre, 1))));
        assert_eq!(
            named(&shelf.laid(Kind::Genre, &genres)),
            [
                ("", vec!["Song"]),
                ("Pop", vec!["Etude"]),
                ("Rock", vec!["Aria"]),
                ("Rock; Pop", vec!["Hymn", "Ode"]),
            ],
        );

        let years = shelf.view(&shelf.spec(Some(shelf.grouping(Kind::Year, 1))));
        assert_eq!(
            named(&shelf.laid(Kind::Year, &years)),
            [
                ("0", vec!["Ode"]),
                ("1990", vec!["Hymn", "Aria"]),
                ("2001", vec!["Song", "Etude"]),
            ],
        );

        let artists = shelf.view(&shelf.spec(Some(shelf.grouping(Kind::Artist, 1))));
        assert_eq!(
            named(&shelf.laid(Kind::Artist, &artists)),
            [
                ("Ann", vec!["Hymn", "Aria"]),
                ("Bo", vec!["Song", "Etude"]),
                ("Cy", vec!["Ode"]),
            ],
        );
    }

    #[test]
    fn artist_headings_set_case_spacing_and_punctuation_aside() {
        let tagged =
            |path: &str, artist: &str| track(path, artist, path, 0, 1, 0, "flac", 900, 44100, 16);
        let shelf = Shelf::of(projection(&[
            tagged("/m/1.flac", "Alpha: Beta"),
            tagged("/m/2.flac", "alpha, beta"),
            tagged("/m/3.flac", "Alpha/Beta"),
            tagged("/m/4.flac", "Alpha Bet"),
            tagged("/m/5.flac", "Gamma"),
            tagged("/m/6.flac", "GAMMA."),
            tagged("/m/7.flac", "!!!"),
            tagged("/m/8.flac", "?!"),
        ]));

        let artists = shelf.view(&shelf.spec(Some(shelf.grouping(Kind::Artist, 1))));
        assert_eq!(
            named(&shelf.laid(Kind::Artist, &artists)),
            [
                ("!!!", vec!["/m/7.flac"]),
                ("?!", vec!["/m/8.flac"]),
                ("Alpha Bet", vec!["/m/4.flac"]),
                ("alpha, beta", vec!["/m/2.flac", "/m/3.flac", "/m/1.flac"]),
                ("Gamma", vec!["/m/5.flac", "/m/6.flac"]),
            ],
            "one heading per name, called as its first spelling is written"
        );
        assert_eq!(
            shelf.index.units(&shelf.p, Cut::Artist).len(),
            8,
            "the album artist cut keeps every spelling apart"
        );

        let mut folded = CollapseState::default();
        folded.flip(GroupName::Name("alpha, beta".into()));
        let keys = folded.keys(Kind::Artist, &shelf.p);
        let collapsed: Vec<bool> = artists
            .groups
            .iter()
            .map(|group| keys.collapsed(group.key))
            .collect();
        assert_eq!(collapsed, [false, false, false, true, false]);
    }

    fn duets() -> Projection {
        let by = |path: &str, artist: &str, title: &str, no: u16| {
            shaped(path, artist, "Record", title, "", 2020, "", no)
        };

        projection(&[
            by("/m/1.flac", "Ann; Bo", "Duet", 1),
            by("/m/2.flac", "Ann; Bo", "Encore", 2),
            by("/m/3.flac", "Bo", "Solo", 1),
        ])
    }

    #[test]
    fn a_track_by_two_artists_is_under_both_and_its_album_stays_whole() {
        let shelf = Shelf::of(duets());

        let artists = shelf.view(&shelf.spec(Some(shelf.grouping(Kind::Artist, 1))));
        assert!(artists.repeats);
        assert_eq!(
            named(&shelf.laid(Kind::Artist, &artists)),
            [
                ("Ann", vec!["Duet", "Encore"]),
                ("Bo", vec!["Duet", "Encore", "Solo"]),
            ],
        );

        for cut in [Cut::Artist, Cut::TrackArtist] {
            let units = shelf.index.units(&shelf.p, cut);
            let names: Vec<&str> = (0..units.len() as u32)
                .map(|unit| units.name(&shelf.p, unit))
                .collect();
            assert_eq!(names, ["Ann", "Bo"], "{cut:?}");

            let bo = units.artist(&shelf.p, "Bo").unwrap();
            assert_eq!(units.rows(bo).len(), 3, "{cut:?}");
            assert_eq!(units.albums(bo), 2, "{cut:?}");
        }

        let albums = shelf.index.units(&shelf.p, Cut::Album);
        assert_eq!(albums.len(), 2, "one for the pair and one for Bo alone");
        let shared = albums.album(&shelf.p, "Ann; Bo", "Record").unwrap();
        assert_eq!(albums.rows(shared).len(), 2);
        assert_eq!(albums.album(&shelf.p, "Ann", "Record"), Some(shared));
        assert_ne!(albums.album(&shelf.p, "Bo", "Record"), Some(shared));
    }

    #[test]
    fn a_picked_album_artist_shows_a_shared_track_under_that_one_alone() {
        let shelf = Shelf::of(duets());
        let bo = FilterSet {
            fields: vec![(FilterField::AlbumArtist, vec!["Bo".into()])],
            ids: None,
        };
        let view = shelf.view(&ViewSpec {
            filter: &bo,
            ..shelf.spec(Some(shelf.grouping(Kind::Artist, 1)))
        });

        assert!(!view.repeats);
        assert_eq!(
            named(&shelf.laid(Kind::Artist, &view)),
            [("Bo", vec!["Duet", "Encore", "Solo"])],
        );

        let searched = shelf.view(&ViewSpec {
            query: "albumartist:ann",
            ..shelf.spec(Some(shelf.grouping(Kind::Artist, 1)))
        });
        assert_eq!(
            named(&shelf.laid(Kind::Artist, &searched)),
            [("Ann", vec!["Duet", "Encore"])],
        );
    }

    #[test]
    fn a_track_with_two_composers_is_in_both_groups() {
        let shelf = Shelf::of(mixed());
        let view = shelf.view(&shelf.spec(Some(shelf.grouping(Kind::Composer, 1))));

        assert!(view.repeats);
        assert_eq!(
            named(&shelf.laid(Kind::Composer, &view)),
            [
                ("", vec!["Song"]),
                ("Alpha", vec!["Hymn", "Etude", "Ode"]),
                ("Beta", vec!["Hymn", "Aria"]),
                ("Gamma", vec!["Etude"]),
            ],
            "no composer first, then the names in order, each group in library order"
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

        let by_title = Order::by(SortKey::Title, true);
        let most = Order::by(SortKey::Tracks, true);
        let sorted = shelf.view(&ViewSpec {
            tracks: &by_title,
            ..shelf.spec(Some(Grouping {
                order: &most,
                ..shelf.grouping(Kind::Composer, 1)
            }))
        });
        assert_eq!(
            named(&shelf.laid(Kind::Composer, &sorted)),
            [
                ("Alpha", vec!["Ode", "Hymn", "Etude"]),
                ("Beta", vec!["Hymn", "Aria"]),
                ("", vec!["Song"]),
                ("Gamma", vec!["Etude"]),
            ],
            "a composer counts every track under the name, shared or not"
        );

        let albums = shelf.albums(1);
        assert!(!albums.repeats);
    }

    /// `mixed` with each composer moved to the conductor tag.
    fn conducted() -> Projection {
        let rows: Vec<TrackRow> = [
            ("/m/1.flac", "Hymn", "Alpha; Beta"),
            ("/m/2.flac", "Aria", "Beta"),
            ("/m/3.flac", "Song", ""),
            ("/m/4.flac", "Etude", "Gamma; Alpha"),
            ("/m/5.flac", "Ode", "Alpha"),
        ]
        .into_iter()
        .enumerate()
        .map(|(at, (path, title, conductor))| {
            let mut row = shaped(path, "Ann", "One", title, "", 1990, "", at as u16 + 1);
            row.text_tags
                .set(crate::text_tags::TextTag::Conductor, conductor);
            row
        })
        .collect();

        projection(&rows)
    }

    #[test]
    fn a_text_tag_splits_into_its_values_for_grouping_search_and_filter() {
        let shelf = Shelf::of(conducted());
        let view = shelf.view(&shelf.spec(Some(shelf.grouping(Kind::Conductor, 1))));

        assert!(view.repeats);
        assert_eq!(
            named(&shelf.laid(Kind::Conductor, &view)),
            [
                ("", vec!["Song"]),
                ("Alpha", vec!["Hymn", "Etude", "Ode"]),
                ("Beta", vec!["Hymn", "Aria"]),
                ("Gamma", vec!["Etude"]),
            ],
            "a track with two conductors is under both, as composers are"
        );

        let pinned = shelf.view(&ViewSpec {
            query: "conductor:alpha",
            ..shelf.spec(Some(shelf.grouping(Kind::Conductor, 1)))
        });
        assert_eq!(
            named(&shelf.laid(Kind::Conductor, &pinned)),
            [("Alpha", vec!["Hymn", "Etude", "Ode"])],
        );

        let mut filter = FilterSet::default();
        filter.toggle(FilterField::Conductor, "Beta");
        let picked = shelf.view(&ViewSpec {
            filter: &filter,
            ..shelf.spec(Some(shelf.grouping(Kind::Conductor, 1)))
        });
        assert_eq!(
            named(&shelf.laid(Kind::Conductor, &picked)),
            [("Beta", vec!["Hymn", "Aria"])],
            "a filter on one value takes the tracks holding it, under that value alone"
        );
    }

    #[test]
    fn a_composer_search_shows_a_track_under_the_names_it_matched() {
        let shelf = Shelf::of(mixed());
        let pinned = shelf.view(&ViewSpec {
            query: "composer:alpha",
            ..shelf.spec(Some(shelf.grouping(Kind::Composer, 1)))
        });

        assert_eq!(
            named(&shelf.laid(Kind::Composer, &pinned)),
            [("Alpha", vec!["Hymn", "Etude", "Ode"])],
        );
        assert!(!pinned.repeats);
        assert!(!pinned.collapsible);

        let across = shelf.view(&ViewSpec {
            query: "composer:\"alpha; beta\"",
            ..shelf.spec(Some(shelf.grouping(Kind::Composer, 1)))
        });
        assert_eq!(
            named(&shelf.laid(Kind::Composer, &across)),
            [("Alpha", vec!["Hymn"]), ("Beta", vec!["Hymn"])],
            "a match across the join is in no single name, so the track keeps both places"
        );
    }

    #[test]
    fn a_searched_view_groups_only_when_requested() {
        let shelf = Shelf::of(projection(&[
            track("/m/one.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/two.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16),
        ]));
        let grouped = shelf.albums(1);
        assert_eq!(grouped.groups.len(), 2);
        assert_eq!(grouped.rows.len(), 4);

        let searched = ViewSpec {
            query: "one",
            ..shelf.spec(Some(shelf.grouping(Kind::Album, 1)))
        };
        let view = shelf.view(&searched);
        assert_eq!(view.groups.len(), 1);
        assert_eq!(view.rows.len(), 2);
        assert!(matches!(view.rows[0], Row::Head(0, 0)));
        assert!(matches!(view.rows[1], Row::Track(_)));

        let flat = ViewSpec {
            grouping: None,
            ..searched
        };
        let view = shelf.view(&flat);
        assert!(view.groups.is_empty());
        assert_eq!(view.rows.len(), 1);
    }

    #[test]
    fn a_flat_list_runs_in_the_track_order() {
        let shelf = Shelf::of(mixed());
        let flat = |tracks: &Order, query: &'static str| {
            let view = shelf.view(&ViewSpec {
                query,
                tracks,
                ..shelf.spec(None)
            });
            assert!(view.groups.is_empty());
            assert!(!view.collapsible);

            shelf.titles(&view.order)
        };

        assert_eq!(
            flat(&Order::default(), ""),
            ["Hymn", "Aria", "Song", "Etude", "Ode"]
        );
        assert_eq!(
            flat(&Order::by(SortKey::Title, false), ""),
            ["Aria", "Etude", "Hymn", "Ode", "Song"]
        );
        assert_eq!(
            flat(&Order::by(SortKey::Year, true), ""),
            ["Song", "Etude", "Hymn", "Aria", "Ode"],
            "the undated track last"
        );
        assert_eq!(
            flat(&Order::by(SortKey::Title, true), "genre:pop"),
            ["Ode", "Hymn", "Etude"]
        );
    }

    #[test]
    fn unscored_tracks_sink_under_the_similarity_sort() {
        let shelf = Shelf::of(projection(&[
            track("/m/1.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/2.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/3.flac", "C", "Three", 0, 1, 0, "flac", 900, 44100, 16),
        ]));
        let p = &shelf.p;
        let scores: HashMap<i64, f32> =
            [(p.db_id[0], 0.2), (p.db_id[2], 0.9)].into_iter().collect();
        let by_title = Order::by(SortKey::Title, false);
        let view = shelf.view(&ViewSpec {
            similar: Some((&scores, true)),
            tracks: &by_title,
            ..shelf.spec(Some(shelf.grouping(Kind::Album, 1)))
        });

        assert!(view.groups.is_empty());
        let ids: Vec<i64> = view
            .rows
            .iter()
            .map(|r| match r {
                Row::Track(row) => p.db_id[*row as usize],
                other => panic!("expected a track row, got {other:?}"),
            })
            .collect();
        assert_eq!(ids, vec![p.db_id[2], p.db_id[0], p.db_id[1]]);
    }

    #[test]
    fn a_collapsed_group_keeps_its_header_and_drops_its_rows() {
        let shelf = Shelf::of(projection(&[
            track("/m/a1.flac", "A", "One", 1, 1, 1000, "flac", 900, 44100, 16),
            track("/m/a2.flac", "A", "One", 2, 1, 2000, "flac", 700, 44100, 16),
            track("/m/b1.flac", "B", "Two", 0, 1, 3000, "flac", 900, 44100, 16),
        ]));
        let mut state = CollapseState::default();
        state.flip(GroupName::Album("A".into(), "One".into()));
        let keys = state.keys(Kind::Album, &shelf.p);
        let view = shelf.view(&shelf.spec(Some(Grouping {
            collapse: Some(&keys),
            ..shelf.grouping(Kind::Album, 2)
        })));
        let (rows, groups, order) = (&view.rows, &view.groups, &view.order);

        let b = order[2];
        assert_eq!(
            **rows,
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
        let shelf = Shelf::of(projection(&[
            track("/m/a.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/b.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16),
        ]));
        let mut state = CollapseState {
            all: true,
            except: Vec::new(),
        };
        state.flip(GroupName::Album("B".into(), "Two".into()));
        let keys = state.keys(Kind::Album, &shelf.p);
        let view = shelf.view(&shelf.spec(Some(Grouping {
            collapse: Some(&keys),
            ..shelf.grouping(Kind::Album, 1)
        })));

        assert_eq!(
            *view.rows,
            vec![Row::Head(0, 0), Row::Head(1, 0), Row::Track(view.order[1])]
        );
        assert!(view.groups[0].collapsed);
        assert!(!view.groups[1].collapsed);

        state.flip(GroupName::Album("B".into(), "Two".into()));
        assert!(state.except.is_empty());
        assert!(!state.is_default());
    }

    #[test]
    fn groups_fold_under_any_order_and_never_under_a_search() {
        let shelf = Shelf::of(projection(&[
            track("/m/a1.flac", "A", "One", 0, 1, 0, "flac", 900, 44100, 16),
            track("/m/a2.flac", "A", "One", 0, 2, 0, "flac", 900, 44100, 16),
            track("/m/b1.flac", "B", "Two", 0, 1, 0, "flac", 900, 44100, 16),
        ]));
        let keys = CollapseKeys {
            all: true,
            except: HashSet::new(),
        };
        let by_title = Order::by(SortKey::Title, true);
        let most = Order::by(SortKey::Tracks, false);

        for (tracks, groups) in [
            (&shelf.base, &shelf.base),
            (&by_title, &shelf.base),
            (&shelf.base, &most),
            (&by_title, &most),
        ] {
            let view = shelf.view(&ViewSpec {
                tracks,
                ..shelf.spec(Some(Grouping {
                    order: groups,
                    collapse: Some(&keys),
                    ..shelf.grouping(Kind::Album, 1)
                }))
            });

            assert!(view.collapsible);
            assert_eq!(view.rows.len(), 2, "two folded headers");
            assert_eq!(view.order.len(), 3, "the order keeps every track");
            assert!(view.groups.iter().all(|g| g.collapsed));
        }

        let view = shelf.view(&ViewSpec {
            query: "a",
            ..shelf.spec(Some(Grouping {
                collapse: Some(&keys),
                ..shelf.grouping(Kind::Album, 1)
            }))
        });
        assert!(!view.collapsible);
        assert!(view.groups.iter().all(|g| !g.collapsed));
        assert_eq!(
            view.rows
                .iter()
                .filter(|r| matches!(r, Row::Track(_)))
                .count(),
            view.order.len()
        );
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
        let shelf = Shelf::of(projection(&[a, b]));
        let p = &shelf.p;

        for kind in [
            Kind::Album,
            Kind::Artist,
            Kind::Genre,
            Kind::Year,
            Kind::Composer,
        ] {
            let units = shelf.index.units(p, Cut::of(kind).unwrap());

            for unit in 0..units.len() as u32 {
                let mut state = CollapseState::default();
                state.flip(group_name(kind, p, units.key(unit)));

                assert_eq!(
                    state.keys(kind, p).except,
                    HashSet::from([units.key(unit)]),
                    "{kind:?} unit {unit}"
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
        let albums = shelf.index.units(p, Cut::Album);
        let one = (0..albums.len() as u32)
            .find(|&unit| albums.name(p, unit) == "One")
            .unwrap();
        assert_eq!(
            state.keys(Kind::Album, p).except,
            HashSet::from([albums.key(one)])
        );
        assert!(state.keys(Kind::Artist, p).except.is_empty());
        assert!(state.keys(Kind::Year, p).except.is_empty());
        assert!(state.keys(Kind::Track, p).except.is_empty());
    }

    #[test]
    fn a_folding_projection_matches_names_case_blind() {
        let air = track(
            "/m/air.flac",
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
        let index = Index::new(Arc::new(p.sort_canonical()));

        let state = CollapseState {
            all: false,
            except: vec![GroupName::Album("AIR".into(), "moon safari".into())],
        };
        assert_eq!(
            state.keys(Kind::Album, &p).except,
            HashSet::from([index.units(&p, Cut::Album).key(0)])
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
    fn a_station_never_reaches_the_track_list() {
        let shelf = Shelf::of(projection_with_a_station(&[
            track("/m/a1.flac", "A", "One", 1, 1, 1000, "flac", 900, 44100, 16),
            track("/m/a2.flac", "A", "One", 1, 2, 2000, "flac", 700, 44100, 16),
        ]));
        assert_eq!(shelf.p.len(), 3, "the station is in the projection");

        let view = shelf.view(&shelf.spec(None));
        assert_eq!(view.rows.len(), 2);

        let view = shelf.albums(1);
        assert_eq!(view.groups.len(), 1, "one album, no Unknown beside it");
        assert_eq!(
            view.rows
                .iter()
                .filter(|r| matches!(r, Row::Track(_)))
                .count(),
            2
        );

        let view = shelf.view(&ViewSpec {
            query: "noise",
            ..shelf.spec(None)
        });
        assert!(view.rows.is_empty());

        let view = shelf.view(&ViewSpec {
            query: "noise",
            ..shelf.spec(Some(shelf.grouping(Kind::Album, 1)))
        });
        assert!(view.rows.is_empty());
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
        let shelf = Shelf::of(projection(&rows));

        let median = |kind: Kind| -> (f64, usize) {
            let spec = shelf.spec(Some(shelf.grouping(kind, 1)));
            let mut times = Vec::new();
            let mut laid = 0;
            for _ in 0..15 {
                let started = std::time::Instant::now();
                let view = shelf.view(&spec);
                times.push(started.elapsed().as_secs_f64() * 1000.);
                laid = view.rows.len();
            }
            times.sort_by(f64::total_cmp);
            (times[times.len() / 2], laid)
        };

        let (genre, genre_rows) = median(Kind::Genre);
        let (composer, composer_rows) = median(Kind::Composer);
        println!("genre    {genre:.2} ms, {genre_rows} rows");
        println!("composer {composer:.2} ms, {composer_rows} rows");
    }
}
