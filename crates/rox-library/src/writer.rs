//! lofty rewrites files in place and a failed write can leave one unrecoverable, so a commit writes
//! and verifies a clone, then renames it over the original.

use std::fs;
use std::io::Seek;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType};
use lofty::flac::FlacFile;
use lofty::mp4::{Atom, AtomData, AtomIdent, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::picture::PictureType;
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, ItemValue, Tag, TagItem};

use crate::genre;
use crate::ogg;
use crate::rating;
use crate::replaygain::{self, ReplayGain};

mod ape;
use self::ape::{parse_ape, write_ape};

mod commit;
pub(crate) use self::commit::tmp_path;
pub use self::commit::{
    CLONE_SUFFIX, Failure, HOP_SUFFIX, Refusal, WriteError, Writing, break_hard_links, commit,
    commit_batch, commit_embedding, commit_key, commit_replay_gain, commit_with, hold, hop_path,
    is_clone_path, restore_hops, set_break_hard_links, sweep_clones, takes_tempo, writes_to_file,
};

mod cue;

mod custom;
pub(crate) use self::custom::{custom_ape, custom_id3v2, custom_ilst, custom_vorbis};

pub use self::cue::{
    CueEdit, CueFields, CueRefusal, CueSaved, CueWhy, commit_cue, cue_fields, cue_tracks,
};

mod read;
use self::read::read_unknown_inner;
pub use self::read::{UnknownValue, read, read_key, read_pictures, read_unknown, supported};

mod vorbis;
use self::vorbis::{flac_comments, restore_number_keys, vorbis_comments, write_vorbis};

mod id3;
use self::id3::{apply_unknown_mpeg, id3_frames, keep_unowned_frames};

mod layout;
use self::layout::fold_tag_gap;

mod numbers;
use self::numbers::{drop_cleared_totals, keep_number_text, number_form, total_row};

mod mp4;
use self::mp4::{
    apply_mp4_covers, apply_unknown_mp4, atom_text, ilst_addresses, ilst_ident, keep_unowned_atoms,
    mapped_key, split_ilst,
};
pub(crate) use self::mp4::{mp4_lists, restore_lists};

mod pictures;
use self::pictures::{apply_pictures, set_front_picture};
pub use self::pictures::{front_misplaced, picture_kinds};

mod text;

