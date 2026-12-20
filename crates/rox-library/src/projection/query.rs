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

pub struct Term {
    pub field: Option<QueryField>,
    pub needle: String,
    pub num: Option<NumTerm>,
    pub mode: TermMode,
}

impl Term {
    pub(super) fn negated(&self) -> bool {
        self.mode == TermMode::Exclude
    }
}

pub fn parse_query(query: &str) -> Vec<Term> {
    let mut tokens: Vec<String> = Vec::new();
    let mut token = String::new();
    let mut in_quotes = false;
    for c in query.chars() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                token.push(c);
            }
            c if c.is_whitespace() && !in_quotes => {
                if !token.is_empty() {
                    tokens.push(std::mem::take(&mut token));
                }
            }
            c => token.push(c),
        }
    }
    if !token.is_empty() {
        tokens.push(token);
    }

    let strip = |s: &str| -> String { s.chars().filter(|&c| c != '"').collect() };
    let pin = |body: &str, mode: TermMode| -> Option<Term> {
        let i = body.find(':')?;
        let name = &body[..i];
        if name.contains('"') {
            return None;
        }
        let name = name.to_lowercase();
        let &(_, field) = QUERY_FIELDS.iter().find(|(n, _)| *n == name)?;
        let needle = crate::fold::fold(&strip(&body[i + 1..]));
        let num = field.numeric().then(|| parse_num(&needle));
        if matches!(num, Some(None)) {
            return None;
        }
        Some(Term {
            field: Some(field),
            needle,
            num: num.flatten(),
            mode,
        })
    };
    tokens
        .iter()
        .map(|raw| {
            match raw.strip_prefix('-') {
                Some(body) => {
                    if let Some(term) = pin(body, TermMode::Exclude) {
                        return term;
                    }
                    let name = body.to_lowercase();
                    if let Some(&(_, field)) = QUERY_FIELDS.iter().find(|(n, _)| *n == name)
                        && field.absence()
                    {
                        return Term {
                            field: Some(field),
                            needle: String::new(),
                            num: None,
                            mode: TermMode::Absent,
                        };
                    }
                }
                None => {
                    if let Some(term) = pin(raw, TermMode::Match) {
                        return term;
                    }
                }
            }
            Term {
                field: None,
                needle: crate::fold::fold(&strip(raw)),
                num: None,
                mode: TermMode::Match,
            }
        })
        .filter(|t| t.mode == TermMode::Absent || !t.needle.is_empty())
        .collect()
}
