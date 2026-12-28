//! The text tags stored beside the core ones: release facts, credits, classical fields and the
//! MusicBrainz IDs. One table names each tag's column, the lofty keys it reads and the raw keys
//! lofty leaves unmapped, so the scanner's reads and the store's writes follow it.
//!
//! The ladder step that made the columns is spelled out on its own and never follows this table:
//! a tag added here needs a step of its own.

use lofty::ape::ApeTag;
use lofty::id3::v2::{Frame, Id3v2Tag};
use lofty::mp4::{AtomData, AtomIdent, Ilst};
use lofty::ogg::VorbisComments;
use lofty::tag::{ItemKey, Tag};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextTag {
    ReleaseType,
    ReleaseStatus,
    Label,
    Media,
    ReleaseCountry,
    CatalogNumber,
    Barcode,
    Asin,
    DiscSubtitle,
    Work,
    Movement,
    Grouping,
    Conductor,
    Lyricist,
    Arranger,
    Remixer,
    ComposerSort,
    ReleaseId,
    ReleaseGroupId,
    ArtistId,
    AlbumArtistId,
    DiscId,
}

/// The `Kind`s of the shown text tags, as a pattern. Each enum's `TEXTS` lists the same variants in `TextTag::SHOWN`'s order.
#[macro_export]
macro_rules! text_kinds {
    () => {
        $crate::order::Kind::ReleaseType
            | $crate::order::Kind::Label
            | $crate::order::Kind::Media
            | $crate::order::Kind::ReleaseCountry
            | $crate::order::Kind::Work
            | $crate::order::Kind::Grouping
            | $crate::order::Kind::Conductor
            | $crate::order::Kind::Lyricist
            | $crate::order::Kind::Arranger
            | $crate::order::Kind::Remixer
    };
}

/// The `SortKey`s of the shown text tags, as a pattern. Each enum's `TEXTS` lists the same variants in `TextTag::SHOWN`'s order.
#[macro_export]
macro_rules! text_sort_keys {
    () => {
        $crate::projection::SortKey::ReleaseType
            | $crate::projection::SortKey::Label
            | $crate::projection::SortKey::Media
            | $crate::projection::SortKey::ReleaseCountry
            | $crate::projection::SortKey::Work
            | $crate::projection::SortKey::Grouping
            | $crate::projection::SortKey::Conductor
            | $crate::projection::SortKey::Lyricist
            | $crate::projection::SortKey::Arranger
            | $crate::projection::SortKey::Remixer
    };
}

/// The `FilterField`s of the shown text tags, as a pattern. Each enum's `TEXTS` lists the same variants in `TextTag::SHOWN`'s order.
#[macro_export]
macro_rules! text_filter_fields {
    () => {
        $crate::projection::FilterField::ReleaseType
            | $crate::projection::FilterField::Label
            | $crate::projection::FilterField::Media
            | $crate::projection::FilterField::ReleaseCountry
            | $crate::projection::FilterField::Work
            | $crate::projection::FilterField::Grouping
            | $crate::projection::FilterField::Conductor
            | $crate::projection::FilterField::Lyricist
            | $crate::projection::FilterField::Arranger
            | $crate::projection::FilterField::Remixer
    };
}

/// How many tags `TextTag::SHOWN` holds.
pub const SHOWN: usize = 10;

/// Keys read straight off a format's own tag, matched without regard to case.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Raw {
    /// `TXXX` descriptions.
    pub id3: &'static [&'static str],
    pub vorbis: &'static [&'static str],
    /// Freeform atom names, under any mean.
    pub mp4: &'static [&'static str],
}

const NO_RAW: Raw = Raw {
    id3: &[],
    vorbis: &[],
    mp4: &[],
};

impl TextTag {
    pub const COUNT: usize = 22;