mod opus;
use self::opus::{FrontAt, apply_pictures_ogg, parse_opus, parse_opus_with};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Genre,
    Year,
    /// The original release date. Vorbis `ORIGINALDATE`, ID3 `TDOR`, MP4's iTunes freeform
    /// `ORIGINALDATE`.
    OriginalDate,
    TrackNo,
    DiscNo,
    Comment,
    Composer,
    TitleSort,
    ArtistSort,
    AlbumArtistSort,
    AlbumSort,
    Lyrics,
    Rating,
    ReplayGain(GainKind),
    Tempo,
    /// One of `TextTag::SHOWN`. Each format's home for it is in `text::home`.
    Text(crate::text_tags::TextTag),
    Custom(String),
    Unknown(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GainKind {
    TrackDb,
    TrackPeak,
    AlbumDb,
    AlbumPeak,
}

impl GainKind {
    fn item_key(self) -> ItemKey {
        match self {
            GainKind::TrackDb => ItemKey::ReplayGainTrackGain,
            GainKind::TrackPeak => ItemKey::ReplayGainTrackPeak,
            GainKind::AlbumDb => ItemKey::ReplayGainAlbumGain,
            GainKind::AlbumPeak => ItemKey::ReplayGainAlbumPeak,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Change {
    pub field: Field,
    pub value: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PicKind {
    Front,
    Back,
    Media,
    Artist,
}

impl PicKind {
    pub const ALL: [PicKind; 4] = [
        PicKind::Front,
        PicKind::Back,
        PicKind::Media,
        PicKind::Artist,
    ];

    fn primary_type(self) -> PictureType {
        match self {
            PicKind::Front => PictureType::CoverFront,
            PicKind::Back => PictureType::CoverBack,
            PicKind::Media => PictureType::Media,
            PicKind::Artist => PictureType::Artist,
        }
    }

    /// Front also owns the untyped `Other`, where plenty of taggers (Windows Media Player among
    /// them) store the cover.
    fn owned_types(self) -> &'static [PictureType] {
        match self {
            PicKind::Front => &[PictureType::CoverFront, PictureType::Other],
            PicKind::Back => &[PictureType::CoverBack],
            PicKind::Media => &[PictureType::Media],
            PicKind::Artist => &[PictureType::Artist],
        }
    }

    fn from_type(kind: PictureType) -> Option<Self> {
        PicKind::ALL
            .into_iter()
            .find(|slot| slot.owned_types().contains(&kind))
    }
}

#[derive(Clone, Debug)]
pub struct PicChange {
    pub kind: PicKind,
    pub data: Option<(Vec<u8>, String)>,
}

pub struct Edit {
    pub path: PathBuf,
    pub changes: Vec<Change>,
    pub pictures: Vec<PicChange>,
}

fn item_key(field: &Field) -> Option<ItemKey> {
    Some(match field {
        Field::Title => ItemKey::TrackTitle,
        Field::Artist => ItemKey::TrackArtist,
        Field::Album => ItemKey::AlbumTitle,
        Field::AlbumArtist => ItemKey::AlbumArtist,
        Field::Genre => ItemKey::Genre,
        Field::Year => ItemKey::RecordingDate,
        Field::OriginalDate => ItemKey::OriginalReleaseDate,
        Field::TrackNo => ItemKey::TrackNumber,
        Field::DiscNo => ItemKey::DiscNumber,
        Field::Comment => ItemKey::Comment,
        Field::Composer => ItemKey::Composer,
        Field::TitleSort => ItemKey::TrackTitleSortOrder,
        Field::ArtistSort => ItemKey::TrackArtistSortOrder,
        Field::AlbumArtistSort => ItemKey::AlbumArtistSortOrder,
        Field::AlbumSort => ItemKey::AlbumTitleSortOrder,
        // lofty refuses ItemKey::Lyrics on ID3v2, so always the unsynchronised key.
        Field::Lyrics => ItemKey::UnsyncLyrics,
        Field::ReplayGain(kind) => kind.item_key(),
        Field::Text(tag) => return tag.keys().first().copied(),
        Field::Rating | Field::Tempo | Field::Custom(_) | Field::Unknown(_) => return None,
    })
}

fn field_of(key: ItemKey) -> Option<Field> {
    Some(match key {
        ItemKey::TrackTitle => Field::Title,
        ItemKey::TrackArtist => Field::Artist,
        ItemKey::AlbumTitle => Field::Album,
        ItemKey::AlbumArtist => Field::AlbumArtist,
        ItemKey::Genre => Field::Genre,
        ItemKey::RecordingDate | ItemKey::Year => Field::Year,
        ItemKey::OriginalReleaseDate => Field::OriginalDate,
        ItemKey::TrackNumber => Field::TrackNo,
        ItemKey::DiscNumber => Field::DiscNo,
        ItemKey::Comment => Field::Comment,
        ItemKey::Composer => Field::Composer,
        ItemKey::TrackTitleSortOrder => Field::TitleSort,
        ItemKey::TrackArtistSortOrder => Field::ArtistSort,
        ItemKey::AlbumArtistSortOrder => Field::AlbumArtistSort,
        ItemKey::AlbumTitleSortOrder => Field::AlbumSort,
        ItemKey::UnsyncLyrics | ItemKey::Lyrics => Field::Lyrics,
        key => crate::text_tags::TextTag::SHOWN
            .into_iter()
            .find(|tag| tag.keys().contains(&key))
            .map(Field::Text)?,
    })
}

pub fn replay_gain_additions(path: &Path, gain: ReplayGain) -> Vec<Change> {
    if let Ok(FileType::Opus) = file_type(path) {
        let before = parse_opus(path)
            .ok()
            .map(|opus| replaygain::read(&Tag::from(opus.vorbis_comments().clone())));
        return r128_additions(gain, before);
    }

    let gain = match file_type(path) {
        Ok(FileType::Mpc) => beside_header(path, gain),
        _ => gain,
    };
    replay_gain_changes(gain)
        .into_iter()
        .filter(|change| change.value.is_some())
        .collect()
}

/// The scanner shows the gain in a Musepack header until a tag has one, so what the addition isn't
/// given moves into the first.
fn beside_header(path: &Path, gain: ReplayGain) -> ReplayGain {
    let tagged = parse_ape(path, FileType::Mpc)
        .is_ok_and(|tag| replaygain::read(&crate::ape::generic(tag)).any());
    if tagged || !gain.any() {
        return gain;
    }

    let header = fs::File::open(path).ok();
    let header = header.and_then(|mut file| crate::ape::musepack_gain(&mut file));
    let header = header.unwrap_or_default();
    ReplayGain {
        track_db: gain.track_db.or(header.track_db),
        track_peak: gain.track_peak.or(header.track_peak),
        album_db: gain.album_db.or(header.album_db),
        album_peak: gain.album_peak.or(header.album_peak),
    }
}

const REPLAYGAIN_KEYS: [&str; 4] = [
    "REPLAYGAIN_TRACK_GAIN",
    "REPLAYGAIN_TRACK_PEAK",
    "REPLAYGAIN_ALBUM_GAIN",
    "REPLAYGAIN_ALBUM_PEAK",
];

/// A gain the addition isn't given keeps the value the library showed, moved into R128.
fn r128_additions(gain: ReplayGain, before: Option<ReplayGain>) -> Vec<Change> {
    if !gain.any() {
        return Vec::new();
    }

    // The scanner shows REPLAYGAIN_* over R128 whenever either REPLAYGAIN_* gain is there.
    let carried = match before.filter(|tags| tags.any()) {
        Some(tags) => ReplayGain {
            track_db: gain.track_db.or(tags.track_db),
            album_db: gain.album_db.or(tags.album_db),
            ..gain
        },
        None => gain,
    };
    r128_changes(carried, true)
}

/// RFC 7845 gives Opus R128 gains and no peaks.
fn r128_changes(gain: ReplayGain, additions: bool) -> Vec<Change> {
    let mut out: Vec<Change> = [
        ("R128_TRACK_GAIN", gain.track_db),
        ("R128_ALBUM_GAIN", gain.album_db),
    ]
    .into_iter()
    .map(|(key, db)| Change {
        field: Field::Custom(key.into()),
        value: db.filter(|d| d.is_finite()).map(replaygain::format_r128),
    })
    .filter(|change| !additions || change.value.is_some())
    .collect();

    if out.is_empty() {
        return out;
    }

    // The scanner reads REPLAYGAIN_* ahead of R128, so a stale pair would hide the new gain.
    // Peaks go with them: R128 has nowhere to keep one.
    out.extend(REPLAYGAIN_KEYS.map(|key| Change {
        field: Field::Custom(key.into()),
        value: None,
    }));
    out
}

fn replay_gain_changes(gain: ReplayGain) -> Vec<Change> {
    let db = |v: Option<f32>| v.filter(|d| d.is_finite()).map(replaygain::format_gain);
    let peak = |v: Option<f32>| v.filter(|p| p.is_finite()).map(format_peak);
    vec![
        Change {
            field: Field::ReplayGain(GainKind::TrackDb),
            value: db(gain.track_db),
        },
        Change {
            field: Field::ReplayGain(GainKind::TrackPeak),
            value: peak(gain.track_peak),
        },
        Change {
            field: Field::ReplayGain(GainKind::AlbumDb),
            value: db(gain.album_db),
        },
        Change {
            field: Field::ReplayGain(GainKind::AlbumPeak),
            value: peak(gain.album_peak),
        },
    ]
}

fn format_peak(peak: f32) -> String {
    format!("{peak:.6}")
}

pub fn tempo_change(bpm: f32) -> Change {
    Change {
        field: Field::Tempo,
        value: Some(format!("{}", bpm.round() as u32)),
    }
}

/// MP4 is refused: lofty's generic tag drops `tmpo`, so it can't verify.
fn resolve_tempo(kind: FileType, changes: Vec<Change>) -> Result<Vec<Change>, WriteError> {
    changes
        .into_iter()
        .map(|change| {
            if change.field != Field::Tempo {
                return Ok(change);
            }

            let key = match kind {
                FileType::Mpeg => "TBPM",
                FileType::Flac
                | FileType::Opus
                | FileType::WavPack
                | FileType::Ape
                | FileType::Mpc => "BPM",
                other => {
                    return Err(WriteError::refused(
                        Refusal::Tempo,
                        format!("writing a tempo into {other:?} is not supported"),
                    ));
                }
            };
            Ok(Change {
                field: Field::Unknown(key.into()),
                value: change.value,
            })
        })
        .collect()
}

fn write_tags(
    tmp: &Path,
    kind: FileType,
    changes: &[Change],
    rescue: Option<(Vec<u8>, String)>,
    pictures: &[PicChange],
) -> Result<(), WriteError> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(tmp)
        .map_err(|e| format!("open for write: {e}"))?;
    match kind {
        FileType::Mpeg => {
            // A tag this can't walk goes through lofty alone, without the frame check. The fold
            // below can leave audio bytes in the padding, which reads as such a tag.
            let before = id3_frames(tmp).ok().flatten();

            // Padding past the tag's declared size makes lofty's write probe miss the audio.
            fold_tag_gap(&mut file)?;

            let owned_pictures = !pictures.is_empty() || rescue.is_some();

            let mut source = crate::tag_source::open(tmp).map_err(|e| format!("open: {e}"))?;
            let mut mpeg = MpegFile::read_from(&mut source, parse_opts())
                .map_err(|e| format!("parse: {e}"))?;
            let mut tag = mpeg.id3v2().cloned().unwrap_or_default();
            let stored = tag.clone();
            for change in changes {
                match &change.field {
                    Field::Custom(key) => match &change.value {
                        Some(v) => drop(tag.insert_user_text(key.clone(), v.clone())),
                        None => drop(tag.remove_user_text(key)),
                    },
                    Field::Unknown(key) => apply_unknown_mpeg(&mut tag, key, &change.value),
                    _ => {}
                }
            }
            let (remainder, mut generic) = tag.split_tag();
            apply_unknown_generic(&mut generic, lofty::tag::TagType::Id3v2, changes);
            apply_named(&mut generic, FileType::Mpeg, changes);
            text::apply_generic(&mut generic, FileType::Mpeg, changes);
            drop_cleared_totals(&mut generic, changes);
            apply_rating(&mut generic, changes);
            if let Some((data, mime)) = rescue {
                set_front_picture(&mut generic, data, &mime);
            }

            apply_pictures(&mut generic, pictures);
            let mut tag = remainder.merge_tag(generic);
            text::apply_id3(&mut tag, changes);
            keep_number_text(&mut tag, &stored, changes);

            // lofty keeps the read tag's unsync header flag but writes raw frames, so the next read
            // would collapse byte pairs that were never stuffed.
            let mut flags = *tag.flags();
            flags.unsynchronisation = false;
            tag.set_flags(flags);
            if let Some(before) = &before {
                tag = keep_unowned_frames(tag, before, &Touched::new(changes), owned_pictures)?;
            }
            mpeg.set_id3v2(tag);

            // Left out of the save, lofty leaves these tags' bytes where they are.
            mpeg.remove_id3v1();
            mpeg.remove_ape();
            file.rewind().map_err(|e| format!("rewind: {e}"))?;
            mpeg.save_to(&mut file, WriteOptions::default())
                .map_err(|e| format!("write: {e}").into())
        }
        FileType::Flac => {
            let mut source = crate::tag_source::open(tmp).map_err(|e| format!("open: {e}"))?;
            // Unconverted, or an untouched TRACKNUMBER=3/12 comes back as two comments.
            let mut flac =
                FlacFile::read_from(&mut source, parse_opts().implicit_conversions(false))
                    .map_err(|e| format!("parse: {e}"))?;
            let mut tag = flac.vorbis_comments().cloned().unwrap_or_default();
            restore_number_keys(&mut tag, &flac_comments(tmp)?);
            write_vorbis(&mut tag, changes);
            flac.set_vorbis_comments(tag);

            // lofty would re-encode an ID3 tag in front of the stream. Left out of the save, its
            // bytes stay where they are and only the FLAC blocks behind it are rewritten.
            drop(flac.remove_id3v2());
            apply_pictures_ogg(&mut flac, pictures, FrontAt::End);
            file.rewind().map_err(|e| format!("rewind: {e}"))?;
            flac.save_to(&mut file, WriteOptions::default())
                .map_err(|e| format!("write: {e}").into())
        }
        FileType::Opus => {
            let mut opus = parse_opus_with(tmp, parse_opts().implicit_conversions(false))?;
            let tag = opus.vorbis_comments_mut();
            restore_number_keys(tag, &ogg::Stream::read(tmp)?.tags);
            write_vorbis(tag, changes);
            apply_pictures_ogg(tag, pictures, FrontAt::Start);
            file.rewind().map_err(|e| format!("rewind: {e}"))?;
            opus.save_to(&mut file, WriteOptions::default())
                .map_err(|e| format!("write: {e}").into())
        }
        FileType::Mp4 => {
            let before = crate::mp4::ilst_children(tmp);
            let mut mp4 = parse_mp4(tmp)?;
            let mut tag = mp4.ilst().cloned().unwrap_or_default();
            for change in changes {
                match &change.field {
                    Field::Custom(key) => {
                        let ident = ilst_ident(&tag, key);

                        tag.remove(&ident).for_each(drop);
                        if let Some(v) = &change.value {
                            tag.insert(Atom::new(ident, AtomData::UTF8(v.clone())));
                        }
                    }
                    Field::Unknown(key) => apply_unknown_mp4(&mut tag, key, &change.value),
                    _ => {}
                }
            }
            let (remainder, mut generic) = split_ilst(tag);
            apply_unknown_generic(&mut generic, lofty::tag::TagType::Mp4Ilst, changes);
            apply_named(&mut generic, FileType::Mp4, changes);
            text::apply_generic(&mut generic, FileType::Mp4, changes);
            // No apply_rating on MP4: lofty maps the popularimeter to the `rate` atom, which no
            // player reads as stars.
            apply_mp4_covers(&mut generic, pictures);
            let mut ilst = remainder.merge_tag(generic);
            text::apply_mp4(&mut ilst, changes);
            if let Some(before) = &before {
                let touched = Touched::new(changes);
                ilst = keep_unowned_atoms(ilst, before, tmp, &touched, !pictures.is_empty())?;
            }
            mp4.set_ilst(ilst);
            file.rewind().map_err(|e| format!("rewind: {e}"))?;
            mp4.save_to(&mut file, WriteOptions::default())
                .map_err(|e| format!("write: {e}").into())
        }
        FileType::WavPack | FileType::Ape | FileType::Mpc => {
            Ok(write_ape(tmp, kind, &mut file, changes, pictures)?)
        }
        _ => unreachable!("file_type only passes writable formats"),
    }
}

/// Whether a field is a list of names, written back one value per name. Text tags answer from
/// `TextTag::is_list`.
fn list_field(field: &Field) -> bool {
    match field {
        Field::Composer
        | Field::Artist
        | Field::AlbumArtist
        | Field::ArtistSort
        | Field::AlbumArtistSort => true,

        Field::Text(tag) => tag.is_list(),

        _ => false,
    }
}

/// Whether a lofty key is the home of a list field in some format.
pub(crate) fn list_key(key: ItemKey) -> bool {
    matches!(
        key,
        ItemKey::Composer
            | ItemKey::TrackArtist
            | ItemKey::AlbumArtist
            | ItemKey::TrackArtists
            | ItemKey::AlbumArtists
            | ItemKey::TrackArtistSortOrder
            | ItemKey::AlbumArtistSortOrder
    ) || crate::text_tags::TextTag::SHOWN
        .into_iter()
        .any(|tag| tag.is_list() && tag.keys().contains(&key))
}

/// The key that lists a field's artists one by one, beside the value shown for them all.
fn credits_key(key: ItemKey) -> Option<ItemKey> {
    match key {
        ItemKey::TrackArtist => Some(ItemKey::TrackArtists),
        ItemKey::AlbumArtist => Some(ItemKey::AlbumArtists),
        _ => None,
    }
}

/// What a tag's artist field reads as: its own values joined, or the names the file lists for a
/// lone value that credits several.
pub(crate) fn artist_text(tag: &Tag, key: ItemKey) -> String {
    let whole = crate::text_tags::whole_or_joined(tag.get_strings(key));
    let lone = tag.get_strings(key).filter(|v| !v.is_empty()).count() == 1;

    credits_key(key)
        .filter(|_| lone)
        .and_then(|credits| crate::text_tags::credited(&whole, tag.get_strings(credits)))
        .unwrap_or(whole)
}

/// Clears the list of names beside an artist field being saved, which would go on naming the
/// old ones. A row of its own in the same save wins.
fn drop_stale_credits(
    path: &Path,
    tag_type: lofty::tag::TagType,
    mut changes: Vec<Change>,
) -> Result<Vec<Change>, String> {
    let credits: Vec<ItemKey> = changes
        .iter()
        .filter_map(|change| item_key(&change.field).and_then(credits_key))
        .collect();
    if credits.is_empty() {
        return Ok(changes);
    }

    let mapped = |key: &str| match tag_type {
        lofty::tag::TagType::Ape => crate::ape::mapped(key),
        _ => mapped_key(tag_type, key),
    };

    for (key, _) in read_unknown_inner(path)? {
        let stale = mapped(&key).is_some_and(|item| credits.contains(&item));
        let edited = changes.iter().any(|change| match &change.field {
            Field::Custom(row) | Field::Unknown(row) => row.eq_ignore_ascii_case(&key),
            _ => false,
        });

        if stale && !edited {
            changes.push(Change {
                field: Field::Unknown(key),
                value: None,
            });
        }
    }

    Ok(changes)
}

/// A list field's names, or None where the value writes as the one string it is.
pub(crate) fn list_values<'a>(field: &Field, value: &'a str) -> Option<Vec<&'a str>> {
    if !list_field(field) {
        return None;
    }

    let parts = crate::text_tags::list_parts(value);
    (parts.len() > 1).then_some(parts)
}

/// Puts `value` under `key`, one item per name where the field is a list. ID3 keeps a list in
/// one frame split on NUL, which lofty builds for only some keys, so it gets the frame's text.
pub(super) fn put_text(
    generic: &mut Tag,
    kind: FileType,
    key: ItemKey,
    field: &Field,
    value: &str,
) {
    match list_values(field, value) {
        None => drop(generic.insert_text(key, value.to_string())),

        Some(parts) if kind == FileType::Mpeg => drop(generic.insert_text(key, parts.join("\0"))),

        Some(parts) => {
            generic.remove_key(key);
            for part in parts {
                generic.push(TagItem::new(key, ItemValue::Text(part.to_string())));
            }
        }
    }
}

fn apply_named(generic: &mut Tag, kind: FileType, changes: &[Change]) {
    for change in changes {
        // Text tags go through `text::apply_generic`, which knows the format.
        if matches!(change.field, Field::Text(_)) {
            continue;
        }
        let Some(key) = item_key(&change.field) else {
            continue;
        };
        if change.field == Field::Genre {
            generic.remove_key(key);
            if let Some(v) = &change.value {
                for part in genre::split(v) {
                    generic.push(TagItem::new(
                        ItemKey::Genre,
                        ItemValue::Text(part.to_string()),
                    ));
                }
            }
            continue;
        }
        // MP4's `©lyr` maps to the plain Lyrics key. Remove it too, or a set leaves a twin and a
        // clear gets written straight back.
        if change.field == Field::Lyrics {
            generic.remove_key(ItemKey::Lyrics);
        }
        match &change.value {
            Some(v) => put_text(generic, kind, key, &change.field, v),
            None => generic.remove_key(key),
        }
    }
}

fn apply_unknown_generic(generic: &mut Tag, tag_type: lofty::tag::TagType, changes: &[Change]) {
    for change in changes {
        let Field::Unknown(key) = &change.field else {
            continue;
        };

        // A total is cleared by the row's key, whichever of its spellings the file holds.
        if let (Some(total), None) = (total_row(tag_type, key), &change.value) {
            generic.remove_key(total);
            continue;
        }

        let Some(item_key) = mapped_key(tag_type, key) else {
            continue;
        };

        // A name the format spells another way has no frame or atom of its own to go with:
        // its value sits here under the mapped key, to set and to clear.
        match &change.value {
            Some(v) => drop(generic.insert_text(item_key, v.clone())),
            None => generic.remove_key(item_key),
        }
    }
}

fn expand_rating(changes: &[Change]) -> Vec<Change> {
    let mut out = Vec::with_capacity(changes.len() + 1);
    for change in changes {
        if change.field != Field::Rating {
            out.push(change.clone());
            continue;
        }
        let value = change
            .value
            .as_deref()
            .and_then(rating::parse_display)
            .filter(|v| *v > 0);
        out.push(Change {
            field: Field::Rating,
            value: value.map(rating::display),
        });
        out.push(Change {
            field: Field::Custom(rating::FMPS_KEY.into()),
            value: value.map(rating::fmps),
        });
    }
    out
}

fn apply_rating(generic: &mut Tag, changes: &[Change]) {
    for change in changes {
        if change.field != Field::Rating {
            continue;
        }
        match change.value.as_deref().and_then(rating::parse_display) {
            Some(v) if v > 0 => {
                generic.insert_text(ItemKey::Popularimeter, rating::popm_text(v));
            }
            _ => generic.remove_key(ItemKey::Popularimeter),
        }
    }
}

/// The comments a commit may rewrite; every other comment must come out byte for byte.
struct Touched {
    keys: Vec<String>,
    items: Vec<ItemKey>,
    rating: bool,
    /// ID3's `TIPL` list, which lofty rewrites whole.
    roles: bool,
}

impl Touched {
    fn new(changes: &[Change]) -> Self {
        let mut touched = Touched {
            keys: Vec::new(),
            items: Vec::new(),
            rating: false,
            roles: text::touches_roles(changes),
        };
        touched
            .keys
            .extend(text::freeform_keys(changes).map(str::to_string));
        for change in changes {
            match &change.field {
                Field::Custom(key) | Field::Unknown(key) => {
                    touched.keys.push(key.clone());

                    // A Vorbis total row may rewrite a joined number or a total under another
                    // spelling. Owned by key, so write_vorbis still leaves them out of lofty.
                    let spellings: &[&str] =
                        match total_row(lofty::tag::TagType::VorbisComments, key) {
                            Some(ItemKey::TrackTotal) => {
                                &["TRACKNUMBER", "TRACKTOTAL", "TOTALTRACKS"]
                            }
                            Some(ItemKey::DiscTotal) => &["DISCNUMBER", "DISCTOTAL", "TOTALDISCS"],
                            _ => &[],
                        };
                    touched.keys.extend(spellings.iter().map(|k| k.to_string()));
                }

                Field::Rating => {
                    touched.rating = true;
                    touched.items.push(ItemKey::Popularimeter);
                }

                Field::Lyrics => touched
                    .items
                    .extend([ItemKey::UnsyncLyrics, ItemKey::Lyrics]),

                Field::TrackNo => touched
                    .items
                    .extend([ItemKey::TrackNumber, ItemKey::TrackTotal]),

                Field::DiscNo => touched
                    .items
                    .extend([ItemKey::DiscNumber, ItemKey::DiscTotal]),

                Field::Text(tag) => touched.items.extend(tag.keys()),

                field => touched.items.extend(item_key(field)),
            }
        }
        touched
    }

    fn owns_named(&self, key: &str) -> bool {
        ItemKey::from_key(lofty::tag::TagType::VorbisComments, key)
            .is_some_and(|item| self.items.contains(&item))
            || (self.rating
                && key
                    .get(..7)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("RATING:")))
    }

    fn owns(&self, key: &str) -> bool {
        self.keys.iter().any(|k| k.eq_ignore_ascii_case(key)) || self.owns_named(key)
    }

    /// `key` is the frame's `mpeg_unknown_key`: a TXXX by its description, a PRIV by its owner.
    fn owns_frame(&self, id: &str, key: &str, pictures: bool) -> bool {
        if id == "APIC" {
            return pictures;
        }
        if id == "TIPL" && self.roles {
            return true;
        }
        self.keys.iter().any(|k| k.eq_ignore_ascii_case(key))
            || [id, key, &key.to_ascii_uppercase()]
                .into_iter()
                .filter_map(|k| ItemKey::from_key(lofty::tag::TagType::Id3v2, k))
                .any(|item| self.items.contains(&item))
    }

    fn owns_atom(&self, ident: &AtomIdent<'_>, pictures: bool) -> bool {
        let full = match ident {
            AtomIdent::Fourcc(fourcc) => fourcc.iter().copied().map(char::from).collect(),
            AtomIdent::Freeform { mean, name } => format!("----:{mean}:{name}"),
        };
        match full.as_str() {
            "covr" => return pictures,
            "gnre" => return self.items.contains(&ItemKey::Genre),
            _ => {}
        }
        let mapped = ItemKey::from_key(lofty::tag::TagType::Mp4Ilst, &full);

        // A touched name the format maps is written under the format's spelling of it, so
        // `Mood` owns the `MOOD` atom.
        let spelled =
            |k: &String| mapped.is_some() && mapped_key(lofty::tag::TagType::Mp4Ilst, k) == mapped;

        self.keys
            .iter()
            .any(|k| ilst_addresses(ident, k) || spelled(k))
            || mapped.is_some_and(|item| self.items.contains(&item))
    }
}

