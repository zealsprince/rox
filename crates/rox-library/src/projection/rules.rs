//! A query as a list of rules, each a field, an operator and a value, for an editor that
//! builds one from dropdowns. The query text stays what is stored and searched: a rule prints
//! one term of it, and a query reads back as rules only when those print the same terms.

use super::query::{
    full_path, number_text, pinned, read_number, term, tokens, unquoted, whole_folder,
};
use super::{NumOp, QueryField, TermMode};

/// How a rule compares. Each is one of the parser's modes, so a negated comparison stays
/// negated: `-lastplayed:<200d` keeps a track never played and `lastplayed:>=200d` drops it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleOp {
    Has,
    HasNot,
    /// In one folder, or in any folder inside it.
    Within,
    NotWithin,
    Absent,
    Present,
    Num(NumOp),
    NumNot(NumOp),
}

impl RuleOp {
    /// Whether the rule needs a value beside the operator.
    pub fn takes_value(self) -> bool {
        !matches!(self, RuleOp::Absent | RuleOp::Present)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// No field matches the text a bare word does.
    pub field: Option<QueryField>,
    pub op: RuleOp,
    pub value: String,
}

/// Words a query is often written with that it only reads as text. A rule quotes them, so
/// they stay the text they were typed as.
pub(super) const JOINS: [&str; 3] = ["and", "or", "not"];

/// Whether a field counts days.
pub fn counts_days(field: QueryField) -> bool {
    matches!(
        field,
        QueryField::LastPlayed | QueryField::Added | QueryField::Modified | QueryField::Intake
    )
}

/// The operators a field offers, the first being the one a new rule starts on.
pub fn rule_ops(field: Option<QueryField>) -> &'static [RuleOp] {
    use RuleOp::*;

    let Some(field) = field else {
        return &[Has];
    };

    match field {
        QueryField::LastPlayed | QueryField::Modified | QueryField::Intake => {
            &[Num(NumOp::Lt), NumNot(NumOp::Lt), Num(NumOp::Gt), Absent]
        }

        QueryField::Added => &[Num(NumOp::Lt), NumNot(NumOp::Lt), Num(NumOp::Gt)],

        QueryField::Folder => &[Within, NotWithin, Has, HasNot],

        QueryField::Lyrics => &[Present, Absent],

        field if field.numeric() => &[
            Num(NumOp::Ge),
            Num(NumOp::Le),
            Num(NumOp::Gt),
            Num(NumOp::Lt),
            Num(NumOp::Eq),
            NumNot(NumOp::Eq),
            Absent,
        ],

        field if field.absence() => &[Has, HasNot, Absent],

        _ => &[Has, HasNot],
    }
}

fn sign(op: NumOp) -> &'static str {
    match op {
        NumOp::Eq => "",
        NumOp::Lt => "<",
        NumOp::Le => "<=",
        NumOp::Gt => ">",
        NumOp::Ge => ">=",
    }
}

impl Rule {
    /// The term the rule stands for, or none while it has no value to search. A number that
    /// isn't one gives none too: printed, it would turn into text that matches nothing. So does
    /// a folder without its full path.
    pub fn print(&self) -> Option<String> {
        let hyphen = match self.op {
            RuleOp::Has | RuleOp::Within | RuleOp::Num(_) | RuleOp::Present => "",
            RuleOp::HasNot | RuleOp::NotWithin | RuleOp::NumNot(_) | RuleOp::Absent => "-",
        };

        match self.op {
            RuleOp::Absent => self
                .field
                .filter(|field| field.absence())
                .map(|field| format!("-{}", field.name())),

            RuleOp::Present => self
                .field
                .filter(|field| field.absence())
                .map(|field| format!("has:{}", field.name())),

            RuleOp::Num(op) | RuleOp::NumNot(op) => {
                let field = self.field.filter(|field| field.numeric())?;
                let value = self.number()?;
                let value = number_text(field, value);
                let unit = if counts_days(field) { "d" } else { "" };

                Some(format!(
                    "{hyphen}{}:{}{value}{unit}",
                    field.name(),
                    sign(op)
                ))
            }

            RuleOp::Within | RuleOp::NotWithin => {
                let field = self.field.filter(|field| *field == QueryField::Folder)?;
                let path = unquoted(&self.value);

                full_path(&path).then(|| format!("{hyphen}{}:={}", field.name(), quoted(&path)))
            }

            RuleOp::Has | RuleOp::HasNot => {
                let value = unquoted(&self.value);
                if value.trim().is_empty() {
                    return None;
                }

                match self.field {
                    // In quotes the sign is a character of the path.
                    Some(QueryField::Folder) if value.starts_with('=') => {
                        Some(format!("{hyphen}folder:\"{value}\""))
                    }
                    Some(field) => Some(format!("{hyphen}{}:{}", field.name(), quoted(&value))),
                    None if self.op == RuleOp::HasNot => None,
                    None => Some(free(&value)),
                }
            }
        }
    }

