//! What a genre's page holds: its years, artists and albums, how far they're narrowed down, and
//! the genres its artists also play.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use rox_library::compilation::VARIOUS_ARTISTS;
use rox_library::genre;
use rox_library::projection::Projection;
use rox_library::sort::natural_cmp;

use super::{Name, Page, Tile, album_of};

const RELATED: usize = 8;

/// The longest stretch of years that shows the empty ones too. A mistyped year would otherwise
/// squeeze the rest into slivers.
const YEARS_MAX: usize = 150;

/// What a genre's page is narrowed down to.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Narrow {
    /// The first and the last year.
    pub(super) years: Option<(u16, u16)>,
    /// An artist by name.
    pub(super) artist: Option<String>,
}

impl Narrow {
    pub(super) fn any(&self) -> bool {
        self.years.is_some() || self.artist.is_some()
    }

    fn holds(&self, year: u16) -> bool {
        self.years
            .is_none_or(|(first, last)| (first..=last).contains(&year))
    }
}

#[derive(Debug, PartialEq)]
struct Track {
    row: u32,
    /// Its original year, or its own without one. 0 for none.
    year: u16,
    /// The places of its artists among the genre's.
    artists: Vec<usize>,
}

/// All of a genre, which the page narrows down.
#[derive(Debug, PartialEq)]
pub(super) struct Whole {
    name: String,
    /// In the library's order.
    tracks: Vec<Track>,
    artists: Vec<Name>,
    /// The years the chart has a bar for.
    axis: Vec<u16>,
    related: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Artist {
    pub(super) name: Name,
    pub(super) tracks: usize,
}

/// A genre as far as it's narrowed down.
#[derive(Debug, PartialEq)]
pub(super) struct Genre {
    whole: Rc<Whole>,
    pub(super) narrow: Narrow,
    /// Each year of the chart with the picked artist's tracks from it, or everyone's.
    pub(super) years: Vec<(u16, usize)>,
    /// How many tracks have no year and so no bar.
    pub(super) undated: usize,
    /// The artists with tracks from the picked years, those with the most first.
    pub(super) artists: Vec<Artist>,
    /// How many artists the shown tracks are by.
    pub(super) artist_count: usize,
    pub(super) album_count: usize,
    pub(super) tiles: Vec<Tile>,
}

/// Tells names apart as the library does.
fn spelled(projection: &Projection, name: &str) -> String {
    match projection.fold {
        true => name.to_lowercase(),
        false => name.to_string(),
    }
}

/// Finds the artists a track counts under: its album artists, or its own where those are missing
/// or only say it's a compilation.
struct Filed {
    /// Per album artist, which artist it is, if tracks go by it.
    album_artists: Vec<Option<usize>>,
    artists: Vec<Option<usize>>,
    /// Per album artist, whether the track's own artist counts before it.
    passes: Vec<bool>,
}

impl Filed {
    /// `known` numbers the names, and gives none for a name to leave out.
    fn of(projection: &Projection, mut known: impl FnMut(&str) -> Option<usize>) -> Self {
        let mut number = |names: &[String]| -> Vec<Option<usize>> {
            names
                .iter()
                .map(|name| (!name.is_empty()).then(|| known(name)).flatten())
                .collect()
        };

        Filed {
            album_artists: number(&projection.album_artists.strings),
            artists: number(&projection.artists.strings),
            passes: projection
                .album_artists
                .strings
                .iter()
                .map(|name| name.is_empty() || name.eq_ignore_ascii_case(VARIOUS_ARTISTS))
                .collect(),
        }
    }

    /// Each one's number, name and sort name.
    fn artists<'a>(
        &'a self,
        projection: &'a Projection,
        row: u32,
    ) -> impl Iterator<Item = (usize, &'a str, &'a str)> + 'a {
        let (filed, own) = (
            &projection.album_artist[row as usize],
            &projection.artist[row as usize],
        );
        let passes =
            self.passes[*filed as usize] && !projection.artists.strings[*own as usize].is_empty();
        let (table, sym, numbers) = match passes {
            true => (&projection.artists, own, &self.artists),
            false => (&projection.album_artists, filed, &self.album_artists),
        };

        table.held(sym).iter().filter_map(move |&name| {
            let at = name as usize;

            Some((
                numbers[at]?,
                table.strings[at].as_str(),
                table.sort_name(at),
            ))
        })
    }
}