    pub const ALL: [TextTag; Self::COUNT] = [
        Self::ReleaseType,
        Self::ReleaseStatus,
        Self::Label,
        Self::Media,
        Self::ReleaseCountry,
        Self::CatalogNumber,
        Self::Barcode,
        Self::Asin,
        Self::DiscSubtitle,
        Self::Work,
        Self::Movement,
        Self::Grouping,
        Self::Conductor,
        Self::Lyricist,
        Self::Arranger,
        Self::Remixer,
        Self::ComposerSort,
        Self::ReleaseId,
        Self::ReleaseGroupId,
        Self::ArtistId,
        Self::AlbumArtistId,
        Self::DiscId,
    ];

    /// The tags the library shows as columns, each with a projection column of its own.
    pub const SHOWN: [TextTag; SHOWN] = [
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

    /// The tag's place in `SHOWN`.
    pub fn slot(self) -> Option<usize> {
        Self::SHOWN.iter().position(|&shown| shown == self)
    }

    /// The name a search goes by: the column name without its underscores.
    pub fn query_name(self) -> &'static str {
        match self {
            Self::ReleaseType => "releasetype",
            Self::Label => "label",
            Self::Media => "media",
            Self::ReleaseCountry => "releasecountry",
            Self::Work => "work",
            Self::Grouping => "grouping",
            Self::Conductor => "conductor",
            Self::Lyricist => "lyricist",
            Self::Arranger => "arranger",
            Self::Remixer => "remixer",
            Self::ReleaseStatus => "releasestatus",
            Self::CatalogNumber => "catalognumber",
            Self::Barcode => "barcode",
            Self::Asin => "asin",
            Self::DiscSubtitle => "discsubtitle",
            Self::Movement => "movement",
            Self::ComposerSort => "composersort",
            Self::ReleaseId => "releaseid",
            Self::ReleaseGroupId => "releasegroupid",
            Self::ArtistId => "artistid",
            Self::AlbumArtistId => "albumartistid",
            Self::DiscId => "discid",
        }
    }

    /// The locale key of the tag's name, shared by every place that shows it.
    pub fn label_key(self) -> String {
        format!("tags-field-{}", self.column().replace('_', "-"))
    }

    /// Whether a tag holds names, each written back as its own value. A work title, a grouping,
    /// a media kind and a country code can carry a semicolon that isn't a separator.
    pub fn is_list(self) -> bool {
        matches!(
            self,
            Self::ReleaseType
                | Self::Label
                | Self::Conductor
                | Self::Lyricist
                | Self::Arranger
                | Self::Remixer
        )
    }

    /// The tags kept in the library and never shown as columns, in the order a details list
    /// shows them. With `SHOWN` they cover every tag.
    pub const STORED: [TextTag; 12] = [
        Self::DiscSubtitle,
        Self::Movement,
        Self::CatalogNumber,
        Self::Barcode,
        Self::ReleaseStatus,
        Self::Asin,
        Self::ComposerSort,
        Self::ReleaseId,
        Self::ReleaseGroupId,
        Self::ArtistId,
        Self::AlbumArtistId,
        Self::DiscId,
    ];