fn verify_fields(tmp: &Path, kind: FileType, changes: &[Change]) -> Result<(), String> {
    let custom_keys = changes.iter().filter_map(|c| match &c.field {
        Field::Custom(key) => Some(key.clone()),
        _ => None,
    });
    // The text tags read back the way the scanner reads them, raw keys and all.
    let (generic, customs, texts): (Tag, Vec<(String, Option<String>)>, _) = match kind {
        FileType::Mpeg => {
            let tag = parse_mpeg(tmp)?.id3v2().cloned().unwrap_or_default();
            let customs = custom_keys
                .map(|key| {
                    let value = tag.get_user_text(&key).map(str::to_string);
                    (key, value)
                })
                .collect();
            let generic = tag.clone().split_tag().1;
            let texts = text::read_id3(&tag, &generic);
            (generic, customs, texts)
        }
        FileType::Flac | FileType::Opus => {
            let tag = vorbis_comments(tmp, kind)?;
            let customs = custom_keys
                .map(|key| {
                    let value = tag.get(&key).map(str::to_string);
                    (key, value)
                })
                .collect();
            let generic = tag.clone().split_tag().1;
            let texts = text::read_vorbis(&tag, &generic);
            (generic, customs, texts)
        }
        FileType::Mp4 => {
            let tag = parse_mp4(tmp)?.ilst().cloned().unwrap_or_default();
            let customs = custom_keys
                .map(|key| {
                    let value = tag
                        .get(&ilst_ident(&tag, &key))
                        .and_then(|atom| atom.data().find_map(atom_text));
                    (key, value)
                })
                .collect();
            let generic = split_ilst(tag.clone()).1;
            let texts = text::read_ilst(&tag, &generic);
            (generic, customs, texts)
        }
        FileType::WavPack | FileType::Ape | FileType::Mpc => {
            let tag = parse_ape(tmp, kind)?;
            let customs = custom_keys
                .map(|key| {
                    let value = tag.get(&key).and_then(|item| item.value().text());
                    let value = value.map(str::to_string);
                    (key, value)
                })
                .collect();
            let generic = crate::ape::generic(tag.clone());
            let texts = text::read_ape(&tag, &generic);
            (generic, customs, texts)
        }
        _ => unreachable!("file_type only passes writable formats"),
    };
    let tag_type = kind.primary_tag_type();
    let unknowns: Vec<(String, UnknownValue)> =
        if changes.iter().any(|c| matches!(c.field, Field::Unknown(_))) {
            read_unknown_inner(tmp)?
        } else {
            Vec::new()
        };
    for change in changes {
        if change.field == Field::Rating {
            if kind == FileType::Mp4 {
                continue;
            }
            let expected = change
                .value
                .as_deref()
                .and_then(rating::parse_display)
                .map(rating::stars);
            let got = generic
                .get_string(ItemKey::Popularimeter)
                .and_then(rating::parse_popm_text)
                .filter(|v| *v > 0)
                .map(rating::stars);
            if got != expected {
                return Err(format!(
                    "verify: rating read back {got:?} stars, expected {expected:?}"
                ));
            }
            continue;
        }

        if change.field == Field::Genre {
            let expected = change
                .value
                .as_deref()
                .map(genre::canonical)
                .filter(|v| !v.is_empty());
            let read_back =
                Some(genre::join(generic.get_strings(ItemKey::Genre))).filter(|v| !v.is_empty());
            if read_back != expected {
                return Err(format!(
                    "verify: {:?} read back {:?}, expected {:?}",
                    change.field, read_back, expected
                ));
            }
            continue;
        }
        if let Field::Text(tag) = change.field {
            let read_back = Some(texts.get(tag).to_string()).filter(|v| !v.is_empty());
            let expected = text::expected(&change.field, change.value.as_deref());
            if read_back != expected {
                return Err(format!(
                    "verify: {:?} read back {:?}, expected {:?}",
                    change.field, read_back, expected
                ));
            }
            continue;
        }

        // Several names come back as several values, which the scanner joins.
        if let Some(value) = change.value.as_deref()
            && list_values(&change.field, value).is_some()
            && let Some(key) = item_key(&change.field)
        {
            let read_back = crate::text_tags::join(generic.get_strings(key));
            let expected = text::expected(&change.field, Some(value)).unwrap_or_default();
            if read_back != expected {
                return Err(format!(
                    "verify: {:?} read back {read_back:?}, expected {expected:?}",
                    change.field
                ));
            }
            continue;
        }

        let read_back = match &change.field {
            Field::Custom(key) => customs
                .iter()
                .find(|(k, _)| k == key)
                .and_then(|(_, v)| v.clone()),
            // A name the format maps is stored, and listed, under the format's spelling of it:
            // `Mood` comes back as `MOOD`. Looking only under the name as given would refuse
            // a write that landed.
            Field::Unknown(key) => unknowns
                .iter()
                .find(|(k, _)| k == key)
                .or_else(|| {
                    let label = mapped_key(tag_type, key)
                        .and_then(|mapped| read::mapped_label(mapped, tag_type))?;
                    unknowns.iter().find(|(k, _)| *k == label)
                })
                .map(|(_, v)| v.display()),
            named => read_named(&generic, named),
        };
        let (read_back, expected) = match change.field {
            Field::TrackNo | Field::DiscNo => (
                read_back.as_deref().map(number_form),
                change.value.as_deref().map(number_form),
            ),
            _ => (read_back, change.value.clone()),
        };
        if read_back != expected {
            return Err(format!(
                "verify: {:?} read back {:?}, expected {:?}",
                change.field, read_back, expected
            ));
        }
    }
    Ok(())
}