impl Whole {
    /// `rows` are the genre's tracks in the library's order.
    pub(super) fn of(projection: &Projection, name: &str, rows: &[u32]) -> Self {
        let mut numbers: HashMap<String, usize> = HashMap::new();
        let filed = Filed::of(projection, |name| {
            let next = numbers.len();
            Some(*numbers.entry(spelled(projection, name)).or_insert(next))
        });

        // Only the genre's own artists keep a place.
        let mut places: HashMap<usize, usize> = HashMap::new();
        let mut artists: Vec<Name> = Vec::new();
        let mut tracks = Vec::with_capacity(rows.len());
        let mut dated: BTreeMap<u16, usize> = BTreeMap::new();
        for &row in rows {
            let year = projection.original_or_own(row as usize).year;
            if year > 0 {
                *dated.entry(year).or_default() += 1;
            }

            let by = filed
                .artists(projection, row)
                .map(|(number, name, sort)| {
                    *places.entry(number).or_insert_with(|| {
                        artists.push(Name::of(name, sort));
                        artists.len() - 1
                    })
                })
                .collect();
            tracks.push(Track {
                row,
                year,
                artists: by,
            });
        }

        let related = related(projection, name, &filed, &places);
        Whole {
            name: name.to_string(),
            tracks,
            artists,
            axis: axis(dated.into_keys().collect()),
            related,
        }
    }

    fn artist(&self, name: &str) -> Option<usize> {
        self.artists.iter().position(|artist| artist.text == name)
    }
}

/// The years with tracks, and the empty ones between them unless that makes too many.
fn axis(dated: Vec<u16>) -> Vec<u16> {
    match (dated.first(), dated.last()) {
        (Some(&first), Some(&last)) if usize::from(last - first) < YEARS_MAX => {
            (first..=last).collect()
        }
        _ => dated,
    }
}

/// The other genres of the artists in `places`, those most of them have first.
fn related(
    projection: &Projection,
    name: &str,
    filed: &Filed,
    places: &HashMap<usize, usize>,
) -> Vec<String> {
    let mut held: HashSet<(usize, u32)> = HashSet::new();
    for row in (0..projection.len() as u32).filter(|&row| projection.is_browsable(row)) {
        for (artist, ..) in filed.artists(projection, row) {
            if places.contains_key(&artist) {
                held.insert((artist, projection.genre[row as usize]));
            }
        }
    }

    let mut by_tag: HashMap<u32, Vec<usize>> = HashMap::new();
    for (artist, tag) in held {
        by_tag.entry(tag).or_default().push(artist);
    }

    let own = spelled(projection, name);
    let mut sharing: HashMap<String, HashSet<usize>> = HashMap::new();
    for (tag, artists) in by_tag {
        for part in genre::split(&projection.genres.strings[tag as usize]) {
            // A genre merged into this one resolves to its name.
            let key = spelled(projection, &genre::resolve(part));
            if key != own {
                sharing.entry(key).or_default().extend(&artists);
            }
        }
    }

    let mut found: Vec<(usize, &str)> = sharing
        .iter()
        .filter_map(|(key, artists)| Some((artists.len(), projection.genre_named(key)?)))
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| natural_cmp(a.1, b.1)));
    found.truncate(RELATED);

    found
        .into_iter()
        .map(|(_, name)| name.to_string())
        .collect()
}