    pub fn column(self) -> &'static str {
        match self {
            Self::ReleaseType => "release_type",
            Self::ReleaseStatus => "release_status",
            Self::Label => "label",
            Self::Media => "media",
            Self::ReleaseCountry => "release_country",
            Self::CatalogNumber => "catalog_number",
            Self::Barcode => "barcode",
            Self::Asin => "asin",
            Self::DiscSubtitle => "disc_subtitle",
            Self::Work => "work",
            Self::Movement => "movement",
            Self::Grouping => "grouping",
            Self::Conductor => "conductor",
            Self::Lyricist => "lyricist",
            Self::Arranger => "arranger",
            Self::Remixer => "remixer",
            Self::ComposerSort => "composer_sort",
            Self::ReleaseId => "mb_release_id",
            Self::ReleaseGroupId => "mb_release_group_id",
            Self::ArtistId => "mb_artist_id",
            Self::AlbumArtistId => "mb_album_artist_id",
            Self::DiscId => "mb_disc_id",
        }
    }

    /// The first key that holds a value wins, ahead of any raw key.
    pub(crate) fn keys(self) -> &'static [ItemKey] {
        match self {
            Self::ReleaseType => &[ItemKey::MusicBrainzReleaseType],
            Self::ReleaseStatus | Self::Asin | Self::DiscId => &[],

            // lofty reads `TPUB` as Publisher, never Label.
            Self::Label => &[ItemKey::Label, ItemKey::Publisher],
            Self::Media => &[ItemKey::OriginalMediaType],
            Self::ReleaseCountry => &[ItemKey::ReleaseCountry],
            Self::CatalogNumber => &[ItemKey::CatalogNumber],
            Self::Barcode => &[ItemKey::Barcode],
            Self::DiscSubtitle => &[ItemKey::SetSubtitle],
            Self::Work => &[ItemKey::Work],
            Self::Movement => &[ItemKey::Movement],

            // With iTunes-style grouping on, `GRP1` holds the grouping and `TIT1` the work.
            Self::Grouping => &[ItemKey::AppleId3v2ContentGroup, ItemKey::ContentGroup],
            Self::Conductor => &[ItemKey::Conductor],
            Self::Lyricist => &[ItemKey::Lyricist],
            Self::Arranger => &[ItemKey::Arranger],
            Self::Remixer => &[ItemKey::Remixer],
            Self::ComposerSort => &[ItemKey::ComposerSortOrder],
            Self::ReleaseId => &[ItemKey::MusicBrainzReleaseId],
            Self::ReleaseGroupId => &[ItemKey::MusicBrainzReleaseGroupId],
            Self::ArtistId => &[ItemKey::MusicBrainzArtistId],
            Self::AlbumArtistId => &[ItemKey::MusicBrainzReleaseArtistId],
        }
    }

    /// The keys lofty 0.24 maps to no ItemKey at all, which its generic tag drops.
    pub(crate) fn raw(self) -> Raw {
        match self {
            Self::ReleaseStatus => Raw {
                id3: &["MusicBrainz Album Status"],
                vorbis: &["RELEASESTATUS", "MUSICBRAINZ_ALBUMSTATUS"],
                mp4: &["MusicBrainz Album Status"],
            },

            Self::Asin => Raw {
                id3: &["ASIN"],
                vorbis: &["ASIN"],
                mp4: &["ASIN"],
            },

            // beets' atom. lofty maps no MP4 key to Arranger, and Picard writes none.
            Self::Arranger => Raw {
                id3: &[],
                vorbis: &[],
                mp4: &["Arranger"],
            },

            // ID3 `TSOC` and MP4 `soco` are mapped. The Vorbis key is not.
            Self::ComposerSort => Raw {
                id3: &[],
                vorbis: &["COMPOSERSORT"],
                mp4: &[],
            },

            Self::DiscId => Raw {
                id3: &["MusicBrainz Disc Id"],
                vorbis: &["MUSICBRAINZ_DISCID"],
                mp4: &["MusicBrainz Disc Id"],
            },

            _ => NO_RAW,
        }
    }
}

/// Every tag's value, each list joined with "; ".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextTags([String; TextTag::COUNT]);

impl TextTags {
    pub fn get(&self, tag: TextTag) -> &str {
        &self.0[tag as usize]
    }

    pub fn set(&mut self, tag: TextTag, value: impl Into<String>) {
        self.0[tag as usize] = value.into();
    }

    /// In `TextTag::ALL`'s order.
    pub fn values(&self) -> &[String] {
        &self.0
    }

    pub fn iter(&self) -> impl Iterator<Item = (TextTag, &str)> {
        TextTag::ALL.into_iter().map(|tag| (tag, self.get(tag)))
    }
}

/// What a format's own tag held under the raw keys, in the tag's order.
pub(crate) type RawValues = Vec<(TextTag, String)>;