    /// The value as the number a comparison takes.
    pub fn number(&self) -> Option<i64> {
        read_number(self.field?, self.value.trim())
    }

    /// The rule one token stands for, whether or not a field offers its operator.
    fn read(raw: &str) -> Option<Rule> {
        let term = term(raw)?;
        let body = match term.mode {
            TermMode::Match | TermMode::Present => raw,
            TermMode::Exclude | TermMode::Absent => &raw[1..],
        };
        let typed = match term.field {
            Some(_) => pinned(body).map_or("", |(_, value)| value),
            None => body,
        };

        let number = |value: i64| match term.field {
            Some(field) => number_text(field, value),
            None => value.to_string(),
        };

        let (op, value) = match (term.mode, term.num) {
            (TermMode::Absent, _) => (RuleOp::Absent, String::new()),
            (TermMode::Present, _) => (RuleOp::Present, String::new()),
            (TermMode::Match, Some(num)) => (RuleOp::Num(num.op), number(num.value)),
            (TermMode::Exclude, Some(num)) => (RuleOp::NumNot(num.op), number(num.value)),
            (TermMode::Match, None) if term.whole => (RuleOp::Within, whole_folder(typed)?),
            (TermMode::Exclude, None) if term.whole => (RuleOp::NotWithin, whole_folder(typed)?),
            (TermMode::Match, None) => (RuleOp::Has, unquoted(typed)),
            (TermMode::Exclude, None) => (RuleOp::HasNot, unquoted(typed)),
        };

        Some(Rule {
            field: term.field,
            op,
            value,
        })
    }
}

fn quoted(value: &str) -> String {
    if value.chars().any(char::is_whitespace) {
        format!("\"{value}\"")
    } else {
        value.to_string()
    }
}

/// A value with no field, in quotes when it would read as a field, an exclusion or a joining
/// word without them.
fn free(value: &str) -> String {
    let reads_otherwise = value.contains(':')
        || value.starts_with('-')
        || JOINS.contains(&value.to_lowercase().as_str());

    if reads_otherwise {
        format!("\"{value}\"")
    } else {
        quoted(value)
    }
}

/// The query the rules stand for. A rule with no value is left out.
pub fn print_rules(rules: &[Rule]) -> String {
    let terms: Vec<String> = rules.iter().filter_map(Rule::print).collect();
    terms.join(" ")
}

