use crate::extra_tags::{CustomTag, ExtraTag};
use crate::text_tags::TextTag;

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
    /// The original release date's year, the tag alone.
    OriginalYear,
    Folder,
    Codec,
    Source,
    Comment,
    Composer,
    Rating,
    Plays,
    LastPlayed,
    Added,
    /// The file's modified date, in days ago.
    Modified,
    /// The date the track came in, in days ago.
    Intake,
    /// Whether the track has any. Their text isn't searched.
    Lyrics,
    TrackNo,
    DiscNo,
    /// In seconds.
    Length,
    Bitrate,
    /// In hertz. A search types it in kilohertz.
    SampleRate,
    BitDepth,
    Bpm,
    FileName,
    Text(TextTag),
    /// A tag rox keeps no field for, by the name the files give it.
    Custom(CustomTag),
}

impl QueryField {
    /// The field a search names `name`, in lower case.
    pub fn named(name: &str) -> Option<QueryField> {
        if let Some(tag) = CustomTag::typed(name) {
            return Some(QueryField::Custom(tag));
        }

        QUERY_FIELDS
            .iter()
            .find(|(known, _)| *known == name)
            .map(|&(_, field)| field)
    }

    /// The name a search gives the field.
    pub fn name(self) -> &'static str {
        if let QueryField::Custom(tag) = self {
            return tag.name();
        }

        QUERY_FIELDS
            .iter()
            .find(|(_, field)| *field == self)
            .map_or("", |(name, _)| name)
    }

    pub fn text(self) -> Option<TextTag> {
        match self {
            QueryField::Text(tag) => Some(tag),
            _ => None,
        }
    }

    /// The tag, for a field with no projection column of its own.
    pub fn extra(self) -> Option<ExtraTag> {
        match self {
            QueryField::Text(tag) => ExtraTag::of_text(tag),
            QueryField::Custom(tag) => Some(ExtraTag::Custom(tag)),
            _ => None,
        }
    }

    pub fn numeric(self) -> bool {
        self.measured()
            || matches!(
                self,
                QueryField::Rating
                    | QueryField::Plays
                    | QueryField::LastPlayed
                    | QueryField::Added
                    | QueryField::Modified
                    | QueryField::Intake
            )
    }

    /// A number the file states. Zero there means it has none, so a comparison skips it.
    pub fn measured(self) -> bool {
        matches!(
            self,
            QueryField::TrackNo
                | QueryField::DiscNo
                | QueryField::Length
                | QueryField::Bitrate
                | QueryField::SampleRate
                | QueryField::BitDepth
                | QueryField::Bpm
        )
    }

    pub fn absence(self) -> bool {
        !matches!(
            self,
            QueryField::Folder
                | QueryField::FileName
                | QueryField::Codec
                | QueryField::Source
                | QueryField::Added
        )
    }
}

const NAMED_FIELDS: &[(&str, QueryField)] = &[
    ("title", QueryField::Title),
    ("artist", QueryField::Artist),
    ("albumartist", QueryField::AlbumArtist),
    ("album", QueryField::Album),
    ("genre", QueryField::Genre),
    ("year", QueryField::Year),
    ("originalyear", QueryField::OriginalYear),
    ("folder", QueryField::Folder),
    ("codec", QueryField::Codec),
    ("source", QueryField::Source),
    ("comment", QueryField::Comment),
    ("composer", QueryField::Composer),
    ("rating", QueryField::Rating),
    ("plays", QueryField::Plays),
    ("lastplayed", QueryField::LastPlayed),
    ("added", QueryField::Added),
    ("modified", QueryField::Modified),
    ("intake", QueryField::Intake),
    ("lyrics", QueryField::Lyrics),
    ("track", QueryField::TrackNo),
    ("disc", QueryField::DiscNo),
    ("length", QueryField::Length),
    ("bpm", QueryField::Bpm),
    ("bitrate", QueryField::Bitrate),
    ("samplerate", QueryField::SampleRate),
    ("bitdepth", QueryField::BitDepth),
    ("filename", QueryField::FileName),
];

