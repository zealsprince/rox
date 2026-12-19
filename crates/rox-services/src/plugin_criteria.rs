use serde_json::{Map, Value, json};

use rox_library::fold::fold;
use rox_plugins::wire::{Entry, Node, NodeKind, Track};

pub const FIELDS: &[&str] = &["artist", "title", "album"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Artist,
    Title,
    Album,
}

impl Field {
    fn named(name: &str) -> Option<Field> {
        match name.to_ascii_lowercase().as_str() {
            "artist" => Some(Field::Artist),
            "title" => Some(Field::Title),
            "album" => Some(Field::Album),
            _ => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Field::Artist => "artist",
            Field::Title => "title",
            Field::Album => "album",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Term {
    field: Option<Field>,
    typed: String,
    folded: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Criteria {
    pub text: String,
    terms: Vec<Term>,
}

impl Criteria {
    pub fn parse(typed: &str) -> Criteria {
        let mut words: Vec<String> = Vec::new();
        let mut terms = Vec::new();
        let mut rest = typed.trim_start();

        while !rest.is_empty() {
            let (token, after) = next_token(rest);
            rest = after.trim_start();

            let (field, value) = match token {
                Token::Phrase(value) => (None, value),

                Token::Word(word) => match word.split_once(':') {
                    Some((name, value)) if !value.is_empty() => match Field::named(name) {
                        Some(field) => (Some(field), value.to_string()),
                        None => {
                            words.push(word.to_string());
                            continue;
                        }
                    },

                    _ => {
                        words.push(word.to_string());
                        continue;
                    }
                },

                Token::FieldPhrase(field, value) => (Some(field), value),
            };

            let value = value.trim().to_string();
            if value.is_empty() {
                continue;
            }

            words.push(value.clone());
            terms.push(Term {
                field,
                folded: fold(&value),
                typed: value,
            });
        }

        Criteria {
            text: words.join(" "),
            terms,
        }
    }

    pub fn filters(&self) -> bool {
        !self.terms.is_empty()
    }

    pub fn wire(&self) -> Option<Value> {
        if !self.filters() {
            return None;
        }

        let mut out = Map::new();
        for term in &self.terms {
            let key = term.field.map_or("phrases", Field::key);
            let list = out.entry(key).or_insert_with(|| json!([]));
            if let Value::Array(list) = list {
                list.push(Value::String(term.typed.clone()));
            }
        }

        Some(Value::Object(out))
    }

    pub fn keep(&self, entries: Vec<Entry>) -> Vec<Entry> {
        if !self.filters() {
            return entries;
        }

        let mut kept: Vec<Entry> = Vec::with_capacity(entries.len());
        let mut heading: Option<Entry> = None;

        for entry in entries {
            let meets = match &entry {
                Entry::Section(_) => {
                    heading = Some(entry);
                    continue;
                }

                Entry::Track(track) => self.track_meets(track),
                Entry::Node(node) => self.node_meets(node),
            };

            if meets {
                kept.extend(heading.take());
                kept.push(entry);
            }
        }

        kept
    }

    pub fn any_rows(entries: &[Entry]) -> bool {
        entries
            .iter()
            .any(|entry| !matches!(entry, Entry::Section(_)))
    }

    fn track_meets(&self, track: &Track) -> bool {
        self.terms.iter().all(|term| {
            let names: &[&str] = match term.field {
                Some(Field::Artist) => &[&track.artist, &track.album_artist],
                Some(Field::Title) => &[&track.title],
                Some(Field::Album) => &[&track.album],
                None => &[
                    &track.title,
                    &track.artist,
                    &track.album_artist,
                    &track.album,
                ],
            };
            holds(names, &term.folded)
        })
    }

    fn node_meets(&self, node: &Node) -> bool {
        self.terms.iter().all(|term| {
            let names: &[&str] = match (term.field, node.kind) {
                (None, _) => &[&node.title, &node.subtitle],
                (Some(Field::Artist), Some(NodeKind::Artist)) => &[&node.title],
                (Some(Field::Artist), Some(NodeKind::Album)) => &[&node.subtitle],
                (Some(Field::Album), Some(NodeKind::Album)) => &[&node.title],
                _ => &[],
            };
            holds(names, &term.folded)
        })
    }
}

fn holds(names: &[&str], folded: &str) -> bool {
    names.iter().any(|name| fold(name).contains(folded))
}

enum Token<'a> {
    Word(&'a str),
    Phrase(String),
    FieldPhrase(Field, String),
}

fn next_token(rest: &str) -> (Token<'_>, &str) {
    if let Some(quoted) = rest.strip_prefix('"') {
        let (phrase, after) = until_quote(quoted);
        return (Token::Phrase(phrase.to_string()), after);
    }

    if let Some((name, quoted)) = rest.split_once(":\"")
        && !name.contains(char::is_whitespace)
        && let Some(field) = Field::named(name)
    {
        let (phrase, after) = until_quote(quoted);
        return (Token::FieldPhrase(field, phrase.to_string()), after);
    }

    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    (Token::Word(&rest[..end]), &rest[end..])
}

fn until_quote(quoted: &str) -> (&str, &str) {
    match quoted.find('"') {
        Some(end) => (&quoted[..end], &quoted[end + 1..]),
        None => (quoted, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str, album: &str) -> Entry {
        Entry::Track(Box::new(Track {
            key: title.into(),
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            ..Default::default()
        }))
    }

    fn titles(entries: &[Entry]) -> Vec<&str> {
        entries
            .iter()
            .map(|entry| match entry {
                Entry::Track(track) => track.title.as_str(),
                Entry::Node(node) => node.title.as_str(),
                Entry::Section(section) => section.title.as_str(),
            })
            .collect()
    }

    #[test]
    fn a_plain_search_filters_nothing() {
        let criteria = Criteria::parse("  Dubmood   Ma Version ");

        assert_eq!(criteria.text, "Dubmood Ma Version");
        assert!(!criteria.filters());
        assert_eq!(criteria.wire(), None);
    }

    #[test]
    fn fields_and_phrases_parse_and_still_reach_the_service() {
        let criteria = Criteria::parse(r#"artist:"Bright White" title:version "ma ver" dirty"#);

        assert_eq!(criteria.text, "Bright White version ma ver dirty");
        assert_eq!(
            criteria.wire(),
            Some(json!({
                "artist": ["Bright White"],
                "title": ["version"],
                "phrases": ["ma ver"],
            }))
        );
    }

    #[test]
    fn every_hinted_field_parses() {
        for field in FIELDS {
            assert!(Criteria::parse(&format!("{field}:x")).filters(), "{field}");
        }
    }

    #[test]
    fn unknown_fields_and_bare_colons_stay_words() {
        let criteria = Criteria::parse("Re:Stacks artist: mood:dub");

        assert_eq!(criteria.text, "Re:Stacks artist: mood:dub");
        assert!(!criteria.filters());
    }

    #[test]
    fn an_unclosed_quote_runs_to_the_end() {
        let criteria = Criteria::parse(r#"title:"ma version"#);

        assert_eq!(criteria.wire(), Some(json!({ "title": ["ma version"] })));
    }

    #[test]
    fn a_phrase_finds_a_name_credited_in_the_title() {
        let entries = vec![
            track("Better Man (Taylor's Version)", "Taylor Swift", "Red"),
            track(
                "Ma Version (Bright White Lightning vs Dubmood)",
                "Bright White Lightning",
                "Dirty Nails",
            ),
        ];

        let kept = Criteria::parse(r#""dubmood" "ma version""#).keep(entries.clone());
        assert_eq!(
            titles(&kept),
            ["Ma Version (Bright White Lightning vs Dubmood)"]
        );

        let kept = Criteria::parse("artist:dubmood").keep(entries);
        assert!(kept.is_empty());
    }

    #[test]
    fn matching_folds_case_and_accents() {
        let entries = vec![track("Halo", "Beyoncé", "I Am... Sasha Fierce")];

        assert_eq!(Criteria::parse("artist:BEYONCE").keep(entries).len(), 1);
    }

    #[test]
    fn nodes_answer_only_for_what_their_kind_names() {
        let node = |title: &str, subtitle: &str, kind| {
            Entry::Node(Node {
                id: title.into(),
                title: title.into(),
                subtitle: subtitle.into(),
                collection: false,
                kind: Some(kind),
                art: String::new(),
                values: Default::default(),
                home: false,
                flags: None,
            })
        };
        let entries = vec![
            node("Dubmood", "", NodeKind::Artist),
            node("Dirty Nails", "Dubmood", NodeKind::Album),
            node("Dubmood Mix", "Someone", NodeKind::Playlist),
        ];

        let kept = Criteria::parse("artist:dubmood").keep(entries.clone());
        assert_eq!(titles(&kept), ["Dubmood", "Dirty Nails"]);

        let kept = Criteria::parse(r#""dubmood""#).keep(entries);
        assert_eq!(titles(&kept), ["Dubmood", "Dirty Nails", "Dubmood Mix"]);
    }

    #[test]
    fn a_heading_goes_with_its_rows() {
        let section = |title: &str| {
            Entry::Section(rox_plugins::wire::Section {
                title: title.into(),
                layout: Default::default(),
            })
        };
        let entries = vec![
            section("Albums"),
            track("Nope", "Other", "Other"),
            section("Tracks"),
            track("Ma Version", "Bright White Lightning", "Dirty Nails"),
        ];

        let kept = Criteria::parse(r#"title:"ma version""#).keep(entries);
        assert_eq!(titles(&kept), ["Tracks", "Ma Version"]);
    }
}
