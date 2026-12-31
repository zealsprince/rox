//! The tags with no projection column of their own: the stored text tags, and every text tag a
//! file has that rox keeps no field for. Few tracks have any one of them, so the projection
//! lists only the rows with a value.

use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::projection::Arena;
use crate::text_tags::TextTag;

/// Makes the table, and drops a track's tags with the track. SQLite reuses row ids, and a new
/// track must not start with an old one's tags.
pub(crate) const SCHEMA: &str = "
     CREATE TABLE custom_tags (
         track_id INTEGER NOT NULL,
         name     TEXT NOT NULL COLLATE NOCASE,
         value    TEXT NOT NULL,
         PRIMARY KEY (track_id, name)
     ) WITHOUT ROWID;
     CREATE TRIGGER custom_tags_follow AFTER DELETE ON tracks BEGIN
         DELETE FROM custom_tags WHERE track_id = OLD.id;
     END;
";

/// Longer values are lyrics, fingerprints and cue sheets.
const LONGEST_VALUE: usize = 500;

const LONGEST_NAME: usize = 80;

const PREFIX: &str = "tag:";

/// How the files spell each name a search has asked for or a library has loaded, by the name a
/// search gives it. Names are kept for the life of the process, so the tag stays a plain copy.
static SPELLINGS: LazyLock<RwLock<HashMap<&'static str, Option<&'static str>>>> =
    LazyLock::new(RwLock::default);

/// A tag by the name files give it, whatever its case. Holds what a search types for it:
/// `tag:mood`, or `tag:"album mood"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CustomTag(&'static str);

impl CustomTag {
    /// The tag a file spells `name`.
    pub fn spelled(name: &str) -> Option<CustomTag> {
        let tag = Self::intern(name)?;

        let mut spellings = SPELLINGS.write().unwrap();
        let known = spellings.entry(tag.0).or_default();
        if known.is_none() {
            *known = Some(Box::leak(name.trim().to_string().into_boxed_str()));
        }

        Some(tag)
    }

    /// The tag a search names, `typed` being the whole of `tag:mood` in any case.
    pub fn typed(typed: &str) -> Option<CustomTag> {
        let name = typed
            .get(..PREFIX.len())
            .filter(|prefix| prefix.eq_ignore_ascii_case(PREFIX))
            .map(|_| &typed[PREFIX.len()..])?;
        let bare = name
            .strip_prefix('"')
            .and_then(|name| name.strip_suffix('"'));

        match bare {
            Some(bare) => Self::intern(bare),
            None if name.contains([':', ' ']) => None,
            None => Self::intern(name),
        }
    }

    fn intern(name: &str) -> Option<CustomTag> {
        if !nameable(name) {
            return None;
        }

        let folded = crate::fold::fold(name.trim());
        let typed = if folded.contains(|c: char| c.is_whitespace() || c == ':') {
            format!("{PREFIX}\"{folded}\"")
        } else {
            format!("{PREFIX}{folded}")
        };

        if let Some((&known, _)) = SPELLINGS.read().unwrap().get_key_value(typed.as_str()) {
            return Some(CustomTag(known));
        }

        let mut spellings = SPELLINGS.write().unwrap();
        if let Some((&known, _)) = spellings.get_key_value(typed.as_str()) {
            return Some(CustomTag(known));
        }

        let kept: &'static str = Box::leak(typed.into_boxed_str());
        spellings.insert(kept, None);
        Some(CustomTag(kept))
    }

    /// What a search types for the tag, which is also its column's key.
    pub fn name(self) -> &'static str {
        self.0
    }

    /// The name as the files spell it.
    pub fn label(self) -> &'static str {
        let spelled = SPELLINGS.read().unwrap().get(self.0).copied().flatten();

        spelled.unwrap_or_else(|| self.0[PREFIX.len()..].trim_matches('"'))
    }
}

