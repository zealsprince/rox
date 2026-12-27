//! The mistakes a query can hold without failing: a term the language has no meaning for is
//! searched as plain text, which mostly finds nothing.

use super::query::{full_path, pinned, present, term, tokens, unquoted};
use super::rules::{JOINS, counts_days};
use super::{QueryField, Term};

/// What a query says that it doesn't mean, with the words that say it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slip {
    /// A prefix that names no field.
    Unknown(String),
    /// A date compared with something other than a count of days.
    Days(String),
    /// A number field compared with something else.
    Number {
        term: String,
        field: &'static str,
    },
    /// More stars than there are.
    Stars,
    /// A year compared as a number, where years match by their digits.
    Year,
    /// An equals sign on a folder that isn't followed by its full path, or that is in quotes,
    /// where it's a character of the path to look for.
    Folder,
    /// Text looked for in the lyrics, which a search can only ask whether a track has.
    Lyrics(String),
    /// A unit written after a count of days.
    Unit(String),
    Or(String),
    And(String),
    Not(String),
    /// A hyphen on a word, which excludes nothing.
    Hyphen(String),
}

const STARS: i64 = 5;

const UNITS: [&str; 9] = [
    "d", "day", "days", "week", "weeks", "month", "months", "year", "years",
];

/// The first mistake in `query`. The token still being typed at its end is left alone until
/// it can't turn into a term that works.
pub fn slip(query: &str) -> Option<Slip> {
    let tokens = tokens(query);
    let ended = query.ends_with(char::is_whitespace);

    (0..tokens.len()).find_map(|at| {
        let typing = !ended && at + 1 == tokens.len();
        slip_at(&tokens, at, typing)
    })
}

fn slip_at(tokens: &[&str], at: usize, typing: bool) -> Option<Slip> {
    let raw = tokens[at];
    let body = raw.strip_prefix('-').unwrap_or(raw);

    if let Some((field, value)) = pinned(body) {
        return field_slip(raw, field, value, typing);
    }

    // A custom tag is only a field once its own name has a colon after it.
    if typing && body.to_lowercase().starts_with("tag:") {
        return None;
    }

    if present(body).is_some() || (typing && body.to_lowercase().starts_with("has:")) {
        return None;
    }

    if let Some((name, _)) = raw.split_once(':')
        && !name.contains('"')
        && !name.trim_start_matches('-').is_empty()
    {
        return Some(Slip::Unknown(name.to_lowercase()));
    }

    // Quotes say the words are meant as text.
    if raw.contains('"') {
        return None;
    }

    word_slip(tokens, at, typing)
}

fn field_slip(raw: &str, field: QueryField, value: &str, typing: bool) -> Option<Slip> {
    if matches!(field, QueryField::Year | QueryField::OriginalYear) {
        let compared = value.trim_matches('"').starts_with(['<', '>', '=']);
        return compared.then_some(Slip::Year);
    }

    if field == QueryField::Folder {
        return folder_slip(raw, value, typing);
    }

    if field == QueryField::Lyrics {
        return (!typing || !value.is_empty()).then(|| Slip::Lyrics(raw.to_string()));
    }

    if !field.numeric() {
        return None;
    }

    match term(raw).and_then(|term| term.num) {
        Some(num) => (field == QueryField::Rating && num.value > STARS).then_some(Slip::Stars),

        None if typing && matches!(value, "" | "<" | ">" | "=" | "<=" | ">=") => None,

        None if counts_days(field) => Some(Slip::Days(raw.to_string())),

        None => Some(Slip::Number {
            term: raw.to_string(),
            field: field.name(),
        }),
    }
}

fn folder_slip(raw: &str, value: &str, typing: bool) -> Option<Slip> {
    let loose = term(raw).is_some_and(|term| !term.whole);
    let text = unquoted(value);
    let path = text.strip_prefix('=').filter(|_| loose)?;

    let quoted_sign = value.starts_with('"');

    // A drive or a share takes a few characters to read as a full path.
    let started = path.len() < 2 || path.trim_start_matches('\\').is_empty();
    if typing && !quoted_sign && started {
        return None;
    }

    (!quoted_sign || full_path(path)).then_some(Slip::Folder)
}

