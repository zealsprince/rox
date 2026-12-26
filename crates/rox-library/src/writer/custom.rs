//! The text tags rox keeps no field for, read off each format's own tag for the library.

use lofty::ape::ApeTag;
use lofty::id3::v2::{Frame, Id3v2Tag};
use lofty::mp4::{AtomIdent, Ilst};
use lofty::ogg::VorbisComments;
use lofty::tag::{ItemKey, TagType};

use super::field_of;
use super::mp4::atom_text;
use super::read::{unknown_excluded, unknown_item_excluded};
use crate::text_tags::{self, TextTag};

type Found = Vec<(String, String)>;

/// What ffmpeg copies out of an MP4's header into the tags of what it converts it to.
const CONTAINER: [&str; 3] = ["major_brand", "minor_version", "compatible_brands"];

/// The name a tag goes by whatever the format, or none for one that has a field of its own or
/// is no text a person wrote. A key the format maps goes by its Vorbis spelling, so a mood is
/// `MOOD` in an ID3 tag too.
fn name(kind: TagType, key: &str, bare: &str) -> Option<String> {
    let lower = bare.to_ascii_lowercase();
    let machine = lower.starts_with("itun")
        || lower.contains("lyrics")
        || lower == "cuesheet"
        || CONTAINER.contains(&lower.as_str());
    if machine || unknown_excluded(bare) || text_tags::owns_raw(bare) {
        return None;
    }

    let mapped = match kind {
        TagType::Ape => crate::ape::mapped(key),
        _ => ItemKey::from_key(kind, key),
    };
    let Some(item) = mapped else {
        return Some(bare.to_string());
    };

    let kept = field_of(item).is_some()
        || unknown_item_excluded(item)
        || TextTag::ALL.iter().any(|tag| tag.keys().contains(&item))
        || matches!(
            item,
            ItemKey::Bpm | ItemKey::IntegerBpm | ItemKey::FlagCompilation
        );

    (!kept).then(|| {
        item.map_key(TagType::VorbisComments)
            .unwrap_or(bare)
            .to_string()
    })
}

fn push(out: &mut Found, name: Option<String>, text: &str) {
    if let Some(name) = name {
        out.extend(
            text.split('\0')
                .map(|value| (name.clone(), value.to_string())),
        );
    }
}

pub(crate) fn custom_id3v2(tag: &Id3v2Tag) -> Found {
    let mut out = Vec::new();
    for frame in tag {
        let id = frame.id_str();

        match frame {
            Frame::UserText(f) => {
                let name = name(TagType::Id3v2, &f.description, &f.description);
                push(&mut out, name, &f.content);
            }

            Frame::UserUrl(f) => {
                let name = name(TagType::Id3v2, &f.description, &f.description);
                push(&mut out, name, &f.content);
            }

            Frame::Text(f) => push(&mut out, name(TagType::Id3v2, id, id), &f.value),

            Frame::Url(f) => push(&mut out, name(TagType::Id3v2, id, id), f.url()),

            _ => {}
        }
    }
    out
}

pub(crate) fn custom_vorbis(tag: &VorbisComments) -> Found {
    let mut out = Vec::new();
    for (key, value) in tag.items() {
        push(&mut out, name(TagType::VorbisComments, key, key), value);
    }
    out
}

pub(crate) fn custom_ape(tag: &ApeTag) -> Found {
    let mut out = Vec::new();
    for item in tag {
        if let Some(text) = item.value().text() {
            push(&mut out, name(TagType::Ape, item.key(), item.key()), text);
        }
    }
    out
}

pub(crate) fn custom_ilst(tag: &Ilst) -> Found {
    let mut out = Vec::new();
    for atom in tag {
        let (key, bare) = match atom.ident() {
            AtomIdent::Fourcc(fourcc) => {
                let id: String = fourcc.iter().copied().map(char::from).collect();
                // `©url` is what other formats spell `URL`.
                let bare = id.trim_start_matches('©').to_uppercase();
                (id, bare)
            }

            AtomIdent::Freeform { mean, name } => (format!("----:{mean}:{name}"), name.to_string()),
        };

        let name = name(TagType::Mp4Ilst, &key, &bare);
        for text in atom.data().filter_map(atom_text) {
            push(&mut out, name.clone(), &text);
        }
    }
    out
}
