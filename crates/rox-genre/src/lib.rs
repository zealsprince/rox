//! Genre tag values: splitting, joining and aliases. It sits apart from rox-library so
//! rox-design can key a genre color on the resolved name without building the library.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

static SPLIT_COMPOUNDS: AtomicBool = AtomicBool::new(true);

pub fn set_split_compounds(on: bool) {
    SPLIT_COMPOUNDS.store(on, Ordering::Relaxed);
}

pub fn split_compounds() -> bool {
    SPLIT_COMPOUNDS.load(Ordering::Relaxed)
}

static ALIASES: RwLock<Option<Arc<HashMap<String, String>>>> = RwLock::new(None);

pub fn set_aliases(map: HashMap<String, String>) {
    let map = if map.is_empty() {
        None
    } else {
        Some(Arc::new(map))
    };
    *ALIASES.write().expect("alias lock never poisons") = map;
}

pub fn resolve(value: &str) -> String {
    let Some(map) = ALIASES.read().expect("alias lock never poisons").clone() else {
        return value.to_string();
    };
    match map.get(&value.to_lowercase()) {
        Some(target) => target.clone(),
        None => value.to_string(),
    }
}

pub fn split(s: &str) -> impl Iterator<Item = &str> {
    let compounds = SPLIT_COMPOUNDS.load(Ordering::Relaxed);
    s.split(move |c: char| c == ';' || (compounds && (c == ',' || c == '/')))
        .map(str::trim)
        .filter(|part| !part.is_empty())
}

pub fn join<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for value in values.flat_map(split) {
        if !out.is_empty() {
            out.push_str("; ");
        }
        out.push_str(value);
    }
    out
}

pub fn canonical(s: &str) -> String {
    join(std::iter::once(s))
}

pub fn capitalize(s: &str) -> String {
    join_owned(split(s).map(capitalize_value))
}

fn capitalize_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for word in value.split_inclusive([' ', '-']) {
        let (body, sep) = match word.strip_suffix([' ', '-']) {
            Some(body) => (body, &word[body.len()..]),
            None => (word, ""),
        };
        let mut chars = body.chars();
        match chars.next() {
            Some(first) if body.chars().all(|c| !c.is_uppercase()) => {
                out.extend(first.to_uppercase());
                out.push_str(chars.as_str());
            }
            _ => out.push_str(body),
        }
        out.push_str(sep);
    }
    out
}

fn join_owned(values: impl Iterator<Item = String>) -> String {
    let values: Vec<String> = values.collect();
    join(values.iter().map(String::as_str))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitalize_raises_lowercase_words_and_keeps_the_rest() {
        assert_eq!(capitalize("ambient; hip-hop"), "Ambient; Hip-Hop");
        assert_eq!(capitalize("drum & bass"), "Drum & Bass");
        assert_eq!(capitalize("IDM; nu-Disco"), "IDM; Nu-Disco");
        assert_eq!(capitalize("Progressive Trance"), "Progressive Trance");
        assert_eq!(capitalize(" rock ;; pop "), "Rock; Pop");
        assert_eq!(capitalize("rock;pop"), "Rock; Pop");
    }

    #[test]
    fn split_trims_and_drops_empties() {
        let parts: Vec<&str> = split("Rock; Shoegaze").collect();
        assert_eq!(parts, ["Rock", "Shoegaze"]);
        let parts: Vec<&str> = split(" Rock ;; Pop ;").collect();
        assert_eq!(parts, ["Rock", "Pop"]);
        assert_eq!(split("").count(), 0);
        assert_eq!(split(" ; ").count(), 0);
    }

    #[test]
    fn join_canonicalizes_each_value() {
        assert_eq!(join(["Rock", "Shoegaze"].into_iter()), "Rock; Shoegaze");
        assert_eq!(join(["Rock;Pop", " Jazz "].into_iter()), "Rock; Pop; Jazz");
        assert_eq!(join(std::iter::empty()), "");
    }

    #[test]
    fn canonical_round_trips() {
        assert_eq!(canonical("Rock;;Pop "), "Rock; Pop");
        assert_eq!(canonical("Rock; Pop"), "Rock; Pop");
        assert_eq!(canonical(""), "");
    }
}