fn read_named(generic: &Tag, field: &Field) -> Option<String> {
    let key = item_key(field).expect("named fields have keys");
    generic
        .get_string(key)
        .or_else(|| match field {
            Field::Lyrics => generic.get_string(ItemKey::Lyrics),
            _ => None,
        })
        .map(str::to_string)
}

fn file_type(path: &Path) -> Result<FileType, WriteError> {
    if let Some(kind) = crate::ape::kind_of(path) {
        return Ok(kind);
    }
    let kind = Probe::open(path)
        .map_err(|e| format!("open: {e}"))?
        .guess_file_type()
        .map_err(|e| format!("probe: {e}"))?
        .file_type()
        .ok_or_else(|| {
            WriteError::refused(
                Refusal::Format,
                format!("unrecognized format: {}", path.display()),
            )
        })?;
    let kind = crate::tag_source::settled(path, kind);
    match kind {
        FileType::Mpeg | FileType::Flac | FileType::Opus | FileType::WavPack | FileType::Ape => {
            Ok(kind)
        }
        // One with a magic is known by now.
        FileType::Mpc => Err(WriteError::refused(
            Refusal::OldMusepack,
            format!(
                "writing tags into a Musepack file from before version 7 is not supported: {}",
                path.display()
            ),
        )),
        // Refuse absolute fragment offsets and `sidx`: lofty patches one moof's base offset and
        // never a sidx, so verify would pass a silently unplayable file.
        FileType::Mp4 if crate::mp4::has_absolute_fragment_offsets(path) => {
            Err(WriteError::refused(
                Refusal::FragmentedMp4,
                format!(
                    "writing tags into a fragmented MP4 with absolute offsets is not supported: {}",
                    path.display()
                ),
            ))
        }
        FileType::Mp4 => Ok(kind),
        other => Err(WriteError::refused(
            Refusal::Format,
            format!("writing {other:?} tags is not supported yet"),
        )),
    }
}