/// Whether a search can write the name. A double quote would end it early.
fn nameable(name: &str) -> bool {
    let name = name.trim();

    !name.is_empty()
        && name.chars().count() <= LONGEST_NAME
        && !name.contains(|c: char| c == '"' || c.is_control())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExtraTag {
    /// One of `TextTag::STORED`.
    Stored(TextTag),
    Custom(CustomTag),
}

impl ExtraTag {
    /// `None` for a text tag with a projection column.
    pub fn of_text(tag: TextTag) -> Option<ExtraTag> {
        tag.slot().is_none().then_some(ExtraTag::Stored(tag))
    }

    /// The key of the tag's column in a table, and the name a saved order has for it.
    pub fn key(self) -> &'static str {
        match self {
            ExtraTag::Stored(tag) => tag.column(),
            ExtraTag::Custom(tag) => tag.name(),
        }
    }

    pub fn of_key(key: &str) -> Option<ExtraTag> {
        if let Some(tag) = CustomTag::typed(key) {
            return Some(ExtraTag::Custom(tag));
        }

        TextTag::STORED
            .into_iter()
            .find(|tag| tag.column() == key)
            .map(ExtraTag::Stored)
    }
}

impl Serialize for ExtraTag {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.key())
    }
}

impl<'de> Deserialize<'de> for ExtraTag {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let key = String::deserialize(deserializer)?;

        ExtraTag::of_key(&key)
            .ok_or_else(|| serde::de::Error::custom(format!("no tag is named {key}")))
    }
}

/// One tag's values, and the rows that have one.
#[derive(Default)]
pub struct TagColumn {
    /// Can repeat a value: rows added later bring their own. In one arena, since most are short
    /// and many are a track's own, like its ISRC.
    values: Arena,
    /// Each row with a value and the value's place, in row order.
    rows: Vec<(u32, u32)>,
}

impl TagColumn {
    pub fn value(&self, row: u32) -> &str {
        self.place(row).map_or("", |at| self.values.get(at))
    }

    /// The place among `values` of the row's value.
    pub fn place(&self, row: u32) -> Option<usize> {
        let at = self.rows.binary_search_by_key(&row, |&(row, _)| row).ok()?;

        Some(self.rows[at].1 as usize)
    }

    pub fn values(&self) -> impl Iterator<Item = &str> {
        self.values.iter()
    }

    /// A flag for each of `len` rows: whether it has a value `hit` takes, `none` for one with
    /// no value.
    pub(crate) fn matching(&self, len: usize, none: bool, hit: impl Fn(&str) -> bool) -> Vec<bool> {
        let hits: Vec<bool> = self.values().map(hit).collect();
        let mut out = vec![none; len];

        for &(row, value) in &self.rows {
            out[row as usize] = hits[value as usize];
        }
        out
    }

    /// A rank for each of `len` rows, `none` for one with no value. Equal values share a rank.
    pub(crate) fn ranks(&self, len: usize, none: u32) -> Vec<u32> {
        let folded: Vec<String> = self.values().map(crate::fold::fold).collect();
        let mut order: Vec<u32> = (0..folded.len() as u32).collect();
        order.sort_unstable_by(|&a, &b| {
            crate::sort::natural_cmp(&folded[a as usize], &folded[b as usize])
        });

        let mut rank = vec![0; folded.len()];
        for pair in order.windows(2) {
            let (before, at) = (pair[0] as usize, pair[1] as usize);
            let step = u32::from(folded[before] != folded[at]);
            rank[at] = rank[before] + step;
        }

        let mut out = vec![none; len];
        for &(row, value) in &self.rows {
            out[row as usize] = rank[value as usize];
        }
        out
    }

    fn heap_bytes(&self) -> usize {
        self.values.heap_bytes() + self.rows.capacity() * std::mem::size_of::<(u32, u32)>()
    }
}

#[derive(Default)]
pub struct TagColumns(HashMap<ExtraTag, TagColumn>);

impl TagColumns {
    pub fn get(&self, tag: ExtraTag) -> Option<&TagColumn> {
        self.0.get(&tag)
    }

    /// The custom tags the library has, by name.
    pub fn custom(&self) -> Vec<CustomTag> {
        let mut tags: Vec<CustomTag> = self
            .0
            .keys()
            .filter_map(|tag| match tag {
                ExtraTag::Custom(tag) => Some(*tag),
                ExtraTag::Stored(_) => None,
            })
            .collect();

        tags.sort_by_cached_key(|tag| crate::fold::fold(tag.label()));
        tags
    }