pub(crate) fn read(tag: Option<&Tag>, raw: &[(TextTag, String)]) -> TextTags {
    let mut out = TextTags::default();
    for text_tag in TextTag::ALL {
        let mapped = tag.and_then(|tag| {
            text_tag
                .keys()
                .iter()
                .map(|&key| join(tag.get_strings(key)))
                .find(|value| !value.is_empty())
        });

        let value = mapped.unwrap_or_else(|| {
            join(
                raw.iter()
                    .filter(|(found, _)| *found == text_tag)
                    .map(|(_, value)| value.as_str()),
            )
        });
        out.set(text_tag, value);
    }
    out
}

pub(crate) fn raw_id3v2(tag: &Id3v2Tag) -> RawValues {
    let mut out = Vec::new();
    for frame in tag {
        let Frame::UserText(text) = frame else {
            continue;
        };

        for found in matching(&text.description, |raw| raw.id3) {
            // ID3v2.4 holds a list in one frame, split on NUL.
            out.extend(
                text.content
                    .split('\0')
                    .map(|value| (found, value.to_string())),
            );
        }
    }
    out
}

pub(crate) fn raw_vorbis(tag: &VorbisComments) -> RawValues {
    let mut out = Vec::new();
    for (key, value) in tag.items() {
        for found in matching(key, |raw| raw.vorbis) {
            out.push((found, value.to_string()));
        }
    }
    out
}

/// APE keys no reader maps are spelled as in Vorbis.
pub(crate) fn raw_ape(tag: &ApeTag) -> RawValues {
    let mut out = Vec::new();
    for item in tag {
        let Some(text) = item.value().text() else {
            continue;
        };
        for found in matching(item.key(), |raw| raw.vorbis) {
            out.extend(text.split('\0').map(|value| (found, value.to_string())));
        }
    }
    out
}

pub(crate) fn raw_ilst(tag: &Ilst) -> RawValues {
    let mut out = Vec::new();
    for atom in tag {
        let AtomIdent::Freeform { name, .. } = atom.ident() else {
            continue;
        };

        for found in matching(name, |raw| raw.mp4) {
            for data in atom.data() {
                if let AtomData::UTF8(text) | AtomData::UTF16(text) = data {
                    out.push((found, text.clone()));
                }
            }
        }
    }
    out
}

/// Whether a text tag reads the raw key `key` in some format.
pub(crate) fn owns_raw(key: &str) -> bool {
    [
        |raw: Raw| raw.id3,
        |raw: Raw| raw.vorbis,
        |raw: Raw| raw.mp4,
    ]
    .into_iter()
    .any(|keys| !matching(key, keys).is_empty())
}

fn matching(key: &str, keys: fn(Raw) -> &'static [&'static str]) -> Vec<TextTag> {
    TextTag::ALL
        .into_iter()
        .filter(|tag| {
            keys(tag.raw())
                .iter()
                .any(|raw| raw.eq_ignore_ascii_case(key))
        })
        .collect()
}

/// A list tag's value, split where `join` puts its "; ". Trimmed, without empties or repeats.
pub fn list_parts(value: &str) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for part in value
        .split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        if !out.contains(&part) {
            out.push(part);
        }
    }
    out
}

/// The names in a joined value, each with its own part of the joined sort names. Only as many
/// sort names as names say whose is whose, so any other count gives every name an empty one.
pub fn paired<'a>(names: &'a str, sorts: &'a str) -> Vec<(&'a str, &'a str)> {
    let split = |value: &'a str| -> Vec<&'a str> {
        value
            .split(';')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect()
    };
    let names = split(names);
    let sorts = split(sorts);
    let sorted = names.len() == sorts.len();

    names
        .into_iter()
        .enumerate()
        .map(|(at, name)| (name, if sorted { sorts[at] } else { "" }))
        .collect()
}

/// The first name in an artist value, for a service that takes one. A value that is one name
/// comes back as it is.
pub fn first_name(value: &str) -> &str {
    if !value.contains(';') {
        return value;
    }

    list_parts(value).first().copied().unwrap_or(value)
}

