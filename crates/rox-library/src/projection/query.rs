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
    /// One of `TextTag::SHOWN`.
    Text(crate::text_tags::TextTag),
}

impl QueryField {
    /// The field a search names `name`, in lower case.
    pub fn named(name: &str) -> Option<QueryField> {
        QUERY_FIELDS
            .iter()
            .find(|(known, _)| *known == name)
            .map(|&(_, field)| field)
    }

    /// The name a search gives the field.
    pub fn name(self) -> &'static str {
        QUERY_FIELDS
            .iter()
            .find(|(_, field)| *field == self)
            .map_or("", |(name, _)| name)
    }

    pub fn text(self) -> Option<crate::text_tags::TextTag> {
        match self {
            QueryField::Text(tag) => Some(tag),
            _ => None,
        }
    }

    pub fn numeric(self) -> bool {
        matches!(
            self,
            QueryField::Rating | QueryField::Plays | QueryField::LastPlayed | QueryField::Added
        )
    }

    pub fn absence(self) -> bool {
        !matches!(
            self,
            QueryField::Folder | QueryField::Codec | QueryField::Source | QueryField::Added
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
];

/// Every field a search names, the shown text tags after the rest.
pub static QUERY_FIELDS: std::sync::LazyLock<Vec<(&'static str, QueryField)>> =
    std::sync::LazyLock::new(|| {
        let texts =
            crate::text_tags::TextTag::SHOWN.map(|tag| (tag.query_name(), QueryField::Text(tag)));

        NAMED_FIELDS.iter().copied().chain(texts).collect()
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
pub(super) fn pinned(body: &str) -> Option<(QueryField, &str)> {
    let (name, value) = body.split_once(':')?;
    if name.contains('"') {
        return None;
    }

    QueryField::named(&name.to_lowercase()).map(|field| (field, value))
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

/// What one token asks for, or none when it has nothing to match.
pub(super) fn term(raw: &str) -> Option<Term> {
    let pin = |body: &str, mode: TermMode| -> Option<Term> {
        let (field, value) = pinned(body)?;
        let folder = (field == QueryField::Folder)
            .then(|| whole_folder(value))
            .flatten();
        let needle = match &folder {
            Some(path) => folder_needle(path),
            None => crate::fold::fold(&unquoted(value)),
        };
        let num = field.numeric().then(|| parse_num(&needle));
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
    let absent = |body: &str| -> Option<Term> {
        let field = QueryField::named(&body.to_lowercase()).filter(|field| field.absence())?;

        Some(Term {
            field: Some(field),
            needle: String::new(),
            num: None,
            mode: TermMode::Absent,
            whole: false,
        })
    };

    let named = match raw.strip_prefix('-') {
        Some(body) => pin(body, TermMode::Exclude).or_else(|| absent(body)),
        None => pin(raw, TermMode::Match),
    };
    let term = named.unwrap_or_else(|| Term {
        field: None,
        needle: crate::fold::fold(&unquoted(raw)),
        num: None,
        mode: TermMode::Match,
        whole: false,
    });

    (term.mode == TermMode::Absent || !term.needle.is_empty()).then_some(term)
}

pub fn parse_query(query: &str) -> Vec<Term> {
    tokens(query).into_iter().filter_map(term).collect()
}