impl Genre {
    /// `narrow` always leaves some tracks: an artist with none from the picked years is dropped
    /// from it, and so are years with none at all.
    pub(super) fn of(
        projection: &Projection,
        whole: Rc<Whole>,
        mut narrow: Narrow,
    ) -> (Vec<u32>, Self) {
        let tracks = &whole.tracks;
        if !tracks.iter().any(|track| narrow.holds(track.year)) {
            narrow.years = None;
        }
        let artist = narrow
            .artist
            .as_deref()
            .and_then(|name| whole.artist(name))
            .filter(|&at| {
                tracks
                    .iter()
                    .any(|track| track.artists.contains(&at) && narrow.holds(track.year))
            });
        if artist.is_none() {
            narrow.artist = None;
        }

        let mut by_year: HashMap<u16, usize> = HashMap::new();
        let mut by_artist = vec![0; whole.artists.len()];
        let mut shown: Vec<u32> = Vec::new();
        let mut showing: HashSet<usize> = HashSet::new();
        for track in tracks {
            let picked = artist.is_none_or(|at| track.artists.contains(&at));
            if picked {
                *by_year.entry(track.year).or_default() += 1;
            }
            if !narrow.holds(track.year) {
                continue;
            }

            for &at in &track.artists {
                by_artist[at] += 1;
            }
            if picked {
                shown.push(track.row);
                showing.extend(&track.artists);
            }
        }

        let mut artists: Vec<Artist> = whole
            .artists
            .iter()
            .zip(by_artist)
            .filter(|&(_, tracks)| tracks > 0)
            .map(|(name, tracks)| Artist {
                name: name.clone(),
                tracks,
            })
            .collect();
        artists.sort_by(|a, b| {
            b.tracks
                .cmp(&a.tracks)
                .then_with(|| natural_cmp(&a.name.text, &b.name.text))
        });

        let years = whole
            .axis
            .iter()
            .map(|year| (*year, by_year.get(year).copied().unwrap_or(0)))
            .collect();
        let (rows, tiles) = tiles(projection, &shown);
        let genre = Genre {
            narrow,
            years,
            undated: by_year.get(&0).copied().unwrap_or(0),
            artists,
            artist_count: showing.len(),
            album_count: tiles
                .iter()
                .filter(|tile| !tile.title.text.is_empty())
                .count(),
            tiles,
            whole,
        };

        (rows, genre)
    }

    pub(super) fn name(&self) -> &str {
        &self.whole.name
    }

    pub(super) fn related(&self) -> &[String] {
        &self.whole.related
    }

    /// The page of this genre narrowed down to `narrow`.
    pub(super) fn narrowed(&self, projection: &Projection, narrow: Narrow) -> Page {
        Page::genre(projection, self.whole.clone(), narrow)
    }

    /// The years from one bar of the chart to another, whichever way round.
    pub(super) fn stretch(&self, a: usize, b: usize) -> Option<(u16, u16)> {
        let (first, last) = (self.years.get(a.min(b))?, self.years.get(a.max(b))?);

        Some((first.0, last.0))
    }

    /// The ways to word what's shown as a search, none for what a search can't say. A search
    /// matches parts of a tag, so each can still find more than the page has.
    pub(super) fn queries(&self) -> Vec<String> {
        // A search has no way to write a quote inside a value.
        let quoted = |name: &str| (!name.contains('"')).then(|| format!("\"{name}\""));
        let Some(genre) = quoted(self.name()) else {
            return Vec::new();
        };

        let years = match self.narrow.years {
            None => vec![String::new()],
            Some((first, last)) if first == last => {
                vec![format!(" year:{first}"), format!(" originalyear:{first}")]
            }
            Some(_) => return Vec::new(),
        };
        let artists = match &self.narrow.artist {
            None => vec![String::new()],
            Some(name) => match quoted(name) {
                Some(name) => vec![format!(" albumartist:{name}"), format!(" artist:{name}")],
                None => return Vec::new(),
            },
        };

        let mut queries = Vec::new();
        for year in &years {
            for artist in &artists {
                queries.push(format!("genre:{genre}{year}{artist}"));
            }
        }

        queries
    }
}

/// The albums `rows` are on, those with the most of them first and the tracks on no album last.
/// The rows come back in that order.
fn tiles(projection: &Projection, rows: &[u32]) -> (Vec<u32>, Vec<Tile>) {
    let mut runs: Vec<&[u32]> = rows
        .chunk_by(|&a, &b| album_of(projection, a) == album_of(projection, b))
        .collect();
    runs.sort_by_cached_key(|run| {
        let loose = projection.resolve(run[0]).album.is_empty();
        (loose, Reverse(run.len()))
    });

    super::laid(projection, runs)
}

#[cfg(test)]
mod tests {
    use rox_library::rusqlite::Connection;
    use rox_library::year::Date;
    use rox_library::{TrackRow, store};

    use super::*;
    use crate::album_page::{Body, Subject};

    fn track(artist: &str, album: &str, genre: &str, year: u16) -> TrackRow {
        TrackRow {
            artist: artist.into(),
            album_artist: artist.into(),
            album: album.into(),
            genre: genre.into(),
            year,
            duration_ms: 1000,
            ..Default::default()
        }
    }

    fn library(tracks: Vec<TrackRow>) -> Projection {
        load(tracks, true)
    }