/// An artist value as one line of text, "A, B & C". A value that is one name comes back as it is.
pub fn credit_line(value: &str) -> String {
    match names_of(value).as_slice() {
        [] => String::new(),
        [only] => only.to_string(),
        [first @ .., last] => format!("{} & {last}", first.join(", ")),
    }
}

/// The album artist a scrobble gives beside its artist. None when there is none, or when it's
/// the artist already sent.
pub fn scrobbled_album_artist<'a>(artist: &str, album_artist: &'a str) -> Option<&'a str> {
    Some(first_name(album_artist)).filter(|name| !name.is_empty() && *name != first_name(artist))
}

/// The names in an artist value, none for an empty one. A value that is one name is given as it
/// is.
pub fn names_of(value: &str) -> Vec<&str> {
    match value.contains(';') {
        true => list_parts(value),
        false => Some(value)
            .filter(|name| !name.is_empty())
            .into_iter()
            .collect(),
    }
}

/// What a file's values under one key read as. A lone value stays as the file has it, and
/// several are joined.
pub(crate) fn whole_or_joined<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let values: Vec<&str> = values.filter(|value| !value.is_empty()).collect();

    match values.as_slice() {
        [only] => only.to_string(),
        _ => join(values.into_iter()),
    }
}

/// Every name in an artist value whose file also lists the names one by one, the way Picard's
/// `ARTISTS` does beside an `ARTIST` of "A feat. B". None unless the value has each of them, so a
/// list another tagger left behind can't replace a newer value.
pub(crate) fn credited<'a>(value: &str, listed: impl Iterator<Item = &'a str>) -> Option<String> {
    let within = value.to_lowercase();
    let named = |name: &str| !name.is_empty() && within.contains(&name.to_lowercase());

    let listed: Vec<&str> = listed
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect();

    let names = match listed.as_slice() {
        [only] => split_credited(only, &named)?,
        _ => listed,
    };

    (names.len() > 1 && names.iter().all(|name| named(name))).then(|| join(names.into_iter()))
}

/// The names in a list some taggers write as one value, "A / B" or "A; B". The longest part the
/// artist value has comes first, so the slash in AC/DC stays in the name.
fn split_credited<'a>(list: &'a str, named: &impl Fn(&str) -> bool) -> Option<Vec<&'a str>> {
    let mut names = Vec::new();
    let mut rest = list;

    while !rest.is_empty() {
        let ends = rest
            .match_indices(['/', ';'])
            .map(|(at, _)| at)
            .chain([rest.len()]);
        let end = ends.filter(|end| named(rest[..*end].trim())).max()?;

        names.push(rest[..end].trim());
        rest = rest[end..].get(1..).unwrap_or_default();
    }

    Some(names)
}

/// No splitting: a name can hold the commas and slashes genres split on.
pub(crate) fn join<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let mut out: Vec<&str> = Vec::new();
    for value in values.map(str::trim).filter(|value| !value.is_empty()) {
        if !out.contains(&value) {
            out.push(value);
        }
    }
    out.join("; ")
}

/// A compilation flag as taggers write it. Anything else is no flag at all.
pub(crate) fn compilation(tag: &Tag) -> Option<bool> {
    let value = tag.get_string(ItemKey::FlagCompilation)?.trim();

    if value == "1" || value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("yes") {
        Some(true)
    } else if value == "0"
        || value.eq_ignore_ascii_case("false")
        || value.eq_ignore_ascii_case("no")
    {
        Some(false)
    } else {
        None
    }
}

