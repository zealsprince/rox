use super::*;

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
    Composer,
    /// By the original year where a track has one, its own year otherwise.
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
    /// A tag with no projection column of its own.
    Extra(ExtraTag),
}

impl FilterField {
    /// One field per tag in `TextTag::SHOWN`, in its order.
    pub const TEXTS: [FilterField; SHOWN] = [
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
        let at = Self::TEXTS.iter().position(|&field| field == self)?;
        Some(TextTag::SHOWN[at])
    }

    pub fn of_text(tag: TextTag) -> Option<Self> {
        tag.slot().map(|at| Self::TEXTS[at])
    }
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
                FilterField::Artist => values.iter().any(|v| artist_has(fields.artist, v, fold)),
                FilterField::AlbumArtist => values
                    .iter()
                    .any(|v| artist_has(fields.album_artist, v, fold)),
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
                // Fields only the projection holds.
                _ => false,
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

/// The scanner joins several composers with "; ", and a name can hold commas of its own. Text
/// tags and custom tags are joined and split the same way.
pub fn composer_items(s: &str) -> impl Iterator<Item = &str> {
    s.split(';').map(str::trim).filter(|item| !item.is_empty())
}

pub fn composer_has(s: &str, pick: &str, fold: bool) -> bool {
    if pick.is_empty() {
        return composer_items(s).next().is_none();
    }

    composer_items(s).any(|item| crate::value_eq(item, pick, fold))
}

/// Whether an artist value is `pick` or holds it. An album goes by its whole album artist, so
/// the joined value is a pick as well.
pub fn artist_has(s: &str, pick: &str, fold: bool) -> bool {
    crate::value_eq(s, pick, fold)
        || (s.contains(';')
            && crate::text_tags::list_parts(s)
                .iter()
                .any(|name| crate::value_eq(name, pick, fold)))
}

pub(super) fn blank_comments() -> SymTable {
    SymTable {
        strings: vec![String::new()],
        lower: vec![String::new()],
        sort: Vec::new(),
        sort_lower: Vec::new(),
        elsewhere: Vec::new(),
        parts: HashMap::new(),
    }
}

pub(super) fn folder_in_subtree(folder: &str, pick: &str) -> bool {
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

pub(super) fn year_strings() -> &'static Arena {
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

pub(super) fn source_hit(source: &str, needle_folded: &str) -> bool {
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
        if t.field.is_some_and(|f| {
            f.numeric()
                || matches!(
                    f,
                    QueryField::Comment
                        | QueryField::Composer
                        | QueryField::OriginalYear
                        | QueryField::FileName
                        | QueryField::Lyrics
                        | QueryField::Text(_)
                        | QueryField::Custom(_)
                )
        }) {
            return false;
        }
        if matches!(t.mode, TermMode::Absent | TermMode::Present) {
            let empty = match t.field {
                Some(QueryField::Title) => fields.title.is_empty(),
                Some(QueryField::Artist) => fields.artist.is_empty(),
                Some(QueryField::AlbumArtist) => fields.album_artist.is_empty(),
                Some(QueryField::Album) => fields.album.is_empty(),
                Some(QueryField::Genre) => fields.genre.is_empty(),
                Some(QueryField::Year) => fields.year == 0,
                _ => return false,
            };
            return empty == (t.mode == TermMode::Absent);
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
            Some(QueryField::Folder) if t.whole => {
                in_folder(&crate::fold::fold(&fields.folder()), &t.needle)
            }
            Some(QueryField::Folder) => contains_fold(&fields.folder(), &t.needle),
            Some(QueryField::Codec) => contains_fold(fields.codec, &t.needle),
            Some(QueryField::Source) => source_hit(fields.source, &t.needle),
            Some(QueryField::Year) => fields.year.to_string().contains(t.needle.as_str()),
            Some(
                QueryField::Rating
                | QueryField::Plays
                | QueryField::LastPlayed
                | QueryField::Added
                | QueryField::Modified
                | QueryField::Intake
                | QueryField::Lyrics
                | QueryField::Comment
                | QueryField::Composer
                | QueryField::OriginalYear
                | QueryField::TrackNo
                | QueryField::DiscNo
                | QueryField::Length
                | QueryField::Bitrate
                | QueryField::SampleRate
                | QueryField::BitDepth
                | QueryField::Bpm
                | QueryField::FileName
                | QueryField::Text(_)
                | QueryField::Custom(_),
            ) => false,
        };
        hit != t.negated()
    })
}