/// Every field a search names, the text tags after the rest. A custom tag has a name of its own
/// form, `tag:mood`, and isn't listed.
pub static QUERY_FIELDS: std::sync::LazyLock<Vec<(&'static str, QueryField)>> =
    std::sync::LazyLock::new(|| {
        let texts = TextTag::SHOWN.into_iter().chain(TextTag::STORED);

        NAMED_FIELDS
            .iter()
            .copied()
            .chain(texts.map(|tag| (tag.query_name(), QueryField::Text(tag))))
            .collect()
    });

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

pub(super) const NUM_NEVER: NumTerm = NumTerm {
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

/// `digits` as the number `field` compares: minutes and seconds for a length, kilohertz for a
/// sample rate, a whole number for the rest.
pub(super) fn read_number(field: QueryField, digits: &str) -> Option<i64> {
    let whole = |digits: &str| -> Option<i64> {
        let plain = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
        plain.then(|| digits.parse().ok()).flatten()
    };

    match field {
        QueryField::Length => digits.split(':').try_fold(0i64, |total, part| {
            total.checked_mul(60)?.checked_add(whole(part)?)
        }),

        QueryField::SampleRate => match digits.split_once('.') {
            Some((khz, rest)) if rest.len() <= 3 => whole(khz)?
                .checked_mul(1000)?
                .checked_add(whole(&format!("{rest:0<3}"))?),

            Some(_) => None,

            // Nothing is recorded under a kilohertz, so a rate that large is already in hertz.
            None => whole(digits).map(|rate| if rate < 1000 { rate * 1000 } else { rate }),
        },

        _ => whole(digits),
    }
}

/// `value` as `read_number` takes it.
pub(super) fn number_text(field: QueryField, value: i64) -> String {
    match field {
        QueryField::Length if value >= 3600 => {
            format!("{}:{:02}:{:02}", value / 3600, value / 60 % 60, value % 60)
        }

        QueryField::Length => format!("{}:{:02}", value / 60, value % 60),

        QueryField::SampleRate if value % 1000 == 0 => (value / 1000).to_string(),

        QueryField::SampleRate => {
            let khz = format!("{}.{:03}", value / 1000, value % 1000);
            khz.trim_end_matches('0').to_string()
        }

        _ => value.to_string(),
    }
}

fn parse_num(field: QueryField, value: &str) -> Option<NumTerm> {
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

    read_number(field, digits).map(|value| NumTerm { op, value })
}

pub(super) fn rating_stars(value: u8) -> i64 {
    crate::rating::stars(value).into()
}

pub(super) fn now_secs() -> i64 {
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
    /// The field has a value, whatever it is.
    Present,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    pub field: Option<QueryField>,
    pub needle: String,
    pub num: Option<NumTerm>,
    pub mode: TermMode,
    /// The needle is one whole folder, as [`folder_needle`] writes it, rather than a part of a
    /// path.
    pub whole: bool,
}

impl Term {
    pub(super) fn negated(&self) -> bool {
        self.mode == TermMode::Exclude
    }

    /// Whether both ask for the same thing. `rating:=5` and `rating:5` spell one comparison
    /// two ways, so a number's spelling doesn't count.
    pub(super) fn same(&self, other: &Term) -> bool {
        self.field == other.field
            && self.mode == other.mode
            && self.whole == other.whole
            && self.num == other.num
            && (self.num.is_some() || self.needle == other.needle)
    }
}

/// `query` cut on whitespace outside double quotes, each token as it was typed.
pub(super) fn tokens(query: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let mut start = None;
    let mut in_quotes = false;

    for (i, c) in query.char_indices() {
        if c == '"' {
            in_quotes = !in_quotes;
        }

        if c.is_whitespace() && !in_quotes {
            if let Some(start) = start.take() {
                tokens.push(&query[start..i]);
            }
        } else {
            start.get_or_insert(i);
        }
    }

    tokens.extend(start.map(|start| &query[start..]));
    tokens
}

pub(super) fn unquoted(text: &str) -> String {
    text.chars().filter(|&c| c != '"').collect()
}

/// The field a token names before its colon, and what follows it. A quote in the name makes
/// the token text.
pub fn pinned(body: &str) -> Option<(QueryField, &str)> {
    if let Some((name, value)) = split_custom(body) {
        return CustomTag::typed(name).map(|tag| (QueryField::Custom(tag), value));
    }

    let (name, value) = body.split_once(':')?;
    if name.contains('"') {
        return None;
    }

    QueryField::named(&name.to_lowercase()).map(|field| (field, value))
}

/// A custom tag's term cut into `tag:mood` and its value.
fn split_custom(body: &str) -> Option<(&str, &str)> {
    let named = body
        .get(..4)
        .filter(|prefix| prefix.eq_ignore_ascii_case("tag:"))
        .map(|_| &body[4..])?;
    let ends = match named.strip_prefix('"') {
        Some(quoted) => quoted.find('"')? + 2,
        None => named.find(':')?,
    };

    let value = named[ends..].strip_prefix(':')?;
    Some((&body[..4 + ends], value))
}

/// Where a path came from, by how it starts: a slash, or a drive or a share.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PathStyle {
    Posix,
    Windows,
}

fn path_style(path: &str) -> Option<PathStyle> {
    if path.starts_with('/') {
        return Some(PathStyle::Posix);
    }

    let bytes = path.as_bytes();
    let drive = bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':')
        && matches!(bytes.get(2), None | Some(b'\\' | b'/'));
    let share = path
        .strip_prefix(r"\\")
        .is_some_and(|share| share.starts_with(|c| c != '\\'));

    (drive || share).then_some(PathStyle::Windows)
}