/// `MVIN` and some Vorbis taggers write "2/4".
pub(crate) fn movement_number(tag: &Tag) -> u16 {
    tag.get_string(ItemKey::MovementNumber)
        .and_then(|text| text.split('/').next())
        .and_then(|number| number.trim().parse().ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credited_names_split_only_when_the_artist_value_has_them_all() {
        let read = |value: &str, listed: &[&str]| credited(value, listed.iter().copied());
        let both = Some("Lord Huron; Allison Ponthier".to_string());

        for listed in [
            &["Lord Huron", "Allison Ponthier"][..],
            &["Lord Huron / Allison Ponthier"],
            &["Lord Huron/Allison Ponthier"],
            &["Lord Huron; Allison Ponthier"],
        ] {
            assert_eq!(read("lord huron, Allison Ponthier", listed), both);
        }

        assert_eq!(
            read("AC/DC feat. Bo", &["AC/DC/Bo"]).as_deref(),
            Some("AC/DC; Bo")
        );
        assert_eq!(read("AC/DC", &["AC/DC"]), None);

        // Names the value doesn't have are from before it was edited.
        assert_eq!(read("Ann", &["Ann", "Bo"]), None);
        assert_eq!(read("Ann & Cy", &["Ann/Bo"]), None);
        assert_eq!(read("Ann & Bo", &[]), None);
        assert_eq!(read("Ann & Bo", &["Ann;;Bo"]), None);
    }

    use lofty::mp4::Atom;
    use lofty::tag::TagType;

    #[test]
    fn the_table_is_in_index_order_with_one_column_each() {
        for (ix, tag) in TextTag::ALL.into_iter().enumerate() {
            assert_eq!(tag as usize, ix, "{tag:?}");
        }

        let mut columns: Vec<&str> = TextTag::ALL.map(TextTag::column).to_vec();
        columns.sort();
        columns.dedup();
        assert_eq!(columns.len(), TextTag::COUNT);
    }

    #[test]
    fn each_enums_text_variants_match_the_shown_tags_and_their_pattern() {
        use crate::order::Kind;
        use crate::projection::{FilterField, SortKey};

        for (at, tag) in TextTag::SHOWN.into_iter().enumerate() {
            assert_eq!(tag.slot(), Some(at));

            assert_eq!(SortKey::TEXTS[at].text(), Some(tag));
            assert_eq!(SortKey::of_text(tag), Some(SortKey::TEXTS[at]));
            assert!(matches!(SortKey::TEXTS[at], crate::text_sort_keys!()));

            assert_eq!(Kind::TEXTS[at].text(), Some(tag));
            assert_eq!(Kind::of_text(tag), Some(Kind::TEXTS[at]));
            assert!(matches!(Kind::TEXTS[at], crate::text_kinds!()));

            assert_eq!(FilterField::TEXTS[at].text(), Some(tag));
            assert_eq!(FilterField::of_text(tag), Some(FilterField::TEXTS[at]));
            assert!(matches!(
                FilterField::TEXTS[at],
                crate::text_filter_fields!()
            ));
        }

        assert!(!matches!(SortKey::Composer, crate::text_sort_keys!()));
        assert!(!matches!(Kind::Composer, crate::text_kinds!()));
        assert!(!matches!(
            FilterField::Composer,
            crate::text_filter_fields!()
        ));
        assert_eq!(TextTag::Asin.slot(), None);
    }

    #[test]
    fn the_first_key_holding_a_value_wins() {
        let mut tag = Tag::new(TagType::VorbisComments);
        assert!(tag.insert_text(ItemKey::Publisher, "Publisher".into()));
        assert_eq!(read(Some(&tag), &[]).get(TextTag::Label), "Publisher");

        assert!(tag.insert_text(ItemKey::Label, "Label".into()));
        assert_eq!(read(Some(&tag), &[]).get(TextTag::Label), "Label");
    }

    #[test]
    fn a_mapped_value_wins_over_a_raw_one() {
        let mut tag = Tag::new(TagType::Id3v2);
        let raw = vec![(TextTag::ComposerSort, "Raw".to_string())];
        assert_eq!(read(Some(&tag), &raw).get(TextTag::ComposerSort), "Raw");
        assert_eq!(read(None, &raw).get(TextTag::ComposerSort), "Raw");

        assert!(tag.insert_text(ItemKey::ComposerSortOrder, "Mapped".into()));
        assert_eq!(read(Some(&tag), &raw).get(TextTag::ComposerSort), "Mapped");
    }

    #[test]
    fn an_artist_value_reads_as_one_credit() {
        assert_eq!(credit_line(""), "");
        assert_eq!(credit_line("Simon & Garfunkel"), "Simon & Garfunkel");
        assert_eq!(
            credit_line("Lord Huron; Allison Ponthier"),
            "Lord Huron & Allison Ponthier"
        );
        assert_eq!(credit_line("A; B; C"), "A, B & C");
    }

    #[test]
    fn a_scrobble_gives_the_album_artist_only_when_it_differs() {
        assert_eq!(
            scrobbled_album_artist("Air", "Various Artists"),
            Some("Various Artists")
        );
        assert_eq!(scrobbled_album_artist("Air; Beck", "Air"), None);
        assert_eq!(scrobbled_album_artist("Beck", "Air; Beck"), Some("Air"));
        assert_eq!(scrobbled_album_artist("Air", ""), None);
    }

    #[test]
    fn lists_join_once_each_in_tag_order() {
        let values = [" live ", "album", "live", ""];
        assert_eq!(join(values.into_iter()), "live; album");
    }

    #[test]
    fn mp4_reads_its_unmapped_freeform_atoms_and_the_mapped_rest() {
        let freeform = |name: &str, value: &str| {
            Atom::new(
                AtomIdent::Freeform {
                    mean: "com.apple.iTunes".into(),
                    name: name.to_string().into(),
                },
                AtomData::UTF8(value.into()),
            )
        };

        let mut ilst = Ilst::new();
        ilst.insert(freeform("MusicBrainz Album Status", "official"));
        ilst.insert(freeform("asin", "B000002UB2"));
        ilst.insert(freeform("MusicBrainz Disc Id", "disc-id"));
        ilst.insert(freeform("LABEL", "Label"));
        ilst.insert(freeform("MusicBrainz Album Type", "album"));
        ilst.insert(Atom::new(
            AtomIdent::Fourcc(*b"\xa9wrk"),
            AtomData::UTF8("Work".into()),
        ));
        ilst.insert(Atom::new(AtomIdent::Fourcc(*b"cpil"), AtomData::Bool(true)));

        let raw = raw_ilst(&ilst);
        let tag: Tag = ilst.into();
        let tags = read(Some(&tag), &raw);

        assert_eq!(tags.get(TextTag::ReleaseStatus), "official");
        assert_eq!(tags.get(TextTag::Asin), "B000002UB2");
        assert_eq!(tags.get(TextTag::DiscId), "disc-id");
        assert_eq!(tags.get(TextTag::Label), "Label");
        assert_eq!(tags.get(TextTag::ReleaseType), "album");
        assert_eq!(tags.get(TextTag::Work), "Work");
        assert_eq!(compilation(&tag), Some(true));
    }

    #[test]
    fn a_compilation_flag_reads_as_yes_no_or_none() {
        let flagged = |value: &str| {
            let mut tag = Tag::new(TagType::VorbisComments);
            assert!(tag.insert_text(ItemKey::FlagCompilation, value.into()));
            compilation(&tag)
        };

        assert_eq!(flagged("1"), Some(true));
        assert_eq!(flagged(" True "), Some(true));
        assert_eq!(flagged("0"), Some(false));
        assert_eq!(flagged("no"), Some(false));
        assert_eq!(flagged("maybe"), None);
        assert_eq!(compilation(&Tag::new(TagType::VorbisComments)), None);
    }

    #[test]
    fn a_movement_number_reads_past_its_total() {
        let numbered = |value: &str| {
            let mut tag = Tag::new(TagType::VorbisComments);
            assert!(tag.insert_text(ItemKey::MovementNumber, value.into()));
            movement_number(&tag)
        };

        assert_eq!(numbered("2/4"), 2);
        assert_eq!(numbered(" 3 "), 3);
        assert_eq!(numbered("II"), 0);
    }
}