    /// Adds the rows of `other`, whose first row becomes `offset`. Every row here is before it.
    pub(crate) fn absorb(&mut self, other: TagColumns, offset: u32) {
        for (tag, column) in other.0 {
            let into = self.0.entry(tag).or_default();
            let base = into.values.count() as u32;

            if !into.values.append(&column.values) {
                continue;
            }
            into.rows.extend(
                column
                    .rows
                    .into_iter()
                    .map(|(row, value)| (row + offset, value + base)),
            );
        }
    }

    pub(crate) fn shrink_to_fit(&mut self) {
        for column in self.0.values_mut() {
            column.values.shrink_to_fit();
            column.rows.shrink_to_fit();
        }
    }

    pub(crate) fn heap_bytes(&self) -> usize {
        self.0.values().map(TagColumn::heap_bytes).sum()
    }
}

/// Collects the tags of a run of rows, each value once per tag.
#[derive(Default)]
struct Collector {
    columns: TagColumns,
    seen: HashMap<ExtraTag, HashMap<Box<str>, u32>>,
}

impl Collector {
    fn push(&mut self, tag: ExtraTag, row: u32, value: &str) {
        let column = self.columns.0.entry(tag).or_default();
        let seen = self.seen.entry(tag).or_default();

        let at = match seen.get(value) {
            Some(&at) => at,
            None => {
                let at = column.values.count() as u32;
                if !column.values.push(value) {
                    return;
                }
                seen.insert(value.into(), at);
                at
            }
        };
        column.rows.push((row, at));
    }
}

/// The extra tags of the tracks `ids`, which are in order, for the id ranges `ranges`. A row is
/// a track's place in `ids`.
pub(crate) fn load(
    conn: &rusqlite::Connection,
    ids: &[i64],
    ranges: impl Iterator<Item = (i64, i64)>,
) -> rusqlite::Result<TagColumns> {
    let stored = TextTag::STORED.map(TextTag::column);
    let mut texts = conn.prepare_cached(&format!(
        "SELECT id, {} FROM tracks WHERE id > ?1 AND id <= ?2 AND ({} <> '') ORDER BY id",
        stored.join(", "),
        stored.join(" <> '' OR "),
    ))?;
    let mut customs = conn.prepare_cached(
        "SELECT track_id, name, value FROM custom_tags
         WHERE track_id > ?1 AND track_id <= ?2 ORDER BY track_id",
    )?;

    let mut out = Collector::default();
    let mut names: HashMap<String, Option<CustomTag>> = HashMap::new();
    let row_of = |id: i64| ids.binary_search(&id).ok().map(|row| row as u32);

    for (lo, hi) in ranges {
        let mut rows = texts.query([lo, hi])?;
        while let Some(found) = rows.next()? {
            let Some(row) = row_of(found.get(0)?) else {
                continue;
            };

            for (at, tag) in TextTag::STORED.into_iter().enumerate() {
                let value = found.get_ref(at + 1)?.as_str()?;
                if !value.is_empty() {
                    out.push(ExtraTag::Stored(tag), row, value);
                }
            }
        }

        let mut rows = customs.query([lo, hi])?;
        while let Some(found) = rows.next()? {
            let Some(row) = row_of(found.get(0)?) else {
                continue;
            };

            let name = found.get_ref(1)?.as_str()?;
            let tag = match names.get(name) {
                Some(&tag) => tag,
                None => {
                    let tag = CustomTag::spelled(name);
                    names.insert(name.to_string(), tag);
                    tag
                }
            };

            if let Some(tag) = tag {
                out.push(ExtraTag::Custom(tag), row, found.get_ref(2)?.as_str()?);
            }
        }
    }

    Ok(out.columns)
}