fn word_slip(tokens: &[&str], at: usize, typing: bool) -> Option<Slip> {
    let raw = tokens[at];
    let word = raw.to_lowercase();
    let before = at.checked_sub(1).map(|at| tokens[at]);
    let after = tokens.get(at + 1).copied();

    let on_field = |token: Option<&str>| {
        token
            .and_then(term)
            .is_some_and(|term: Term| term.field.is_some())
    };

    // In small letters these are words in plenty of titles, so there they count only beside
    // a field.
    let shouted = JOINS.contains(&word.as_str()) && raw == raw.to_uppercase();
    let joins =
        before.is_some() && after.is_some() && (shouted || (on_field(before) && on_field(after)));

    match word.as_str() {
        "or" | "|" | "||" if joins => return Some(Slip::Or(raw.to_string())),
        "and" if joins => return Some(Slip::And(raw.to_string())),
        "not" if after.is_some() && (shouted || on_field(after)) => {
            return Some(Slip::Not(raw.to_string()));
        }
        _ => {}
    }

    let counted = before
        .filter(|before| !before.ends_with('d'))
        .and_then(term);
    if counted.is_some_and(|term| term.num.is_some() && term.field.is_some_and(counts_days))
        && UNITS.contains(&word.as_str())
    {
        return Some(Slip::Unit(raw.to_string()));
    }

    let excluded = word.strip_prefix('-')?;
    let may_become_a_field = typing
        && super::QUERY_FIELDS
            .iter()
            .any(|(name, _)| name.starts_with(excluded));
    let absent = term(raw).is_some_and(|term| term.field.is_some());
    if absent || may_become_a_field || !excluded.starts_with(char::is_alphabetic) {
        return None;
    }

    Some(Slip::Hyphen(raw.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mistake_is_named() {
        let days = |term: &str| Some(Slip::Days(term.into()));
        let number = |term: &str, field| {
            Some(Slip::Number {
                term: term.into(),
                field,
            })
        };

        assert_eq!(slip("lastplayed:<200w"), days("lastplayed:<200w"));
        assert_eq!(slip("-added:<30days"), days("-added:<30days"));
        assert_eq!(slip("modified:<30days "), days("modified:<30days"));
        assert_eq!(slip("lastplayed: <200d"), days("lastplayed:"));
        assert_eq!(
            slip(r#"lastplayed:"last week""#),
            days(r#"lastplayed:"last week""#)
        );
        assert_eq!(slip("rating:great"), number("rating:great", "rating"));
        assert_eq!(slip("plays:many"), number("plays:many", "plays"));
        assert_eq!(slip("rating:>7"), Some(Slip::Stars));
        assert_eq!(slip("year:>1990"), Some(Slip::Year));
        for term in [
            "folder:=Jazz",
            "-folder:=Music/Jazz",
            r#"folder:"=/Music/My Jazz""#,
        ] {
            assert_eq!(slip(term), Some(Slip::Folder));
        }
        assert_eq!(slip("-originalyear:<=1990"), Some(Slip::Year));
        assert_eq!(
            slip("lastplayed:<200 days"),
            Some(Slip::Unit("days".into()))
        );
        assert_eq!(
            slip("genre:rock OR genre:jazz"),
            Some(Slip::Or("OR".into()))
        );
        assert_eq!(slip("rock OR jazz"), Some(Slip::Or("OR".into())));
        assert_eq!(
            slip("genre:rock or genre:jazz"),
            Some(Slip::Or("or".into()))
        );
        assert_eq!(
            slip("genre:rock || genre:jazz"),
            Some(Slip::Or("||".into()))
        );
        assert_eq!(
            slip("genre:rock AND plays:0"),
            Some(Slip::And("AND".into()))
        );
        assert_eq!(slip("NOT genre:rock"), Some(Slip::Not("NOT".into())));
        assert_eq!(slip("not genre:rock"), Some(Slip::Not("not".into())));
        assert_eq!(slip("-live"), Some(Slip::Hyphen("-live".into())));
        assert_eq!(slip("-folder "), Some(Slip::Hyphen("-folder".into())));
        assert_eq!(slip("ac:dc"), Some(Slip::Unknown("ac".into())));
        assert_eq!(slip("-ac:dc"), Some(Slip::Unknown("-ac".into())));
    }

    #[test]
    fn a_query_that_means_what_it_says_passes() {
        for query in [
            "",
            "stronger",
            "not afraid",
            "for better or worse",
            "Simon & Garfunkel",
            "OR",
            r#"rock "OR" jazz"#,
            r#""-live""#,
            r#"artist:"ac:dc""#,
            r#""a b:c d""#,
            "year:1997 rating:>=4 added:<90d folder:live",
            r#"rating:">= 4""#,
            "added:<30 jazz",
            "has:lyrics jazz",
            "-lyrics has:year",
            "has:",
            "lastplayed:<200d days",
            "composer:bach -composer:telemann -composer",
            r#"folder:"D:\Music\Jazz" -lastplayed:<200d"#,
            r#"folder:=/Music/Jazz -folder:="D:\Music\Jazz Fusion" folder:"=b""#,
            "- 1999",
        ] {
            assert_eq!(slip(query), None, "{query}");
        }
    }

    #[test]
    fn the_token_being_typed_is_left_alone() {
        for query in [
            "rating:",
            "lastplayed:<",
            "rating:>=",
            "folder:=",
            "folder:=D",
            r"folder:=\",
            r"folder:=\\",
            r#"folder:="/Mus"#,
            "-gen",
            "tag:",
            "-tag:moo",
            r#"tag:"album mo"#,
            "rock OR",
            "-",
        ] {
            assert_eq!(slip(query), None, "{query}");
        }

        assert!(slip("rating: ").is_some(), "a space ends the token");
        assert!(slip("tag:mood ").is_some());
        assert!(slip("lastplayed:< 200d").is_some());
    }
}