/// Whether a file the scanner parsed holds the lyrics `read` would give. Only the formats and
/// the one tag it reads count, or a track would claim lyrics no panel shows.
pub(crate) fn holds_lyrics(file: &lofty::file::TaggedFile) -> bool {
    let read = matches!(
        file.file_type(),
        FileType::Mpeg
            | FileType::Flac
            | FileType::Opus
            | FileType::Mp4
            | FileType::WavPack
            | FileType::Ape
            | FileType::Mpc
    );

    read && file.primary_tag().is_some_and(|tag| {
        [ItemKey::UnsyncLyrics, ItemKey::Lyrics]
            .into_iter()
            .flat_map(|key| tag.get_strings(key))
            .any(|text| !text.trim().is_empty())
    })
}

pub fn readable(path: &Path) -> Result<(), String> {
    catch_unwind(AssertUnwindSafe(|| {
        let Ok(kind) = file_type(path) else {
            return Ok(());
        };
        match kind {
            FileType::Mpeg => parse_mpeg(path).map(drop),
            FileType::Flac => parse_flac(path).map(drop),
            FileType::Mp4 => parse_mp4(path).map(drop),
            FileType::Opus => parse_opus(path).map(drop),
            FileType::WavPack | FileType::Ape | FileType::Mpc => parse_ape(path, kind).map(drop),
            _ => Ok(()),
        }
    }))
    .unwrap_or_else(|_| Err(format!("tag parser panicked on {}", path.display())))
}

fn parse_opts() -> ParseOptions {
    crate::parse_opts().read_properties(false)
}

fn parse_mpeg(path: &Path) -> Result<MpegFile, String> {
    let mut source = crate::tag_source::open(path).map_err(|e| format!("open: {e}"))?;
    MpegFile::read_from(&mut source, parse_opts()).map_err(|e| format!("parse: {e}"))
}

fn parse_flac(path: &Path) -> Result<FlacFile, String> {
    let mut source = crate::tag_source::open(path).map_err(|e| format!("open: {e}"))?;
    FlacFile::read_from(&mut source, parse_opts()).map_err(|e| format!("parse: {e}"))
}

fn parse_mp4(path: &Path) -> Result<Mp4File, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    Mp4File::read_from(&mut file, parse_opts()).map_err(|e| format!("parse: {e}"))
}

#[cfg(test)]
pub(crate) use tests::{
    ape_file, flac_file, m4a_file, mp3_file, musepack_file, opus_file, scratch, wavpack_file,
};

#[cfg(test)]
mod tests;