/// A file's custom tags as the library keeps them: one row per name whatever its case, a list
/// joined, and without the ones too long to be a value anybody searches.
pub(crate) fn gathered(found: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut lists: Vec<(String, Vec<String>)> = Vec::new();
    for (name, value) in found {
        if !nameable(&name) {
            continue;
        }

        let name = name.trim();
        match lists.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
            Some((_, values)) => values.push(value),
            None => lists.push((name.to_string(), vec![value])),
        }
    }

    lists
        .into_iter()
        .map(|(name, values)| {
            let joined = crate::text_tags::join(values.iter().map(String::as_str));
            (name, joined.replace(['\r', '\n'], " "))
        })
        .filter(|(_, value)| !value.is_empty() && value.chars().count() <= LONGEST_VALUE)
        .collect()
}

/// Writes one track's custom tags over the ones it had.
pub(crate) fn store(
    conn: &rusqlite::Connection,
    id: i64,
    tags: &[(String, String)],
) -> rusqlite::Result<()> {
    conn.prepare_cached("DELETE FROM custom_tags WHERE track_id = ?1")?
        .execute([id])?;

    let mut put = conn.prepare_cached(
        "INSERT OR REPLACE INTO custom_tags (track_id, name, value) VALUES (?1, ?2, ?3)",
    )?;
    for (name, value) in tags {
        put.execute(rusqlite::params![id, name, value])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_tag_whatever_its_case() {
        let read = CustomTag::spelled("Extra Mood").unwrap();
        assert_eq!(read.name(), "tag:\"extra mood\"");
        assert_eq!(read.label(), "Extra Mood");

        assert_eq!(CustomTag::typed("tag:\"EXTRA MOOD\""), Some(read));
        assert_eq!(CustomTag::typed("tag:extra mood"), None);
        assert_eq!(CustomTag::typed("tag:"), None);
        assert_eq!(CustomTag::typed("mood"), None);
        assert_eq!(CustomTag::spelled("a \"quote\""), None);
    }

    #[test]
    fn a_key_leads_back_to_its_tag() {
        for tag in TextTag::STORED {
            let tag = ExtraTag::of_text(tag).unwrap();
            assert_eq!(ExtraTag::of_key(tag.key()), Some(tag));
        }

        let odd = ExtraTag::Custom(CustomTag::spelled("DISCOGS:Release Id").unwrap());
        assert_eq!(ExtraTag::of_key(odd.key()), Some(odd));
        assert_eq!(ExtraTag::of_text(TextTag::Label), None);
        assert_eq!(ExtraTag::of_key("label"), None);

        let saved = serde_json::to_string(&odd).unwrap();
        assert_eq!(serde_json::from_str::<ExtraTag>(&saved).unwrap(), odd);
    }

    #[test]
    fn a_run_joined_to_another_keeps_its_own_values() {
        let mood = ExtraTag::Custom(CustomTag::spelled("Mood").unwrap());
        let run = |values: [&str; 3]| {
            let mut run = Collector::default();
            for (row, value) in values.into_iter().enumerate() {
                if !value.is_empty() {
                    run.push(mood, row as u32, value);
                }
            }
            run.columns
        };

        let mut joined = run(["Calm", "", "Calm"]);
        joined.absorb(run(["", "Wärme", "Calm"]), 3);
        joined.shrink_to_fit();

        let column = &joined.0[&mood];
        let read: Vec<&str> = (0..6).map(|row| column.value(row)).collect();
        assert_eq!(read, ["Calm", "", "Calm", "", "Wärme", "Calm"]);
        assert_eq!(
            column.values().collect::<Vec<_>>(),
            ["Calm", "Wärme", "Calm"]
        );
    }

    #[test]
    fn a_files_tags_come_down_to_a_value_per_name() {
        let found = [
            ("MOOD", "Calm"),
            ("Mood", "Warm"),
            ("mood", "Calm"),
            ("FINGERPRINT", &"x".repeat(LONGEST_VALUE + 1)),
            ("EMPTY", " "),
        ]
        .map(|(name, value)| (name.to_string(), value.to_string()));

        assert_eq!(
            gathered(found.to_vec()),
            [("MOOD".to_string(), "Calm; Warm".to_string())]
        );
    }
}