    /// `fold` is whether casings of a name are one name.
    fn load(tracks: Vec<TrackRow>, fold: bool) -> Projection {
        let rows: Vec<TrackRow> = tracks
            .into_iter()
            .enumerate()
            .map(|(ix, track)| TrackRow {
                path: format!("/m/{ix:03}.mp3"),
                title: format!("{ix:03}"),
                ..track
            })
            .collect();
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &rows).unwrap();

        Projection::load_serial(&conn, fold).unwrap()
    }

    fn page(p: &Projection, name: &str, narrow: Narrow) -> (Vec<u32>, Genre) {
        let tags = p.tags_holding(name);
        let rows: Vec<u32> = p
            .sort_canonical()
            .into_iter()
            .filter(|&row| tags[p.genre[row as usize] as usize])
            .collect();
        let page = Page::genre(p, Rc::new(Whole::of(p, name, &rows)), narrow);

        match page.body {
            Body::Genre(genre) => (page.rows, genre),
            _ => panic!("a genre"),
        }
    }

    /// What a click on a tag `name` from outside the library opens: the genre's name and its
    /// tracks, `None` for the empty page.
    fn opened(p: &Projection, name: &str) -> Option<(String, usize)> {
        let mut subject = Subject::Genre(name.into());
        let mut rows = p.filter_genre(subject.name());
        if rows.is_empty()
            && let Some(cased) = subject.cased(p)
        {
            rows = p.filter_genre(cased.name());
            subject = cased;
        }
        let page = Page::of(p, &subject, &Narrow::default(), rows)?;

        Some((page.subject(p)?.name().to_string(), page.rows.len()))
    }

    fn years(first: u16, last: u16) -> Narrow {
        Narrow {
            years: Some((first, last)),
            artist: None,
        }
    }

    fn by(name: &str) -> Narrow {
        Narrow {
            years: None,
            artist: Some(name.into()),
        }
    }

    fn artists(genre: &Genre) -> Vec<(&str, usize)> {
        genre
            .artists
            .iter()
            .map(|artist| (artist.name.text.as_str(), artist.tracks))
            .collect()
    }

    fn albums(genre: &Genre) -> Vec<(&str, usize)> {
        genre
            .tiles
            .iter()
            .map(|tile| (tile.title.text.as_str(), tile.rows.len()))
            .collect()
    }

    fn rock() -> Projection {
        library(vec![
            track("Ann", "One", "Rock", 2000),
            track("Ann", "Two", "Rock", 2003),
            track("Ann", "Two", "Rock; Pop", 2003),
            track("Bob", "Three", "Rock", 2003),
            track("Bob", "", "Rock", 0),
            track("Bob", "Four", "Jazz", 2005),
            track("Cat", "Five", "Folk", 2006),
        ])
    }

    #[test]
    fn a_whole_genre_has_its_years_artists_and_albums() {
        let (rows, genre) = page(&rock(), "Rock", Narrow::default());

        assert_eq!(rows.len(), 5);
        assert_eq!(genre.years, [(2000, 1), (2001, 0), (2002, 0), (2003, 3)]);
        assert_eq!(genre.undated, 1);
        assert_eq!(artists(&genre), [("Ann", 3), ("Bob", 2)]);
        assert_eq!(
            albums(&genre),
            [("Two", 2), ("One", 1), ("Three", 1), ("", 1)]
        );
        assert_eq!((genre.artist_count, genre.album_count), (2, 3));
    }

    #[test]
    fn a_genre_no_track_has_is_an_empty_page() {
        assert_eq!(opened(&rock(), "Shoegaze"), None);
        assert_eq!(opened(&rock(), "Roc"), None, "a part of a name isn't it");
    }

    #[test]
    fn a_tag_finds_its_genre_in_any_casing() {
        for fold in [true, false] {
            let p = load(vec![track("Ann", "One", "Shoegaze; Pop", 2000)], fold);

            assert_eq!(opened(&p, "shoegaze"), Some(("Shoegaze".into(), 1)));
        }
    }

    #[test]
    fn an_empty_page_fills_in_when_a_track_gets_the_genre() {
        let tagged = |genre| load(vec![track("Ann", "One", genre, 2000)], false);

        assert_eq!(opened(&tagged("Pop"), "shoegaze"), None);
        assert_eq!(
            opened(&tagged("Pop; Shoegaze"), "shoegaze"),
            Some(("Shoegaze".into(), 1))
        );
    }

    #[test]
    fn a_picked_year_narrows_all_but_the_chart() {
        let (rows, genre) = page(&rock(), "Rock", years(2003, 2003));

        assert_eq!(rows.len(), 3);
        assert_eq!(genre.years.len(), 4);
        assert_eq!(genre.years[0], (2000, 1));
        assert_eq!(artists(&genre), [("Ann", 2), ("Bob", 1)]);
        assert_eq!(albums(&genre), [("Two", 2), ("Three", 1)]);
    }

    #[test]
    fn a_picked_artist_narrows_all_but_the_artists() {
        let (rows, genre) = page(&rock(), "Rock", by("Bob"));

        assert_eq!(rows.len(), 2);
        assert_eq!(genre.years, [(2000, 0), (2001, 0), (2002, 0), (2003, 1)]);
        assert_eq!(genre.undated, 1);
        assert_eq!(artists(&genre), [("Ann", 3), ("Bob", 2)]);
        assert_eq!((genre.artist_count, genre.album_count), (1, 1));
    }

    #[test]
    fn a_pick_that_leaves_nothing_is_dropped() {
        let p = rock();

        let both = Narrow {
            years: Some((2000, 2001)),
            artist: Some("Bob".into()),
        };
        assert_eq!(page(&p, "Rock", both).1.narrow, years(2000, 2001));
        assert_eq!(
            page(&p, "Rock", years(2001, 2002)).1.narrow,
            Narrow::default()
        );
        assert_eq!(page(&p, "Rock", by("Cat")).1.narrow, Narrow::default());
    }

    #[test]
    fn a_track_counts_under_its_original_year() {
        let p = library(vec![
            TrackRow {
                original_date: Date {
                    year: 1977,
                    ..Date::default()
                },
                ..track("Ann", "Reissue", "Rock", 2010)
            },
            track("Ann", "New", "Rock", 1978),
        ]);

        let (_, genre) = page(&p, "Rock", Narrow::default());
        assert_eq!(genre.years, [(1977, 1), (1978, 1)]);
    }

    #[test]
    fn a_stray_year_brings_no_empty_ones() {
        assert_eq!(axis(vec![1999, 2002]), [1999, 2000, 2001, 2002]);
        assert_eq!(axis(vec![19, 1999, 2002]), [19, 1999, 2002]);
        assert!(axis(Vec::new()).is_empty());
    }

    #[test]
    fn a_compilation_counts_its_tracks_own_artists() {
        let various = |artist: &str| TrackRow {
            album_artist: "Various Artists".into(),
            ..track(artist, "Mix", "Rock", 2000)
        };
        let p = library(vec![
            various("Ann"),
            various("bob"),
            track("Bob", "Own", "Rock", 2000),
            various(""),
        ]);

        let (_, genre) = page(&p, "Rock", Narrow::default());
        assert_eq!(
            artists(&genre),
            [("Bob", 2), ("Ann", 1), ("Various Artists", 1)]
        );
        assert_eq!(genre.album_count, 2);
    }

    #[test]
    fn related_genres_go_by_the_artists_they_share() {
        let p = library(vec![
            track("Ann", "", "Rock; rock", 0),
            track("Bob", "", "ROCK", 0),
            track("Ann", "", "Pop", 0),
            track("Ann", "", "Jazz", 0),
            track("Ann", "", "Jazz", 0),
            track("Bob", "", "Pop; Blues", 0),
            track("Cat", "", "Folk", 0),
        ]);

        let (_, genre) = page(&p, "Rock", Narrow::default());
        assert_eq!(genre.related(), ["Pop", "Blues", "Jazz"]);
    }

    #[test]
    fn a_search_words_one_year_and_one_artist() {
        let p = rock();

        let mut narrow = by("Ann");
        assert_eq!(
            page(&p, "Rock", narrow.clone()).1.queries(),
            [
                "genre:\"Rock\" albumartist:\"Ann\"",
                "genre:\"Rock\" artist:\"Ann\""
            ]
        );

        narrow.years = Some((2003, 2003));
        assert_eq!(
            page(&p, "Rock", narrow).1.queries()[0],
            "genre:\"Rock\" year:2003 albumartist:\"Ann\""
        );

        let (_, range) = page(&p, "Rock", years(2000, 2003));
        assert!(range.queries().is_empty(), "a search has no range of years");
    }
}
