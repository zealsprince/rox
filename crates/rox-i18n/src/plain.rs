//! The texts of a locale file that are a line of their own with nothing to fill in, which is
//! most of them. They're shown from the file's text as it lies in the binary. Parsed by Fluent,
//! the same lines take 5 MB of heap a locale.

use std::collections::BTreeSet;

/// A locale file, split into what can be shown as written and what Fluent has to parse.
pub(crate) struct Split {
    pub plain: Plain,
    /// The other messages, as a file Fluent reads.
    pub rest: String,
}

/// Texts by message id and attribute, the attribute empty for a message's own value.
pub(crate) struct Plain(Vec<(Key, &'static str)>);

type Key = (&'static str, &'static str);

impl Plain {
    pub(crate) fn get(&self, id: &str, attr: Option<&str>) -> Option<&'static str> {
        let key = (id, attr.unwrap_or_default());

        self.0
            .binary_search_by(|(held, _)| (*held).cmp(&key))
            .ok()
            .map(|at| self.0[at].1)
    }
}

/// Anything this doesn't recognise goes to Fluent, which reports what it can't read either.
pub(crate) fn split(text: &'static str) -> Split {
    let entries = entries(text);
    let read: Vec<Option<Vec<(Key, &'static str)>>> =
        entries.iter().map(|&entry| plain_texts(entry)).collect();

    // Fluent resolves `{ other-message }` only among the messages it holds.
    let named: BTreeSet<&str> = entries
        .iter()
        .zip(&read)
        .filter(|(_, texts)| texts.is_none())
        .flat_map(|(entry, _)| named_in(entry))
        .collect();

    let mut plain = Vec::new();
    let mut rest = String::new();
    for (entry, texts) in entries.iter().zip(read) {
        match texts {
            Some(texts) if !named.contains(texts[0].0.0) => plain.extend(texts),
            _ => {
                rest.push_str(entry);
                rest.push('\n');
            }
        }
    }

    // Stable, so of an id given twice the first text stays, as it does in Fluent.
    plain.sort_by_key(|(key, _)| *key);
    plain.dedup_by_key(|(key, _)| *key);
    plain.shrink_to_fit();

    Split {
        plain: Plain(plain),
        rest,
    }
}

/// Each message with the lines that continue it. Comments go.
fn entries(text: &'static str) -> Vec<&'static str> {
    let mut entries = Vec::new();
    let mut start = None;
    let mut at = 0;

    for line in text.split_inclusive('\n') {
        let first = line.as_bytes()[0];
        let begins = first.is_ascii_alphabetic() || first == b'-';

        if begins || first == b'#' {
            entries.extend(start.take().map(|start| &text[start..at]));
        }
        if begins {
            start = Some(at);
        }
        at += line.len();
    }

    entries.extend(start.map(|start| &text[start..]));
    entries
}

/// The value and the attributes of a message whose texts all stand on one line with no
/// placeable. None for any other.
fn plain_texts(entry: &'static str) -> Option<Vec<(Key, &'static str)>> {
    if entry.contains(['{', '}']) {
        return None;
    }

    let mut lines = entry.lines();
    let (id, value) = assigned(lines.next()?)?;
    let mut texts = vec![((id, ""), value)];

    for line in lines.filter(|line| !line.trim_matches(' ').is_empty()) {
        let (attr, value) = assigned(
            line.strip_prefix(' ')?
                .trim_start_matches(' ')
                .strip_prefix('.')?,
        )?;
        texts.push(((id, attr), value));
    }
    Some(texts)
}

/// The two sides of `name = value`, trimmed the way Fluent trims them.
fn assigned(line: &'static str) -> Option<(&'static str, &'static str)> {
    let (name, value) = line.split_once('=')?;
    let name = name.trim_end_matches(' ');
    let value = value
        .trim_start_matches(' ')
        .trim_end_matches([' ', '\r', '\n']);

    let named = name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    (named && !value.is_empty()).then_some((name, value))
}

/// The word after each opening brace, which is the message's id where the brace names one.
fn named_in(entry: &str) -> impl Iterator<Item = &str> {
    entry.split('{').skip(1).filter_map(|inside| {
        inside
            .trim_start()
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .next()
            .filter(|word| !word.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use fluent_bundle::FluentResource;
    use fluent_syntax::ast::{Entry, Pattern, PatternElement};

    use super::*;
    use crate::{LOCALES, ftl_text};

    fn leaked(text: String) -> &'static str {
        Box::leak(text.into_boxed_str())
    }

    /// Every text of a file by key, None for one that isn't a single run of text.
    fn whole(text: &str) -> Vec<(String, String, Option<String>)> {
        fn written(pattern: &Pattern<&str>) -> Option<String> {
            match pattern.elements.as_slice() {
                [PatternElement::TextElement { value }] => Some(value.to_string()),
                _ => None,
            }
        }

        let resource = FluentResource::try_new(text.to_string()).expect("the file parses");
        let mut texts = Vec::new();
        for entry in resource.entries() {
            let Entry::Message(message) = entry else {
                continue;
            };
            let id = message.id.name.to_string();

            if let Some(value) = &message.value {
                texts.push((id.clone(), String::new(), written(value)));
            }
            for attribute in &message.attributes {
                let attr = attribute.id.name.to_string();
                texts.push((id.clone(), attr, written(&attribute.value)));
            }
        }
        texts
    }

    #[test]
    fn every_text_is_in_one_half_and_reads_as_fluent_reads_it() {
        for loc in LOCALES {
            let text = leaked(ftl_text(loc).into_owned());
            let split = split(text);
            let rest = whole(&split.rest);
            let all = whole(text);
            assert!(!all.is_empty(), "{}", loc.id);

            for (id, attr, value) in &all {
                let shown = split.plain.get(id, Some(attr));
                let parsed = rest.iter().find(|(i, a, _)| i == id && a == attr);

                match (shown, parsed) {
                    (Some(shown), None) => {
                        assert_eq!(Some(shown), value.as_deref(), "{} {id}.{attr}", loc.id)
                    }
                    (None, Some((_, _, parsed))) => {
                        assert_eq!(parsed, value, "{} {id}.{attr}", loc.id)
                    }
                    _ => panic!("{} {id}.{attr} is in both halves or neither", loc.id),
                }
            }
            assert_eq!(split.plain.0.len() + rest.len(), all.len(), "{}", loc.id);
            assert!(split.plain.0.len() > rest.len(), "{}", loc.id);
        }
    }

    #[test]
    fn what_fluent_has_to_read_goes_to_it() {
        let split = split(
            "# A comment\n\
             plain = As written = here\n    .hint = A hint\n\n\
             other = Named below\n\
             filled = Hello { $name }\n\
             points = See { other }\n\
             long = One\n    two\n\
             gap = One\n\n    two\n\
             broken\n",
        );

        assert_eq!(split.plain.get("plain", None), Some("As written = here"));
        assert_eq!(split.plain.get("plain", Some("hint")), Some("A hint"));
        assert_eq!(split.plain.get("plain", Some("none")), None);
        for id in ["other", "filled", "points", "long", "gap", "broken"] {
            assert_eq!(split.plain.get(id, None), None, "{id}");
            assert!(split.rest.contains(id), "{id}");
        }
        assert!(!split.rest.contains("comment"));
    }

    #[test]
    fn the_first_of_two_texts_stays_and_line_endings_go() {
        let split = split("twice = First\r\n    .hint = Hint\r\ntwice = Second\r\n");

        assert_eq!(split.plain.get("twice", None), Some("First"));
        assert_eq!(split.plain.get("twice", Some("hint")), Some("Hint"));
        assert_eq!(split.rest, "");
    }
}