/// `query` as rules that search for exactly what it does, or the first token none can stand
/// for.
pub fn rules_of(query: &str) -> Result<Vec<Rule>, String> {
    let mut rules = Vec::new();

    for raw in tokens(query) {
        let Some(asked) = term(raw) else {
            continue;
        };

        let rule = Rule::read(raw).filter(|rule| {
            let printed = rule.print().and_then(|text| term(&text));
            rule_ops(rule.field).contains(&rule.op)
                && printed.is_some_and(|printed| printed.same(&asked))
        });

        rules.push(rule.ok_or_else(|| raw.to_string())?);
    }

    Ok(rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::{QUERY_FIELDS, parse_query};

    fn fields() -> impl Iterator<Item = Option<QueryField>> {
        std::iter::once(None).chain(QUERY_FIELDS.iter().map(|&(_, field)| Some(field)))
    }

    fn rule(field: QueryField, op: RuleOp, value: &str) -> Rule {
        Rule {
            field: Some(field),
            op,
            value: value.into(),
        }
    }

    fn same_terms(a: &str, b: &str) -> bool {
        let (a, b) = (parse_query(a), parse_query(b));
        a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a.same(b))
    }

    #[test]
    fn every_rule_reads_back_as_it_was_written() {
        let texts = [
            "rock",
            "Daft Punk",
            " led ",
            "ac:dc",
            "artist:x",
            "-year",
            "-genre:rock",
            "OR",
            "not",
            "Beyoncé",
            "Straße",
            "米津玄師",
            ">1990",
            "200",
            r"D:\Music\Jazz Fusion",
            "/srv/music/Jazz",
            "a\u{a0}b",
            "=/srv/music",
            "=b",
        ];
        let folders = [
            "/",
            "/srv/music/Jazz",
            "/srv/music/Smooth Jazz/",
            r"D:\",
            r"D:\Music\Jazz Fusion",
            r"\\nas\music",
        ];

        for field in fields() {
            for &op in rule_ops(field) {
                let values: &[&str] = match op {
                    RuleOp::Absent | RuleOp::Present => &[""],
                    RuleOp::Num(_) | RuleOp::NumNot(_) => &["0", "5", "200"],
                    RuleOp::Within | RuleOp::NotWithin => &folders,
                    RuleOp::Has | RuleOp::HasNot => &texts,
                };

                for value in values {
                    // A number prints the way its field writes one, so it's typed that way here.
                    let value = match (op, field) {
                        (RuleOp::Num(_) | RuleOp::NumNot(_), Some(field)) => {
                            number_text(field, read_number(field, value).unwrap())
                        }
                        _ => value.to_string(),
                    };
                    let rule = Rule { field, op, value };
                    let text = rule.print().expect("a rule with a value prints");

                    assert_eq!(parse_query(&text).len(), 1, "{text} is one term");
                    assert_eq!(rules_of(&text), Ok(vec![rule]), "{text}");
                }
            }
        }
    }

    #[test]
    fn a_query_and_its_rules_ask_for_the_same_terms() {
        let queries = [
            "",
            "   ",
            "stronger daft punk",
            r#"stronger artist:"Daft Punk" ac:dc year:199"#,
            r#"folder:"D:\Music\Jazz" -lastplayed:<200d"#,
            "rating:=5 rating:>=4 plays:0 -plays:0",
            r#"rating:">= 4" added:<90"#,
            "-genre:rock -genre -lastplayed -rating",
            "ARTIST:Air -Title:live",
            r#"da"ft pu"nk title:"#,
            "rating:great year:>1990 -stronger -added",
            r#"artist:"unclosed quote here"#,
            r#"a "OR" b OR c"#,
            r#"folder:=/srv/music -folder:="/srv/music/Smooth Jazz/" folder:=jazz"#,
            r#"folder:"=/srv/music" folder:=D:\Mu"sic"#,
        ];

        for query in queries {
            let rules = rules_of(query).unwrap_or_else(|raw| panic!("{query}: no rule for {raw}"));
            let printed = print_rules(&rules);

            assert!(same_terms(query, &printed), "{query} printed as {printed}");
            assert_eq!(rules_of(&printed), Ok(rules), "{query} settles in one pass");
        }
    }

    #[test]
    fn a_term_no_rule_can_stand_for_is_named() {
        for raw in [
            "lastplayed:>=200d",
            "lastplayed:<=30",
            "lastplayed:5",
            "-lastplayed:>90d",
            "-rating:>=4",
            "added:=5",
            r#"artist:" ""#,
        ] {
            let query = format!("genre:rock {raw} air");
            assert_eq!(rules_of(&query), Err(raw.to_string()), "{raw}");
        }
    }

    #[test]
    fn a_value_keeps_its_spelling() {
        let rules = rules_of(r#"artist:"Beyoncé" folder:D:\Music"#).unwrap();

        assert_eq!(rules[0].value, "Beyoncé");
        assert_eq!(rules[1].value, r"D:\Music");
    }

    #[test]
    fn the_request_prints_the_exclusion_that_keeps_tracks_never_played() {
        let rules = [
            rule(QueryField::Folder, RuleOp::Within, r"D:\Music\Smooth Jazz"),
            rule(QueryField::LastPlayed, RuleOp::NumNot(NumOp::Lt), "200"),
        ];

        assert_eq!(
            print_rules(&rules),
            r#"folder:="D:\Music\Smooth Jazz" -lastplayed:<200d"#
        );
    }

    #[test]
    fn a_rule_with_nothing_to_search_prints_nothing() {
        for value in ["", "  ", "abc", "-3", "4.5", "<5", "99999999999999999999"] {
            let rating = rule(QueryField::Rating, RuleOp::Num(NumOp::Ge), value);
            assert_eq!(rating.print(), None, "{value}");
        }
        for value in ["", "  ", "\"", "\" \""] {
            assert_eq!(rule(QueryField::Artist, RuleOp::Has, value).print(), None);
        }

        for value in ["", "Jazz", "Music/Jazz", "D:Jazz", "=/music"] {
            let folder = rule(QueryField::Folder, RuleOp::Within, value);
            assert_eq!(folder.print(), None, "{value}");
        }

        let any = Rule {
            field: None,
            op: RuleOp::HasNot,
            value: "live".into(),
        };
        assert_eq!(any.print(), None, "a bare word has no exclusion");
        assert_eq!(rule(QueryField::Folder, RuleOp::Absent, "").print(), None);
    }

    #[test]
    fn a_quote_in_a_value_is_dropped_as_the_parser_drops_it() {
        let rule = rule(QueryField::Title, RuleOp::Has, "12\" Mix");
        assert_eq!(rule.print().as_deref(), Some(r#"title:"12 Mix""#));
    }
}