/// Whether `path` names a folder from the root down, which a whole folder match needs.
pub fn full_path(path: &str) -> bool {
    path_style(path).is_some()
}

/// The folder a term matches whole, when its value asks for one: an equals sign, then a full
/// path. Without a full path, or with the sign in quotes, the value is a part of a path that
/// happens to start with the sign.
pub(super) fn whole_folder(value: &str) -> Option<String> {
    let path = unquoted(value.strip_prefix('=')?);
    full_path(&path).then_some(path)
}

/// `path` folded, with one separator at its end however it was typed.
fn folder_needle(path: &str) -> String {
    let folded = crate::fold::fold(path);

    match path_style(path) {
        Some(PathStyle::Windows) => {
            let folded = folded.replace('/', r"\");
            format!(r"{}\", folded.trim_end_matches('\\'))
        }
        _ => format!("{}/", folded.trim_end_matches('/')),
    }
}

/// Whether `folder` is the one `needle` names or is somewhere inside it. Both are folded. A
/// track that isn't a local file has no folder and is in none.
pub(super) fn in_folder(folder: &str, needle: &str) -> bool {
    if folder.is_empty() {
        return false;
    }

    if needle.starts_with('/') {
        return within(folder, needle, '/');
    }

    within(&folder.replace('/', r"\"), needle, '\\')
}

fn within(folder: &str, needle: &str, separator: char) -> bool {
    needle
        .strip_suffix(separator)
        .and_then(|named| folder.strip_prefix(named))
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(separator))
}

/// The field a `has:` term names.
pub(super) fn present(body: &str) -> Option<QueryField> {
    let name = body
        .get(..4)
        .filter(|prefix| prefix.eq_ignore_ascii_case("has:"))
        .map(|_| &body[4..])?;

    QueryField::named(&name.to_lowercase()).filter(|field| field.absence())
}

/// What one token asks for, or none when it has nothing to match.
pub(super) fn term(raw: &str) -> Option<Term> {
    let pin = |body: &str, mode: TermMode| -> Option<Term> {
        let (field, value) = pinned(body).filter(|(field, _)| *field != QueryField::Lyrics)?;
        let folder = (field == QueryField::Folder)
            .then(|| whole_folder(value))
            .flatten();
        let needle = match &folder {
            Some(path) => folder_needle(path),
            None => crate::fold::fold(&unquoted(value)),
        };
        let num = field.numeric().then(|| parse_num(field, &needle));
        if matches!(num, Some(None)) {
            return None;
        }

        Some(Term {
            field: Some(field),
            needle,
            num: num.flatten(),
            mode,
            whole: folder.is_some(),
        })
    };
    let bare = |field: QueryField, mode: TermMode| Term {
        field: Some(field),
        needle: String::new(),
        num: None,
        mode,
        whole: false,
    };
    let absent = |body: &str| {
        QueryField::named(&body.to_lowercase())
            .filter(|field| field.absence())
            .or_else(|| present(body))
            .map(|field| bare(field, TermMode::Absent))
    };

    let named = match raw.strip_prefix('-') {
        Some(body) => pin(body, TermMode::Exclude).or_else(|| absent(body)),
        None => pin(raw, TermMode::Match)
            .or_else(|| present(raw).map(|field| bare(field, TermMode::Present))),
    };
    let term = named.unwrap_or_else(|| Term {
        field: None,
        needle: crate::fold::fold(&unquoted(raw)),
        num: None,
        mode: TermMode::Match,
        whole: false,
    });

    let valueless = matches!(term.mode, TermMode::Absent | TermMode::Present);
    (valueless || !term.needle.is_empty()).then_some(term)
}

pub fn parse_query(query: &str) -> Vec<Term> {
    tokens(query).into_iter().filter_map(term).collect()
}
