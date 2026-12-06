//! lofty rewrites files in place and a failed write can leave one unrecoverable, so a commit writes
//! and verifies a clone, then renames it over the original.

use std::borrow::Cow;
use std::cell::Cell;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType};
use lofty::flac::FlacFile;
use lofty::id3::v2::{Frame, FrameId, Id3v2Tag};
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::ogg::{OggPictureStorage, OpusFile, VorbisComments};
use lofty::picture::{MimeType, Picture, PictureInformation, PictureType};
use lofty::prelude::*;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, ItemValue, Tag, TagItem};

use crate::art;
use crate::embed_tag;
use crate::genre;
use crate::ogg;
use crate::rating;
use crate::replaygain::{self, ReplayGain};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Genre,
    Year,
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
        [
            PicKind::Front,
            PicKind::Back,
            PicKind::Media,
            PicKind::Artist,
        ]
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
        ItemKey::TrackNumber => Field::TrackNo,
        ItemKey::DiscNumber => Field::DiscNo,
        ItemKey::Comment => Field::Comment,
        ItemKey::Composer => Field::Composer,
        ItemKey::TrackTitleSortOrder => Field::TitleSort,
        ItemKey::TrackArtistSortOrder => Field::ArtistSort,
        ItemKey::AlbumArtistSortOrder => Field::AlbumArtistSort,
        ItemKey::AlbumTitleSortOrder => Field::AlbumSort,
        ItemKey::UnsyncLyrics | ItemKey::Lyrics => Field::Lyrics,
        _ => return None,
    })
}

pub fn read(path: &Path) -> Result<Vec<(Field, String)>, String> {
    catch_unwind(AssertUnwindSafe(|| read_inner(path)))
        .unwrap_or_else(|_| Err(format!("tag parser panicked on {}", path.display())))
}

fn read_inner(path: &Path) -> Result<Vec<(Field, String)>, String> {
    let kind = file_type(path)?;
    let mut out = Vec::new();
    match kind {
        FileType::Mpeg => {
            let tag = parse_mpeg(path)?.id3v2().cloned().unwrap_or_default();
            named_fields(tag.clone().split_tag().1, &mut out);
            for frame in &tag {
                if let Frame::UserText(f) = frame {
                    if f.description.eq_ignore_ascii_case(rating::FMPS_KEY) {
                        continue;
                    }

                    if embed_tag::is_key(&f.description) {
                        continue;
                    }
                    out.push((
                        Field::Custom(f.description.to_string()),
                        f.content.to_string(),
                    ));
                }
            }
        }
        FileType::Flac | FileType::Opus => {
            let tag = vorbis_comments(path, kind)?;
            named_fields(tag.clone().split_tag().1, &mut out);
            for (key, value) in tag.items() {
                if key.eq_ignore_ascii_case(rating::FMPS_KEY)
                    || key
                        .get(..7)
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("RATING:"))
                {
                    continue;
                }
                if embed_tag::is_key(key) {
                    continue;
                }
                if ItemKey::from_key(lofty::tag::TagType::VorbisComments, key).is_none() {
                    out.push((Field::Custom(key.to_string()), value.to_string()));
                }
            }
        }
        FileType::Mp4 => {
            let (remainder, generic) =
                split_ilst(parse_mp4(path)?.ilst().cloned().unwrap_or_default());
            named_fields(generic, &mut out);
            for atom in &*remainder {
                let key = ilst_key(atom.ident());

                if is_fmps_atom(atom.ident()) || embed_tag::is_key(&key) {
                    continue;
                }
                for text in atom.data().filter_map(atom_text) {
                    out.push((Field::Custom(key.clone()), text));
                }
            }
        }
        _ => unreachable!("file_type only passes writable formats"),
    }
    if let Some(value) = rating::read(path, kind).filter(|v| *v > 0) {
        out.push((Field::Rating, rating::display(value)));
    }
    Ok(out)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnknownValue {
    Text(String),
    Binary(usize),
}

impl UnknownValue {
    pub fn display(&self) -> String {
        match self {
            UnknownValue::Text(text) => text.clone(),
            UnknownValue::Binary(bytes) => format!("{} binary", human_bytes(*bytes)),
        }
    }
}

fn human_bytes(bytes: usize) -> String {
    let mut value = bytes as f64;
    let mut unit = "B";
    for next in ["KB", "MB", "GB"] {
        if value < 1000. {
            break;
        }
        value /= 1000.;
        unit = next;
    }
    match unit {
        "B" => format!("{bytes} B"),
        _ => format!("{value:.1} {unit}"),
    }
}

fn unknown_excluded(key: &str) -> bool {
    let name = key.rsplit(':').next().unwrap_or(key);
    if name.eq_ignore_ascii_case(rating::FMPS_KEY) || embed_tag::is_key(key) {
        return true;
    }
    ["RATING:", "REPLAYGAIN_"].iter().any(|prefix| {
        key.get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    })
}

fn unknown_item_excluded(key: ItemKey) -> bool {
    matches!(
        key,
        ItemKey::Popularimeter
            | ItemKey::ReplayGainTrackGain
            | ItemKey::ReplayGainTrackPeak
            | ItemKey::ReplayGainAlbumGain
            | ItemKey::ReplayGainAlbumPeak
    )
}

pub fn read_unknown(path: &Path) -> Result<Vec<(String, UnknownValue)>, String> {
    catch_unwind(AssertUnwindSafe(|| read_unknown_inner(path)))
        .unwrap_or_else(|_| Err(format!("tag parser panicked on {}", path.display())))
}

fn read_unknown_inner(path: &Path) -> Result<Vec<(String, UnknownValue)>, String> {
    let kind = file_type(path)?;
    let mut out = Vec::new();
    match kind {
        FileType::Mpeg => {
            let (remainder, generic) = parse_mpeg(path)?
                .id3v2()
                .cloned()
                .unwrap_or_default()
                .split_tag();
            mapped_unknowns(&generic, lofty::tag::TagType::Id3v2, None, &mut out);
            for frame in &*remainder {
                let (key, value) = match frame {
                    Frame::UserText(f) => (
                        f.description.to_string(),
                        UnknownValue::Text(f.content.to_string()),
                    ),
                    Frame::UserUrl(f) => (
                        f.description.to_string(),
                        UnknownValue::Text(f.content.to_string()),
                    ),
                    Frame::Text(f) => (
                        frame.id_str().to_string(),
                        UnknownValue::Text(f.value.to_string()),
                    ),
                    Frame::Url(f) => (
                        frame.id_str().to_string(),
                        UnknownValue::Text(f.url().to_string()),
                    ),
                    Frame::Timestamp(f) => (
                        frame.id_str().to_string(),
                        UnknownValue::Text(f.timestamp.to_string()),
                    ),
                    Frame::Private(f) => (
                        format!("PRIV:{}", f.owner),
                        UnknownValue::Binary(f.private_data.len()),
                    ),
                    Frame::UniqueFileIdentifier(f) => (
                        format!("UFID:{}", f.owner),
                        UnknownValue::Binary(f.identifier.len()),
                    ),
                    Frame::Binary(f) => (
                        frame.id_str().to_string(),
                        UnknownValue::Binary(f.data.len()),
                    ),
                    _ => continue,
                };
                push_unknown(&mut out, key, value);
            }
        }
        FileType::Flac | FileType::Opus => {
            let tag = vorbis_comments(path, kind)?;
            let vendor = tag.vendor().to_string();
            let (remainder, generic) = tag.split_tag();
            mapped_unknowns(
                &generic,
                lofty::tag::TagType::VorbisComments,
                Some(&vendor),
                &mut out,
            );
            for (key, value) in remainder.items() {
                push_unknown(
                    &mut out,
                    key.to_string(),
                    UnknownValue::Text(value.to_string()),
                );
            }
        }
        FileType::Mp4 => {
            let (remainder, generic) =
                split_ilst(parse_mp4(path)?.ilst().cloned().unwrap_or_default());
            mapped_unknowns(&generic, lofty::tag::TagType::Mp4Ilst, None, &mut out);
            for atom in &*remainder {
                let key = ilst_key(atom.ident());
                for value in atom.data().filter_map(atom_unknown) {
                    push_unknown(&mut out, key.clone(), value);
                }
            }
        }
        _ => unreachable!("file_type only passes writable formats"),
    }
    out.retain(|(key, _)| !unknown_excluded(key));
    Ok(out)
}

fn mapped_unknowns(
    generic: &Tag,
    tag_type: lofty::tag::TagType,
    vendor: Option<&str>,
    out: &mut Vec<(String, UnknownValue)>,
) {
    for item in generic.items() {
        let key = item.key();
        if field_of(key).is_some() || unknown_item_excluded(key) {
            continue;
        }
        let value = match item.value() {
            ItemValue::Text(text) | ItemValue::Locator(text) => {
                if key == ItemKey::EncoderSoftware && vendor == Some(text.as_str()) {
                    continue;
                }
                UnknownValue::Text(text.clone())
            }
            ItemValue::Binary(bytes) => UnknownValue::Binary(bytes.len()),
        };

        let label = match key.map_key(tag_type) {
            Some(mapped) if tag_type == lofty::tag::TagType::Mp4Ilst => ilst_label(mapped),
            Some(mapped) => mapped.to_string(),
            None => format!("{key:?}"),
        };

        // TRACKTOTAL and TOTALTRACKS both land on one row. Two that agree are one total.
        let total = matches!(key, ItemKey::TrackTotal | ItemKey::DiscTotal);
        if total && let UnknownValue::Text(text) = &value {
            let repeat = out.iter().any(|(k, v)| {
                k == &label
                    && matches!(v, UnknownValue::Text(prior) if prior.split("; ").any(|p| p == text))
            });
            if repeat {
                continue;
            }
        }

        push_unknown(out, label, value);
    }
}

fn push_unknown(out: &mut Vec<(String, UnknownValue)>, key: String, value: UnknownValue) {
    if let UnknownValue::Text(text) = &value {
        let prior = out
            .iter_mut()
            .find(|(k, v)| k == &key && matches!(v, UnknownValue::Text(_)));

        if let Some((_, UnknownValue::Text(existing))) = prior {
            existing.push_str("; ");
            existing.push_str(text);
            return;
        }
    }

    out.push((key, value));
}

pub fn supported(path: &Path) -> bool {
    file_type(path).is_ok()
}

fn named_fields(generic: Tag, out: &mut Vec<(Field, String)>) {
    let genres = genre::join(generic.get_strings(ItemKey::Genre));
    let mut genre_taken = false;
    for item in generic.items() {
        let ItemValue::Text(text) = item.value() else {
            continue;
        };
        match field_of(item.key()) {
            Some(Field::Genre) if genre_taken => {}
            Some(Field::Genre) => {
                genre_taken = true;
                out.push((Field::Genre, genres.clone()));
            }
            Some(field) => out.push((field, text.clone())),
            None => {}
        }
    }
}

fn embedded_pictures(
    path: &Path,
    kind: FileType,
) -> Result<Vec<(PictureType, Vec<u8>, String)>, String> {
    Ok(match kind {
        FileType::Mpeg => parse_mpeg(path)?
            .id3v2()
            .cloned()
            .unwrap_or_default()
            .split_tag()
            .1
            .pictures()
            .iter()
            .map(pic_tuple)
            .collect(),
        FileType::Flac => parse_flac(path)?
            .pictures()
            .iter()
            .map(|(picture, _)| pic_tuple(picture))
            .collect(),
        FileType::Opus => parse_opus(path)?
            .vorbis_comments()
            .pictures()
            .iter()
            .map(|(picture, _)| pic_tuple(picture))
            .collect(),
        // MP4 has no picture type: every `covr` reads back as `Other`, which the front slot owns.
        FileType::Mp4 => split_ilst(parse_mp4(path)?.ilst().cloned().unwrap_or_default())
            .1
            .pictures()
            .iter()
            .map(pic_tuple)
            .collect(),
        _ => unreachable!("file_type only passes writable formats"),
    })
}

fn pic_tuple(picture: &Picture) -> (PictureType, Vec<u8>, String) {
    let mime = match (art::sniff(picture.data()), picture.mime_type()) {
        (Some(sniffed), _) => sniffed.to_string(),
        (None, Some(MimeType::Unknown(_)) | None) => String::new(),
        (None, Some(mime)) => mime.as_str().to_string(),
    };
    (picture.pic_type(), picture.data().to_vec(), mime)
}

pub fn read_pictures(path: &Path) -> Result<Vec<(PicKind, Vec<u8>, String)>, String> {
    catch_unwind(AssertUnwindSafe(|| read_pictures_inner(path)))
        .unwrap_or_else(|_| Err(format!("tag parser panicked on {}", path.display())))
}

fn read_pictures_inner(path: &Path) -> Result<Vec<(PicKind, Vec<u8>, String)>, String> {
    let kind = file_type(path)?;
    let mut out: Vec<(PicKind, Vec<u8>, String)> = embedded_pictures(path, kind)?
        .into_iter()
        .filter_map(|(pic_type, data, mime)| {
            PicKind::from_type(pic_type).map(|slot| (slot, data, mime))
        })
        .collect();

    if kind == FileType::Mpeg
        && let Some(front) = out.iter_mut().find(|(k, _, _)| *k == PicKind::Front)
        && let Some((data, mime)) = art::unsync_apic(path, art::ArtKind::Front)
    {
        front.1 = data;
        front.2 = mime;
    }
    Ok(out)
}

/// Why a commit failed. Display is the English detail, for logs. Whatever the cause, the file was
/// left as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteError {
    refusal: Option<Refusal>,
    failure: Option<Failure>,
    detail: String,
}

/// A file the writer won't touch because it couldn't write it back without losing something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Format,
    FragmentedMp4,
    Tempo,
    OpusReplayGain,
    OpusStream,
    OpusHeader,
    OpusComment,
    OpusCover,
    Mp3Frame(String),
    Mp4Entry,
    Mp4Atom(String),
    /// More than one name points at the file, and the rename would leave the others behind.
    HardLinked,
    /// MP4 stores covers without a kind, so only the front cover has a place to go.
    Mp4CoverKind,
}

/// A commit that stopped for a reason other than the file's layout, by the step it stopped at.
/// The file was left as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Missing,
    NotAFile,
    /// The file's tags or structure couldn't be read. The detail is the reader's text.
    Unreadable,
    ReadOnly,
    FolderReadOnly,
    DiskFull,
    Copy,
    Write,
    /// The rewritten copy didn't read back as it should.
    Verify,
    Replace,
    Crashed,
}

impl WriteError {
    pub fn refused(refusal: Refusal, detail: String) -> Self {
        WriteError {
            refusal: Some(refusal),
            failure: None,
            detail,
        }
    }

    pub fn failed(failure: Failure, detail: String) -> Self {
        WriteError {
            refusal: None,
            failure: Some(failure),
            detail,
        }
    }

    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    pub fn refusal(&self) -> Option<&Refusal> {
        self.refusal.as_ref()
    }

    pub fn detail(&self) -> &str {
        &self.detail
    }
}

impl WriteError {
    fn stopped_at(self, stage: Stage, path: &Path) -> WriteError {
        if self.refusal.is_some() || self.failure.is_some() {
            return self;
        }

        let failure = match stage {
            Stage::Read => match fs::metadata(path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Failure::Missing,
                Ok(meta) if meta.is_dir() => Failure::NotAFile,
                _ => Failure::Unreadable,
            },
            Stage::Copy => Failure::Copy,
            Stage::Write => Failure::Write,
            Stage::Verify => Failure::Verify,
            Stage::Land => Failure::Replace,
        };
        WriteError::failed(failure, self.detail)
    }
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail)
    }
}

impl From<String> for WriteError {
    fn from(detail: String) -> Self {
        WriteError {
            refusal: None,
            failure: None,
            detail,
        }
    }
}

impl From<&str> for WriteError {
    fn from(detail: &str) -> Self {
        detail.to_string().into()
    }
}

impl From<WriteError> for String {
    fn from(error: WriteError) -> Self {
        error.detail
    }
}

pub fn commit(path: &Path, changes: &[Change]) -> Result<(), WriteError> {
    commit_with(path, changes, &[])
}

pub fn commit_with(
    path: &Path,
    changes: &[Change],
    pictures: &[PicChange],
) -> Result<(), WriteError> {
    let real = landing(path).map_err(|e| e.stopped_at(Stage::Read, path))?;
    let tmp = tmp_path(&real);
    let _writing = Writing::start(&tmp);

    let stage = Cell::new(Stage::Read);
    let result = catch_unwind(AssertUnwindSafe(|| {
        commit_inner(&real, &tmp, changes, pictures, &stage)
    }))
    .unwrap_or_else(|_| {
        let detail = format!("tag parser panicked on {}", path.display());
        Err(WriteError::failed(Failure::Crashed, detail))
    });
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(|e| e.stopped_at(stage.get(), &real))
}

/// Where a commit had got to, so an error without a reason of its own still says which step
/// stopped it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Read,
    Copy,
    Write,
    Verify,
    Land,
}

/// The clones this rox is writing right now, which a sweep never touches however old they look.
static WRITING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

struct Writing(PathBuf);

impl Writing {
    fn start(tmp: &Path) -> Writing {
        WRITING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(tmp.to_path_buf());
        Writing(tmp.to_path_buf())
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        let mut writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(ix) = writing.iter().position(|tmp| *tmp == self.0) {
            writing.swap_remove(ix);
        }
    }
}

/// No commit comes near this. A slower bound costs only disk space for a while, where a faster
/// one could take a clone that another rox on the same library is still verifying.
const STALE_CLONE: Duration = Duration::from_secs(24 * 60 * 60);

/// Removes clones a crashed write left behind, found by a scan of `root`. One goes only when it
/// is a plain file a day old or more, no write here owns it, it sits inside `root`, and the file
/// it was cloned from is still beside it. A rename's hop uses the same name and is the track
/// itself until the second rename, so a clone with nothing beside it stays.
pub fn sweep_clones(root: &Path, clones: &[PathBuf]) {
    let Ok(root) = fs::canonicalize(root) else {
        return;
    };
    let writing = WRITING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();

    for clone in clones {
        if !stale_clone(&root, clone, &writing) {
            continue;
        }

        match fs::remove_file(clone) {
            Ok(()) => log::info!(
                "swept {}, left by a write that didn't finish",
                clone.display()
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => log::warn!("couldn't sweep {}: {e}", clone.display()),
        }
    }
}

fn stale_clone(root: &Path, clone: &Path, writing: &[PathBuf]) -> bool {
    let Ok(meta) = fs::symlink_metadata(clone) else {
        return false;
    };
    let old = meta
        .modified()
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age >= STALE_CLONE);
    if !meta.is_file() || !old || writing.iter().any(|tmp| tmp == clone) {
        return false;
    }

    let inside = clone
        .parent()
        .and_then(|folder| fs::canonicalize(folder).ok())
        .is_some_and(|folder| folder.starts_with(root));
    let original = clone
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_suffix(CLONE_SUFFIX))
        .map(|name| clone.with_file_name(name));
    let beside = original.is_some_and(|original| {
        fs::symlink_metadata(original).is_ok_and(|meta| meta.is_file() || meta.is_symlink())
    });

    inside && beside
}

/// The file a commit lands on. A rename onto a symlink would swap the link for a copy and leave
/// its target with the old tags, so a link is followed to its target and the clone is made beside
/// that, where the rename stays on one filesystem. The scanner follows links the same way, so
/// this is the file the library already shows.
fn landing(path: &Path) -> Result<PathBuf, WriteError> {
    let linked = fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    let real = match linked {
        true => fs::canonicalize(path).map_err(|e| format!("open: {e}"))?,
        false => path.to_path_buf(),
    };

    if hard_links(&real) > 1 {
        return Err(WriteError::refused(
            Refusal::HardLinked,
            format!("{} has more than one hard link", real.display()),
        ));
    }

    Ok(real)
}

/// How many names the file has. Windows can't tell through std, so it reads as one there.
fn hard_links(path: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;

        // A folder's count is its subfolders, which isn't what this is asking.
        fs::metadata(path).map_or(1, |meta| if meta.is_file() { meta.nlink() } else { 1 })
    }

    #[cfg(not(unix))]
    {
        let _ = path;
        1
    }
}

/// Only sub 0 is writable: a title or rating written into a cue image would apply to every track.
pub fn writes_to_file(sub: u16) -> bool {
    sub == 0
}

pub fn commit_key(
    path: &Path,
    sub: u16,
    changes: &[Change],
    pictures: &[PicChange],
) -> Result<(), WriteError> {
    if !writes_to_file(sub) {
        return Ok(());
    }
    commit_with(path, changes, pictures)
}

pub fn commit_batch(edits: &[Edit]) -> Vec<(PathBuf, Result<(), WriteError>)> {
    edits
        .iter()
        .map(|edit| {
            (
                edit.path.clone(),
                commit_with(&edit.path, &edit.changes, &edit.pictures),
            )
        })
        .collect()
}

pub fn commit_replay_gain(path: &Path, gain: ReplayGain) -> Result<(), WriteError> {
    match file_type(path) {
        Ok(FileType::Opus) => commit(path, &r128_changes(gain, false)),
        _ => commit(path, &replay_gain_changes(gain)),
    }
}

pub fn commit_embedding(path: &Path, model: &str, vec: &[f32]) -> Result<(), WriteError> {
    commit(
        path,
        &[Change {
            field: Field::Custom(embed_tag::key(model)),
            value: Some(embed_tag::encode(vec)),
        }],
    )
}

pub fn replay_gain_additions(path: &Path, gain: ReplayGain) -> Vec<Change> {
    if let Ok(FileType::Opus) = file_type(path) {
        let before = parse_opus(path)
            .ok()
            .map(|opus| replaygain::read(&Tag::from(opus.vorbis_comments().clone())));
        return r128_additions(gain, before);
    }

    replay_gain_changes(gain)
        .into_iter()
        .filter(|change| change.value.is_some())
        .collect()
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
                FileType::Flac | FileType::Opus => "BPM",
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

fn commit_inner(
    path: &Path,
    tmp: &Path,
    changes: &[Change],
    pictures: &[PicChange],
    stage: &Cell<Stage>,
) -> Result<(), WriteError> {
    let kind = file_type(path)?;
    let stream = match kind {
        FileType::Opus => Some(opus_stream(path)?),
        _ => None,
    };
    let flac_before = match kind {
        FileType::Flac => Some(flac_comments(path)?),
        _ => None,
    };
    let id3_before = match kind {
        FileType::Mpeg => id3_frames(path).ok().flatten(),
        _ => None,
    };
    let tail_before = match kind {
        FileType::Mpeg => Some(mpeg_tail(path)?),
        _ => None,
    };
    let ilst_before = match kind {
        FileType::Mp4 => crate::mp4::ilst_children(path),
        _ => None,
    };
    let id3_in_front = match kind {
        FileType::Flac => Some(flac_id3_prefix(path)?),
        _ => None,
    };
    if kind == FileType::Mp4 && pictures.iter().any(|p| p.kind != PicKind::Front) {
        return Err(WriteError::refused(
            Refusal::Mp4CoverKind,
            "MP4 stores covers without a kind, so only the front cover can be written".into(),
        ));
    }

    let changes = resolve_tempo(kind, expand_rating(changes))?;
    let numbers_before = numbers(path)?;
    let changes = changes.as_slice();
    if kind == FileType::Opus
        && changes
            .iter()
            .any(|c| matches!(c.field, Field::ReplayGain(_)))
    {
        return Err(WriteError::refused(
            Refusal::OpusReplayGain,
            "writing ReplayGain tags into Opus is not supported: Opus takes R128 gains".into(),
        ));
    }
    let audio_hash = match &stream {
        Some(_) => 0,
        None => hash_span(path, audio_span(path, kind)?)?,
    };
    let rescue = if kind == FileType::Mpeg {
        art::unsync_apic(path, art::ArtKind::Front)
    } else {
        None
    };

    let check_pictures = matches!(kind, FileType::Mpeg | FileType::Opus) || !pictures.is_empty();
    let expected_pictures = if check_pictures {
        expected_pictures(path, kind, rescue.as_ref(), pictures)?
    } else {
        Vec::new()
    };

    // A read-only file is the user saying no. The rename would replace it anyway, since that
    // only needs the folder to be writable.
    let meta = fs::metadata(path).map_err(|e| format!("stat: {e}"))?;
    if meta.permissions().readonly() {
        let detail = format!("{} is read-only", path.display());
        return Err(WriteError::failed(Failure::ReadOnly, detail));
    }

    stage.set(Stage::Copy);
    let rescued = rescue.is_some();
    rox_package::fresh::copy_replacing(path, tmp).map_err(|e| {
        let failure = match e.kind() {
            std::io::ErrorKind::PermissionDenied => Failure::FolderReadOnly,
            std::io::ErrorKind::StorageFull => Failure::DiskFull,
            _ => Failure::Copy,
        };
        WriteError::failed(failure, format!("copy for write: {e}"))
    })?;

    stage.set(Stage::Write);
    write_tags(tmp, kind, changes, rescue, pictures)?;

    stage.set(Stage::Verify);
    verify_fields(tmp, kind, changes)?;
    verify_numbers(&numbers_before, tmp, changes)?;
    if check_pictures {
        verify_pictures(tmp, kind, &expected_pictures)?;
    }
    if let Some(before) = &stream {
        verify_opus(before, tmp, changes)?;
    } else if hash_span(tmp, audio_span(tmp, kind)?)? != audio_hash {
        return Err("audio stream changed across the write".into());
    }
    if let Some(before) = &flac_before {
        verify_comments(before, &flac_comments(tmp)?, changes)?;
    }

    let touched = Touched::new(changes);
    if let Some(before) = &id3_before {
        let owned_pictures = !pictures.is_empty() || rescued;
        verify_id3(before, tmp, &touched, owned_pictures)?;
    }
    if let Some(before) = &tail_before
        && *before != mpeg_tail(tmp)?
    {
        return Err("verify: the ID3v1 or APE tag changed across the write".into());
    }
    if let Some(before) = &id3_in_front
        && *before != flac_id3_prefix(tmp)?
    {
        return Err("verify: the ID3 tag in front of the FLAC changed across the write".into());
    }
    if let Some(before) = &ilst_before {
        verify_mp4(before, tmp, &touched, !pictures.is_empty())?;
    }

    stage.set(Stage::Land);

    // Flush before the rename, or a power cut can leave a truncated file. Needs write access:
    // Windows' FlushFileBuffers rejects a read-only handle.
    fs::OpenOptions::new()
        .write(true)
        .open(tmp)
        .and_then(|f| f.sync_all())
        .map_err(|e| format!("sync clone: {e}"))?;
    fs::rename(tmp, path).map_err(|e| format!("rename over original: {e}"))?;
    sync_folder(path);

    Ok(())
}

/// The rename is only on disk once the folder is. A failure here can't undo a rename that
/// already happened, so it's left to the system's own flush.
fn sync_folder(path: &Path) {
    #[cfg(unix)]
    if let Some(folder) = path.parent() {
        let _ = fs::File::open(folder).and_then(|folder| folder.sync_all());
    }

    #[cfg(not(unix))]
    let _ = path;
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
            // Padding past the tag's declared size makes lofty's write probe miss the audio.
            fold_tag_gap(&mut file)?;

            // A tag this can't walk goes through lofty alone, without the frame check.
            let before = id3_frames(tmp).ok().flatten();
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
            apply_named(&mut generic, changes);
            drop_cleared_totals(&mut generic, changes);
            apply_rating(&mut generic, changes);
            if let Some((data, mime)) = rescue {
                set_front_picture(&mut generic, data, &mime);
            }

            apply_pictures(&mut generic, pictures);
            let mut tag = remainder.merge_tag(generic);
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
            apply_pictures_ogg(&mut flac, pictures);
            file.rewind().map_err(|e| format!("rewind: {e}"))?;
            flac.save_to(&mut file, WriteOptions::default())
                .map_err(|e| format!("write: {e}").into())
        }
        FileType::Opus => {
            let mut opus = parse_opus_with(tmp, parse_opts().implicit_conversions(false))?;
            let tag = opus.vorbis_comments_mut();
            restore_number_keys(tag, &ogg::Stream::read(tmp)?.tags);
            write_vorbis(tag, changes);
            apply_pictures_ogg(tag, pictures);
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
            apply_named(&mut generic, changes);
            // No apply_rating on MP4: lofty maps the popularimeter to the `rate` atom, which no
            // player reads as stars.
            apply_mp4_covers(&mut generic, pictures);
            let mut ilst = remainder.merge_tag(generic);
            if let Some(before) = &before {
                let touched = Touched::new(changes);
                ilst = keep_unowned_atoms(ilst, before, tmp, &touched, !pictures.is_empty())?;
            }
            mp4.set_ilst(ilst);
            file.rewind().map_err(|e| format!("rewind: {e}"))?;
            mp4.save_to(&mut file, WriteOptions::default())
                .map_err(|e| format!("write: {e}").into())
        }
        _ => unreachable!("file_type only passes writable formats"),
    }
}

fn write_vorbis(tag: &mut VorbisComments, changes: &[Change]) {
    apply_raw_vorbis(tag, changes);
    let changes = &set_joined_numbers(tag, changes);

    // lofty's generic tag renames keys and eats ENCODER, so only named fields go through it. A
    // total stays out too: a number edit leaves it alone, and lofty would rename TOTALDISCS.
    let touched = Touched::new(changes);
    let mut named = VorbisComments::default();
    let mut places: Vec<Place> = Vec::new();
    let items: Vec<(String, String)> = tag.take_items().collect();
    for (key, value) in items {
        if touched.owns_named(&key)
            && total_row(lofty::tag::TagType::VorbisComments, &key).is_none()
        {
            if !places
                .iter()
                .any(|place| place.key.eq_ignore_ascii_case(&key))
            {
                let at = tag.items().count();
                places.push(Place {
                    at,
                    key: key.clone(),
                });
            }
            named.push(key, value);
        } else {
            tag.push(key, value);
        }
    }
    split_joined(&mut named, tag, "TRACKNUMBER", ItemKey::TrackTotal);
    split_joined(&mut named, tag, "DISCNUMBER", ItemKey::DiscTotal);

    let (remainder, mut generic) = named.split_tag();
    apply_named(&mut generic, changes);
    apply_rating(&mut generic, changes);
    let written: Vec<(String, String)> = remainder
        .merge_tag(generic)
        .items()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();

    put_back(tag, &places, written);
}

/// lofty's generic tag hands every edited comment back under an uppercase key, so this puts each
/// one where the file had its first comment of that name, spelled the way the file spelled it.
/// A name the file didn't have goes at the end.
fn put_back(tag: &mut VorbisComments, places: &[Place], written: Vec<(String, String)>) {
    let mut written: Vec<Option<(String, String)>> = written.into_iter().map(Some).collect();
    let items: Vec<(String, String)> = tag.take_items().collect();
    let mut items = items.into_iter();

    let mut kept = 0;
    for place in places {
        for item in items.by_ref().take(place.at - kept) {
            tag.push(item.0, item.1);
        }
        kept = place.at;

        for slot in written.iter_mut() {
            if let Some((_, value)) = slot.take_if(|(key, _)| key.eq_ignore_ascii_case(&place.key))
            {
                tag.push(place.key.clone(), value);
            }
        }
    }

    for item in items {
        tag.push(item.0, item.1);
    }
    for (key, value) in written.into_iter().flatten() {
        tag.push(key, value);
    }
}

/// An edited name's first comment: how many kept comments came before it, and its key as stored.
struct Place {
    at: usize,
    key: String,
}

/// lofty's reader capitalises TRACKNUMBER and DISCNUMBER whatever case the file had. Each one
/// takes back the key the file stored, matched in order against the raw comment packet.
fn restore_number_keys(tag: &mut VorbisComments, raw: &[u8]) {
    let Some(comments) = ogg::comments(raw) else {
        return;
    };

    let is_number =
        |k: &[u8]| k.eq_ignore_ascii_case(b"TRACKNUMBER") || k.eq_ignore_ascii_case(b"DISCNUMBER");
    let mut stored = comments
        .items
        .iter()
        .filter_map(|item| ogg::split_comment(item).map(|(key, _)| key))
        .filter(|key| is_number(key))
        .filter_map(|key| std::str::from_utf8(key).ok())
        .peekable();

    let items: Vec<(String, String)> = tag.take_items().collect();
    for (mut key, value) in items {
        // Matched by name too, in case lofty skipped a comment the packet still has.
        if is_number(key.as_bytes())
            && let Some(original) = stored.next_if(|k| k.eq_ignore_ascii_case(&key))
        {
            key = original.to_string();
        }

        tag.push(key, value);
    }
}

/// A number set on a lone joined comment like `03/12` rewrites the number part in place, so the
/// total keeps its text and its place. Returns the changes still left for the generic tag.
fn set_joined_numbers(tag: &mut VorbisComments, changes: &[Change]) -> Vec<Change> {
    let mut rest = Vec::with_capacity(changes.len());
    for change in changes {
        let number = match change.field {
            Field::TrackNo => "TRACKNUMBER",
            Field::DiscNo => "DISCNUMBER",
            _ => {
                rest.push(change.clone());
                continue;
            }
        };

        let Some(new) = change.value.as_deref() else {
            rest.push(change.clone());
            continue;
        };

        let mut items: Vec<(String, String)> = tag.take_items().collect();
        let mut comments = items
            .iter_mut()
            .filter(|(k, _)| k.eq_ignore_ascii_case(number));
        let lone = match (comments.next(), comments.next()) {
            (Some((_, v)), None) => Some(v),
            _ => None,
        };
        let total = lone
            .as_ref()
            .and_then(|v| v.split_once('/'))
            .map(|(_, total)| total.to_string());
        match (lone, total) {
            (Some(v), Some(total)) => *v = format!("{new}/{total}"),
            _ => rest.push(change.clone()),
        }

        for (k, v) in items {
            tag.push(k, v);
        }
    }

    rest
}

/// Parsed unconverted, a `3/12` reaches the generic tag whole and a number edit would drop the 12.
/// The 12 becomes a TRACKTOTAL only when `kept` has no total comment of its own.
fn split_joined(
    named: &mut VorbisComments,
    kept: &VorbisComments,
    number: &str,
    total_key: ItemKey,
) {
    let Some((n, total)) = named
        .get(number)
        .and_then(|v| v.split_once('/'))
        .map(|(n, total)| (n.to_string(), total.to_string()))
    else {
        return;
    };

    named.insert(number.to_string(), n);
    let has_total = kept
        .items()
        .any(|(key, _)| total_row(lofty::tag::TagType::VorbisComments, key) == Some(total_key));
    if !total.is_empty() && !has_total {
        let key = match total_key {
            ItemKey::DiscTotal => "DISCTOTAL",
            _ => "TRACKTOTAL",
        };
        named.push(key.to_string(), total);
    }
}

fn apply_named(generic: &mut Tag, changes: &[Change]) {
    for change in changes {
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
            Some(v) => drop(generic.insert_text(key, v.clone())),
            None => generic.remove_key(key),
        }
    }
}

/// TRCK and TPOS hold the total beside the number, so a total left alone would write `0/12`,
/// which reads back as track 0.
fn drop_cleared_totals(generic: &mut Tag, changes: &[Change]) {
    for change in changes {
        if change.value.is_some() {
            continue;
        }

        match change.field {
            Field::TrackNo => generic.remove_key(ItemKey::TrackTotal),
            Field::DiscNo => generic.remove_key(ItemKey::DiscTotal),
            _ => {}
        }
    }
}

/// lofty writes TRCK and TPOS back from parsed integers, so `03/12` comes out `3/12`. Each part
/// that still holds the same number takes back its text: the typed value where the commit set
/// it, the stored one where it didn't.
fn keep_number_text(tag: &mut Id3v2Tag, stored: &Id3v2Tag, changes: &[Change]) {
    let pairs = [
        ("TRCK", Field::TrackNo, ItemKey::TrackTotal),
        ("TPOS", Field::DiscNo, ItemKey::DiscTotal),
    ];
    for (id, number_field, total_key) in pairs {
        let id = FrameId::Valid(Cow::Borrowed(id));
        let Some(Frame::Text(mut frame)) = tag.get(&id).cloned() else {
            continue;
        };

        let typed_number = changes
            .iter()
            .find(|c| c.field == number_field)
            .map(|c| c.value.clone());
        let typed_total = changes
            .iter()
            .find(|c| match &c.field {
                Field::Unknown(key) => {
                    total_row(lofty::tag::TagType::Id3v2, key) == Some(total_key)
                }
                _ => false,
            })
            .map(|c| c.value.clone());

        let old = stored.get_text(&id).unwrap_or_default();
        let (old_number, old_total) = split_pair(old);
        let number = typed_number.unwrap_or(old_number);
        let total = typed_total.unwrap_or(old_total);

        // A part only takes the text back when it reads as the number lofty wrote.
        let (written_number, written_total) = split_pair(&frame.value);
        let part = |text: Option<String>, written: Option<String>| match (text, written) {
            (Some(text), Some(written)) if number_form(text.trim()) == written => Some(text),
            (_, written) => written,
        };
        let value = match (part(number, written_number), part(total, written_total)) {
            (Some(n), Some(t)) => format!("{n}/{t}"),
            (Some(n), None) => n,
            _ => continue,
        };

        if value != frame.value {
            frame.value = Cow::Owned(value);
            tag.insert(Frame::Text(frame));
        }
    }
}

fn split_pair(text: &str) -> (Option<String>, Option<String>) {
    let part = |s: &str| Some(s.to_string()).filter(|s| !s.is_empty());
    match text.split_once('/') {
        Some((n, t)) => (part(n), part(t)),
        None => (part(text), None),
    }
}

fn mpeg_unknown_key(frame: &Frame<'_>) -> String {
    match frame {
        Frame::UserText(f) => f.description.to_string(),
        Frame::UserUrl(f) => f.description.to_string(),
        Frame::Private(f) => format!("PRIV:{}", f.owner),
        Frame::UniqueFileIdentifier(f) => format!("UFID:{}", f.owner),
        _ => frame.id_str().to_string(),
    }
}

const ITUNES_MEAN: &str = "com.apple.iTunes";

fn ilst_key(ident: &AtomIdent<'_>) -> String {
    match ident {
        AtomIdent::Fourcc(fourcc) => fourcc.iter().copied().map(char::from).collect(),
        AtomIdent::Freeform { mean, name } if mean == ITUNES_MEAN => name.to_string(),
        AtomIdent::Freeform { mean, name } => format!("{mean}:{name}"),
    }
}

/// Matching the whole key leaks foreign-mean atoms into the custom rows and writes a
/// `com.apple.iTunes` twin on the next rating edit.
fn is_fmps_atom(ident: &AtomIdent<'_>) -> bool {
    matches!(
        ident,
        AtomIdent::Freeform { name, .. } if name.eq_ignore_ascii_case(rating::FMPS_KEY)
    )
}

fn ilst_addresses(ident: &AtomIdent<'_>, key: &str) -> bool {
    ilst_key(ident) == key || (key.eq_ignore_ascii_case(rating::FMPS_KEY) && is_fmps_atom(ident))
}

fn ilst_ident(tag: &Ilst, key: &str) -> AtomIdent<'static> {
    if let Some(existing) = tag
        .into_iter()
        .find(|atom| ilst_addresses(atom.ident(), key))
    {
        return existing.ident().clone().into_owned();
    }
    if let Some((mean, name)) = key.split_once(':') {
        return AtomIdent::Freeform {
            mean: Cow::Owned(mean.to_string()),
            name: Cow::Owned(name.to_string()),
        };
    }
    if let Some(fourcc) = fourcc_key(key) {
        return AtomIdent::Fourcc(fourcc);
    }
    AtomIdent::Freeform {
        mean: Cow::Borrowed(ITUNES_MEAN),
        name: Cow::Owned(key.to_string()),
    }
}

fn fourcc_key(key: &str) -> Option<[u8; 4]> {
    if !key.contains('©') {
        return None;
    }
    let mut out = [0u8; 4];
    let mut chars = key.chars();
    for slot in &mut out {
        *slot = u8::try_from(u32::from(chars.next()?)).ok()?;
    }
    chars.next().is_none().then_some(out)
}

fn mapped_key(tag_type: lofty::tag::TagType, key: &str) -> Option<ItemKey> {
    if tag_type != lofty::tag::TagType::Mp4Ilst {
        return ItemKey::from_key(tag_type, key);
    }
    ItemKey::from_key(tag_type, key)
        .or_else(|| ItemKey::from_key(tag_type, &format!("----:{ITUNES_MEAN}:{key}")))
        .or_else(|| ItemKey::from_key(tag_type, &format!("----:{key}")))
}

fn ilst_label(mapped: &str) -> String {
    let Some(freeform) = mapped.strip_prefix("----:") else {
        return mapped.to_string();
    };
    freeform
        .strip_prefix(ITUNES_MEAN)
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or(freeform)
        .to_string()
}

fn atom_text(data: &AtomData) -> Option<String> {
    match data {
        AtomData::UTF8(text) | AtomData::UTF16(text) => Some(text.clone()),
        _ => None,
    }
}

pub(crate) const MP4_GENRE: AtomIdent<'static> = AtomIdent::Fourcc(*b"\xa9gen");

/// Every genre in `©gen`, when it holds more than one.
pub(crate) fn mp4_genres(ilst: &Ilst) -> Option<Vec<String>> {
    let genres: Vec<String> = ilst.get(&MP4_GENRE)?.data().filter_map(atom_text).collect();

    (genres.len() > 1).then_some(genres)
}

/// lofty's split keeps only the first value of an atom, so a second genre or cover would read as
/// gone, and a write that owns them would drop it.
fn split_ilst(ilst: Ilst) -> (<Ilst as lofty::tag::SplitTag>::Remainder, Tag) {
    let genres = mp4_genres(&ilst);
    let covers: Vec<Picture> = ilst
        .pictures()
        .map(|pictures| pictures.cloned().collect())
        .unwrap_or_default();

    let (remainder, mut generic) = ilst.split_tag();

    if let Some(genres) = genres {
        generic.remove_key(ItemKey::Genre);
        for genre in genres {
            generic.push(TagItem::new(ItemKey::Genre, ItemValue::Text(genre)));
        }
    }

    if covers.len() > 1 {
        while !generic.pictures().is_empty() {
            generic.remove_picture(0);
        }
        for cover in covers {
            generic.push_picture(cover);
        }
    }

    (remainder, generic)
}

/// MP4 covers carry no kind. The first is the front and the rest stay as they are, where the
/// slot logic for typed covers would have dropped every one of them with the front.
fn apply_mp4_covers(generic: &mut Tag, pictures: &[PicChange]) {
    let mut covers = generic.pictures().to_vec();

    for change in pictures {
        match &change.data {
            Some((data, mime)) => {
                let picture = Picture::unchecked(data.clone())
                    .pic_type(PictureType::Other)
                    .mime_type(MimeType::from_str(mime))
                    .build();
                match covers.first_mut() {
                    Some(front) => *front = picture,
                    None => covers.push(picture),
                }
            }
            None if !covers.is_empty() => drop(covers.remove(0)),
            None => {}
        }
    }

    while !generic.pictures().is_empty() {
        generic.remove_picture(0);
    }
    for cover in covers {
        generic.push_picture(cover);
    }
}

fn atom_unknown(data: &AtomData) -> Option<UnknownValue> {
    Some(match data {
        AtomData::UTF8(text) | AtomData::UTF16(text) => UnknownValue::Text(text.clone()),
        AtomData::SignedInteger(n) => UnknownValue::Text(n.to_string()),
        AtomData::UnsignedInteger(n) => UnknownValue::Text(n.to_string()),
        AtomData::Bool(flag) => UnknownValue::Text(u8::from(*flag).to_string()),
        AtomData::Unknown { data, .. } => UnknownValue::Binary(data.len()),
        _ => return None,
    })
}

/// A total row's key maps to the total, but in ID3 and MP4 it names the frame or atom that also
/// holds the number. These rows edit through the generic tag instead, which keeps the number.
fn total_row(tag_type: lofty::tag::TagType, key: &str) -> Option<ItemKey> {
    mapped_key(tag_type, key)
        .filter(|item| matches!(item, ItemKey::TrackTotal | ItemKey::DiscTotal))
}

fn apply_unknown_mp4(tag: &mut Ilst, key: &str, value: &Option<String>) {
    if total_row(lofty::tag::TagType::Mp4Ilst, key).is_some() {
        return;
    }

    let ident = ilst_ident(tag, key);
    tag.retain(|atom| !ilst_addresses(atom.ident(), key));
    if let Some(v) = value
        && mapped_key(lofty::tag::TagType::Mp4Ilst, key).is_none()
    {
        tag.insert(Atom::new(ident, AtomData::UTF8(v.clone())));
    }
}

fn apply_unknown_mpeg(tag: &mut Id3v2Tag, key: &str, value: &Option<String>) {
    if total_row(lofty::tag::TagType::Id3v2, key).is_some() {
        return;
    }

    tag.retain(|frame| mpeg_unknown_key(frame) != key);
    if let Some(v) = value
        && mapped_key(lofty::tag::TagType::Id3v2, key).is_none()
    {
        drop(tag.insert_user_text(key.to_string(), v.clone()));
    }
}

fn apply_unknown_generic(generic: &mut Tag, tag_type: lofty::tag::TagType, changes: &[Change]) {
    for change in changes {
        let Field::Unknown(key) = &change.field else {
            continue;
        };

        // Every other cleared row went with its frame or atom in apply_unknown_mpeg or _mp4.
        if let (Some(total), None) = (total_row(tag_type, key), &change.value) {
            generic.remove_key(total);
            continue;
        }

        let Some(v) = &change.value else { continue };
        if let Some(item_key) = mapped_key(tag_type, key) {
            generic.insert_text(item_key, v.clone());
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

fn set_front_picture(generic: &mut Tag, data: Vec<u8>, mime: &str) {
    let ix = generic
        .pictures()
        .iter()
        .position(|p| p.pic_type() == PictureType::CoverFront)
        .unwrap_or(0);
    let pic_type = generic
        .pictures()
        .get(ix)
        .map_or(PictureType::CoverFront, Picture::pic_type);
    let picture = Picture::unchecked(data)
        .pic_type(pic_type)
        .mime_type(MimeType::from_str(mime))
        .build();
    if generic.pictures().is_empty() {
        generic.push_picture(picture);
    } else {
        generic.set_picture(ix, picture);
    }
}

fn apply_pictures(generic: &mut Tag, pictures: &[PicChange]) {
    for change in pictures {
        for &pic_type in change.kind.owned_types() {
            generic.remove_picture_type(pic_type);
        }
        if let Some((data, mime)) = &change.data {
            let picture = Picture::unchecked(data.clone())
                .pic_type(change.kind.primary_type())
                .mime_type(MimeType::from_str(mime))
                .build();
            generic.push_picture(picture);
        }
    }
}

fn apply_raw_vorbis(tag: &mut VorbisComments, changes: &[Change]) {
    for change in changes {
        match &change.field {
            Field::Unknown(key)
                if total_row(lofty::tag::TagType::VorbisComments, key).is_some() =>
            {
                apply_vorbis_total(tag, key, change.value.as_deref());
            }

            Field::Custom(key) | Field::Unknown(key) => {
                // Not tag.remove: it swaps the matches to the front and reorders every other comment.
                let items: Vec<(String, String)> = tag
                    .take_items()
                    .filter(|(k, _)| !k.eq_ignore_ascii_case(key))
                    .collect();
                for (k, v) in items {
                    tag.push(k, v);
                }
                if let Some(v) = &change.value {
                    tag.push(key.clone(), v.clone());
                }
            }
            _ => {}
        }
    }
}

/// Edits the total where the file keeps it, under the key it used: a TOTALDISCS stays TOTALDISCS
/// and a joined `3/12` stays joined.
fn apply_vorbis_total(tag: &mut VorbisComments, key: &str, value: Option<&str>) {
    let total = total_row(lofty::tag::TagType::VorbisComments, key);
    let number = match total {
        Some(ItemKey::DiscTotal) => "DISCNUMBER",
        _ => "TRACKNUMBER",
    };
    let is_total = |k: &str| ItemKey::from_key(lofty::tag::TagType::VorbisComments, k) == total;

    // Every total comment takes the value in its own key and place, so equal totals read as one.
    let mut items: Vec<(String, String)> = tag.take_items().collect();
    let mut found = items.iter().any(|(k, _)| is_total(k));
    match value {
        Some(new) => items
            .iter_mut()
            .filter(|(k, _)| is_total(k))
            .for_each(|(_, v)| *v = new.to_string()),
        None => items.retain(|(k, _)| !is_total(k)),
    }

    let joined = items
        .iter_mut()
        .find(|(k, v)| k.eq_ignore_ascii_case(number) && v.contains('/'));
    if let Some((_, v)) = joined {
        let n = v.split_once('/').map_or("", |(n, _)| n).to_string();
        *v = match value {
            Some(new) => format!("{n}/{new}"),
            None => n,
        };
        found = true;
    }

    if !found && let Some(new) = value {
        items.push((key.to_string(), new.to_string()));
    }

    for (k, v) in items {
        tag.push(k, v);
    }
}

fn apply_pictures_ogg(store: &mut impl OggPictureStorage, pictures: &[PicChange]) {
    for change in pictures {
        for &pic_type in change.kind.owned_types() {
            store.remove_picture_type(pic_type);
        }
        if let Some((data, mime)) = &change.data {
            let picture = Picture::unchecked(data.clone())
                .pic_type(change.kind.primary_type())
                .mime_type(MimeType::from_str(mime))
                .build();

            let info = PictureInformation::from_picture(&picture).unwrap_or_default();
            let _ = store.insert_picture(picture, Some(info));
        }
    }
}

/// The comments a commit may rewrite; every other comment must come out byte for byte.
struct Touched {
    keys: Vec<String>,
    items: Vec<ItemKey>,
    rating: bool,
}

impl Touched {
    fn new(changes: &[Change]) -> Self {
        let mut touched = Touched {
            keys: Vec::new(),
            items: Vec::new(),
            rating: false,
        };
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
        self.keys.iter().any(|k| ilst_addresses(ident, k))
            || ItemKey::from_key(lofty::tag::TagType::Mp4Ilst, &full)
                .is_some_and(|item| self.items.contains(&item))
    }
}

fn is_picture_key(key: &[u8]) -> bool {
    key.eq_ignore_ascii_case(b"METADATA_BLOCK_PICTURE") || key.eq_ignore_ascii_case(b"COVERART")
}

/// Refuses, before anything is copied, every shape lofty would rewrite lossily.
fn opus_stream(path: &Path) -> Result<ogg::Stream, WriteError> {
    let stream = ogg::Stream::read(path)?;
    let refuse = |refusal: Refusal, what: &str| {
        Err(WriteError::refused(
            refusal,
            format!(
                "writing tags into an Opus file with {what} is not supported: {}",
                path.display()
            ),
        ))
    };

    if let Some(problem) = stream.problem() {
        return refuse(Refusal::OpusStream, problem);
    }
    let Some(comments) = ogg::comments(&stream.tags) else {
        return refuse(Refusal::OpusHeader, "a malformed comment header");
    };
    if std::str::from_utf8(comments.vendor).is_err() {
        return refuse(Refusal::OpusHeader, "a vendor string that isn't UTF-8");
    }
    // RFC 7845 keeps trailing data whose first bit is set, and lofty drops it.
    if comments.trailing.first().is_some_and(|b| b & 1 == 1) {
        return refuse(Refusal::OpusHeader, "binary data after the comments");
    }

    let mut covers = 0;
    for item in &comments.items {
        let Some((key, value)) = ogg::split_comment(item) else {
            return refuse(Refusal::OpusComment, "a comment that has no key");
        };
        if key.is_empty() || !key.iter().all(|b| (0x20..=0x7d).contains(b)) {
            return refuse(
                Refusal::OpusComment,
                "a comment key outside the Vorbis character set",
            );
        }
        if value.is_empty() {
            return refuse(Refusal::OpusComment, "an empty comment");
        }
        if std::str::from_utf8(value).is_err() {
            return refuse(Refusal::OpusComment, "a comment that isn't UTF-8");
        }
        covers += usize::from(is_picture_key(key));
    }
    if parse_opus(path)?.vorbis_comments().pictures().len() != covers {
        return refuse(Refusal::OpusCover, "a cover that can't be decoded");
    }
    Ok(stream)
}

fn verify_opus(before: &ogg::Stream, tmp: &Path, changes: &[Change]) -> Result<(), String> {
    let after = ogg::Stream::read(tmp)?;
    if let Some(problem) = after.problem() {
        return Err(format!("verify: the rewritten stream has {problem}"));
    }
    before.same_audio(&after)?;
    verify_comments(&before.tags, &after.tags, changes)
}

/// `before` and `after` are comment packets in the `OpusTags` shape.
fn verify_comments(before: &[u8], after: &[u8], changes: &[Change]) -> Result<(), String> {
    let (Some(old), Some(new)) = (ogg::comments(before), ogg::comments(after)) else {
        return Err("verify: the rewritten comment header doesn't parse".into());
    };
    if old.vendor != new.vendor {
        return Err("verify: the vendor string changed across the write".into());
    }

    // Pictures are left to verify_pictures: lofty re-encodes every one.
    let touched = Touched::new(changes);
    let kept = |items: &[&[u8]]| -> Vec<Vec<u8>> {
        items
            .iter()
            .filter(|item| {
                let key = ogg::split_comment(item).map_or(&item[..], |(key, _)| key);
                // lofty never writes a comment with an empty value.
                let empty = ogg::split_comment(item).is_some_and(|(_, value)| value.is_empty());
                !empty
                    && !is_picture_key(key)
                    && !std::str::from_utf8(key).is_ok_and(|k| touched.owns(k))
            })
            .map(|item| item.to_vec())
            .collect()
    };
    let (old_kept, new_kept) = (kept(&old.items), kept(&new.items));
    if old_kept != new_kept {
        let at = old_kept
            .iter()
            .zip(&new_kept)
            .take_while(|(a, b)| a == b)
            .count();
        let item = old_kept
            .get(at)
            .or(new_kept.get(at))
            .cloned()
            .unwrap_or_default();
        let key = ogg::split_comment(&item).map_or(&item[..], |(key, _)| key);
        return Err(format!(
            "verify: a comment the commit didn't touch changed across the write: {}",
            String::from_utf8_lossy(key)
        ));
    }
    Ok(())
}

fn verify_fields(tmp: &Path, kind: FileType, changes: &[Change]) -> Result<(), String> {
    let custom_keys = changes.iter().filter_map(|c| match &c.field {
        Field::Custom(key) => Some(key.clone()),
        _ => None,
    });
    let (generic, customs): (Tag, Vec<(String, Option<String>)>) = match kind {
        FileType::Mpeg => {
            let tag = parse_mpeg(tmp)?.id3v2().cloned().unwrap_or_default();
            let customs = custom_keys
                .map(|key| {
                    let value = tag.get_user_text(&key).map(str::to_string);
                    (key, value)
                })
                .collect();
            (tag.split_tag().1, customs)
        }
        FileType::Flac | FileType::Opus => {
            let tag = vorbis_comments(tmp, kind)?;
            let customs = custom_keys
                .map(|key| {
                    let value = tag.get(&key).map(str::to_string);
                    (key, value)
                })
                .collect();
            (tag.split_tag().1, customs)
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
            (split_ilst(tag).1, customs)
        }
        _ => unreachable!("file_type only passes writable formats"),
    };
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
        let read_back = match &change.field {
            Field::Custom(key) => customs
                .iter()
                .find(|(k, _)| k == key)
                .and_then(|(_, v)| v.clone()),
            Field::Unknown(key) => unknowns
                .iter()
                .find(|(k, _)| k == key)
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

/// The track and disc numbers and totals as the file stores their text, so `03` and `3` differ.
fn numbers(path: &Path) -> Result<Vec<(ItemKey, Option<String>)>, String> {
    let kind = file_type(path)?;
    let pairs: [(Option<String>, Option<String>); 2] = match kind {
        FileType::Mpeg => {
            let tag = parse_mpeg(path)?.id3v2().cloned().unwrap_or_default();
            ["TRCK", "TPOS"].map(|id| {
                tag.get_text(&FrameId::Valid(Cow::Borrowed(id)))
                    .map_or((None, None), split_pair)
            })
        }

        FileType::Flac | FileType::Opus => {
            let tag = vorbis_raw(path, kind)?;
            [
                ("TRACKNUMBER", ItemKey::TrackTotal),
                ("DISCNUMBER", ItemKey::DiscTotal),
            ]
            .map(|(number, total)| {
                let (n, joined) = tag.get(number).map_or((None, None), split_pair);

                // A total comment stands in when the number carries none of its own.
                let comment = tag
                    .items()
                    .find(|(k, _)| total_row(lofty::tag::TagType::VorbisComments, k) == Some(total))
                    .map(|(_, v)| v.to_string());
                (n, joined.or(comment))
            })
        }

        FileType::Mp4 => {
            let generic = split_ilst(parse_mp4(path)?.ilst().cloned().unwrap_or_default()).1;
            let text = |key| generic.get_string(key).map(str::to_string);
            [
                (text(ItemKey::TrackNumber), text(ItemKey::TrackTotal)),
                (text(ItemKey::DiscNumber), text(ItemKey::DiscTotal)),
            ]
        }

        _ => unreachable!("file_type only passes writable formats"),
    };

    let [(track, tracks), (disc, discs)] = pairs;
    Ok(vec![
        (ItemKey::TrackNumber, track),
        (ItemKey::TrackTotal, tracks),
        (ItemKey::DiscNumber, disc),
        (ItemKey::DiscTotal, discs),
    ])
}

/// A number or total the commit didn't set must read back as the same text. A total row shares
/// its frame or atom with the number, so this is what catches an edit that drops one or
/// rewrites the other's digits.
fn verify_numbers(
    before: &[(ItemKey, Option<String>)],
    tmp: &Path,
    changes: &[Change],
) -> Result<(), String> {
    let kind = file_type(tmp)?;
    let tag_type = match kind {
        FileType::Mpeg => lofty::tag::TagType::Id3v2,
        FileType::Mp4 => lofty::tag::TagType::Mp4Ilst,
        _ => lofty::tag::TagType::VorbisComments,
    };

    // Clearing a number takes the total in the same frame or atom with it.
    let set = |key: &ItemKey| {
        changes.iter().any(|c| match (&c.field, key) {
            (Field::TrackNo, ItemKey::TrackNumber) | (Field::DiscNo, ItemKey::DiscNumber) => true,
            (Field::TrackNo, ItemKey::TrackTotal) | (Field::DiscNo, ItemKey::DiscTotal) => {
                c.value.is_none()
            }
            (Field::Unknown(row), total) => total_row(tag_type, row).as_ref() == Some(total),
            _ => false,
        })
    };

    let after = numbers(tmp)?;
    for ((key, old), (_, new)) in before.iter().zip(&after) {
        if old != new && !set(key) {
            return Err(format!(
                "verify: {key:?} changed across the write: {old:?} to {new:?}"
            ));
        }
    }

    Ok(())
}

fn number_form(value: &str) -> String {
    value
        .parse::<u32>()
        .map_or_else(|_| value.to_string(), |n| n.to_string())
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

fn expected_pictures(
    path: &Path,
    kind: FileType,
    rescue: Option<&(Vec<u8>, String)>,
    pictures: &[PicChange],
) -> Result<Vec<Vec<u8>>, String> {
    let mut items: Vec<(PictureType, Vec<u8>)> = embedded_pictures(path, kind)?
        .into_iter()
        .map(|(pic_type, data, _)| (pic_type, data))
        .collect();
    if let Some((data, _)) = rescue {
        let ix = items
            .iter()
            .position(|(t, _)| *t == PictureType::CoverFront)
            .unwrap_or(0);
        match items.get_mut(ix) {
            Some(slot) => slot.1 = data.clone(),
            None => items.push((PictureType::CoverFront, data.clone())),
        }
    }
    for change in pictures {
        if kind == FileType::Mp4 {
            match &change.data {
                Some((data, _)) if !items.is_empty() => items[0].1 = data.clone(),
                Some((data, _)) => items.push((PictureType::Other, data.clone())),
                None if !items.is_empty() => drop(items.remove(0)),
                None => {}
            }
            continue;
        }

        for &pic_type in change.kind.owned_types() {
            items.retain(|(t, _)| *t != pic_type);
        }
        if let Some((data, _)) = &change.data {
            items.push((change.kind.primary_type(), data.clone()));
        }
    }
    Ok(items.into_iter().map(|(_, data)| data).collect())
}

fn verify_pictures(tmp: &Path, kind: FileType, expected: &[Vec<u8>]) -> Result<(), String> {
    let mut got: Vec<Vec<u8>> = embedded_pictures(tmp, kind)?
        .into_iter()
        .map(|(_, data, _)| data)
        .collect();
    let mut want = expected.to_vec();
    got.sort();
    want.sort();
    if got != want {
        return Err(format!(
            "pictures changed across the write: {} in, {} out",
            want.len(),
            got.len()
        ));
    }
    Ok(())
}

fn file_type(path: &Path) -> Result<FileType, WriteError> {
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
    match kind {
        FileType::Mpeg | FileType::Flac | FileType::Opus => Ok(kind),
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

/// lofty re-detects the format mid-save and gives up after 1024 junk bytes, breaking every write.
fn fold_tag_gap(file: &mut fs::File) -> Result<(), String> {
    let Some(gap) = crate::tag_source::tag_gap(file).map_err(|e| format!("gap scan: {e}"))? else {
        return Ok(());
    };
    if gap.junk == 0 || !gap.sync {
        return Ok(());
    }
    let grown = u64::from(gap.size) + gap.junk;
    if grown >= 1 << 28 {
        return Ok(());
    }
    file.seek(SeekFrom::Start(6))
        .and_then(|_| file.write_all(&art::synchsafe_encode(grown as u32)))
        .map_err(|e| format!("fold junk: {e}"))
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

fn parse_opus(path: &Path) -> Result<OpusFile, String> {
    parse_opus_with(path, parse_opts())
}

fn parse_opus_with(path: &Path, opts: ParseOptions) -> Result<OpusFile, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    OpusFile::read_from(&mut file, opts).map_err(|e| format!("parse: {e}"))
}

/// The comments as stored: lofty's reader otherwise splits `3/12` and drops number padding.
fn vorbis_raw(path: &Path, kind: FileType) -> Result<VorbisComments, String> {
    let opts = parse_opts().implicit_conversions(false);
    Ok(match kind {
        FileType::Opus => parse_opus_with(path, opts)?.vorbis_comments().clone(),
        _ => {
            let mut source = crate::tag_source::open(path).map_err(|e| format!("open: {e}"))?;
            FlacFile::read_from(&mut source, opts)
                .map_err(|e| format!("parse: {e}"))?
                .vorbis_comments()
                .cloned()
                .unwrap_or_default()
        }
    })
}

fn vorbis_comments(path: &Path, kind: FileType) -> Result<VorbisComments, String> {
    Ok(match kind {
        FileType::Opus => parse_opus(path)?.vorbis_comments().clone(),
        _ => parse_flac(path)?
            .vorbis_comments()
            .cloned()
            .unwrap_or_default(),
    })
}

pub const CLONE_SUFFIX: &str = ".rox-write";

pub fn is_clone_path(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(CLONE_SUFFIX))
}

pub(crate) fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(CLONE_SUFFIX);
    path.with_file_name(name)
}

fn audio_span(path: &Path, kind: FileType) -> Result<Vec<(u64, u64)>, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    let len = file.metadata().map_err(|e| format!("stat: {e}"))?.len();
    match kind {
        FileType::Mpeg => {
            let mut start = 0u64;
            let mut header = [0u8; 10];
            if file.read_exact(&mut header).is_ok() && &header[..3] == b"ID3" {
                let size = art::synchsafe(&header[6..10]).ok_or("malformed ID3v2 size")? as u64;
                let footer = if header[5] & 0x10 != 0 { 10 } else { 0 };
                start = 10 + size + footer;
            }

            file.seek(SeekFrom::Start(start.min(len)))
                .map_err(|e| format!("seek: {e}"))?;
            let (junk, sync) =
                crate::tag_source::scan_to_sync(&mut file, crate::tag_source::GAP_SCAN_CAP)
                    .map_err(|e| format!("read: {e}"))?;
            if sync {
                start += junk;
            }
            let mut end = len;
            if end >= start + 128 {
                let mut magic = [0u8; 3];
                file.seek(SeekFrom::Start(end - 128))
                    .and_then(|_| file.read_exact(&mut magic))
                    .map_err(|e| format!("read: {e}"))?;
                if &magic == b"TAG" {
                    end -= 128;
                }
            }
            if end >= start + 32 {
                let mut footer = [0u8; 32];
                file.seek(SeekFrom::Start(end - 32))
                    .and_then(|_| file.read_exact(&mut footer))
                    .map_err(|e| format!("read: {e}"))?;
                if &footer[..8] == b"APETAGEX" {
                    let size = u32::from_le_bytes(footer[12..16].try_into().unwrap()) as u64;
                    let flags = u32::from_le_bytes(footer[20..24].try_into().unwrap());
                    let header = if flags & (1 << 31) != 0 { 32 } else { 0 };
                    end = end.saturating_sub(size + header);
                }
            }
            Ok(vec![(start.min(len), end.max(start.min(len)))])
        }
        FileType::Flac => {
            let start = leading_id3_len(&mut file)?;
            let mut magic = [0u8; 4];
            file.seek(SeekFrom::Start(start))
                .and_then(|_| file.read_exact(&mut magic))
                .map_err(|e| format!("read: {e}"))?;
            if &magic != b"fLaC" {
                return Err("not a flac stream".into());
            }
            let mut pos = start + 4;
            loop {
                let mut block = [0u8; 4];
                file.seek(SeekFrom::Start(pos))
                    .and_then(|_| file.read_exact(&mut block))
                    .map_err(|e| format!("read: {e}"))?;
                let size = u32::from_be_bytes([0, block[1], block[2], block[3]]) as u64;
                pos += 4 + size;
                if block[0] & 0x80 != 0 {
                    break;
                }
            }
            Ok(vec![(pos.min(len), len)])
        }
        FileType::Mp4 => {
            let spans = crate::mp4::stream_spans(path)
                .ok_or_else(|| format!("no mp4 audio to hash: {}", path.display()))?;
            Ok(spans
                .into_iter()
                .map(|span| (span.start.min(len), span.end.min(len)))
                .collect())
        }
        _ => unreachable!("file_type only passes writable formats"),
    }
}

/// How many bytes an ID3v2 tag at the start of the file takes, footer included, or 0.
fn leading_id3_len(file: &mut fs::File) -> Result<u64, String> {
    let mut header = [0u8; 10];
    file.seek(SeekFrom::Start(0))
        .map_err(|e| format!("seek: {e}"))?;
    if file.read_exact(&mut header).is_err() || &header[..3] != b"ID3" {
        return Ok(0);
    }

    let size = art::synchsafe(&header[6..10]).ok_or("malformed ID3v2 size")? as u64;
    let footer = if header[5] & 0x10 != 0 { 10 } else { 0 };
    Ok(10 + size + footer)
}

/// The ID3 tag some rippers put in front of a FLAC stream, as stored.
fn flac_id3_prefix(path: &Path) -> Result<Vec<u8>, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    let len = leading_id3_len(&mut file)?;

    let mut out = Vec::new();
    file.seek(SeekFrom::Start(0))
        .and_then(|_| file.take(len).read_to_end(&mut out))
        .map_err(|e| format!("read: {e}"))?;
    Ok(out)
}

/// The VORBIS_COMMENT block's body behind an `OpusTags` magic, so `ogg::comments` reads it too.
fn flac_comments(path: &Path) -> Result<Vec<u8>, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    let start = leading_id3_len(&mut file)?;
    file.seek(SeekFrom::Start(start))
        .map_err(|e| format!("seek: {e}"))?;

    let mut magic = [0u8; 4];
    file.read_exact(&mut magic)
        .map_err(|e| format!("read: {e}"))?;
    if &magic != b"fLaC" {
        return Err("not a flac stream".into());
    }

    loop {
        let mut header = [0u8; 4];
        file.read_exact(&mut header)
            .map_err(|e| format!("read: {e}"))?;
        let size = u32::from_be_bytes([0, header[1], header[2], header[3]]);
        if header[0] & 0x7f == 4 {
            let mut out = b"OpusTags".to_vec();
            file.take(u64::from(size))
                .read_to_end(&mut out)
                .map_err(|e| format!("read: {e}"))?;
            return Ok(out);
        }
        if header[0] & 0x80 != 0 {
            break;
        }
        file.seek(SeekFrom::Current(i64::from(size)))
            .map_err(|e| format!("seek: {e}"))?;
    }

    // No comment block reads as an empty vendor and no comments.
    Ok([&b"OpusTags"[..], &[0u8; 8]].concat())
}

/// One ID3v2 frame as stored, after any tag-wide unsynchronisation is undone.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RawFrame {
    id: [u8; 4],
    flags: [u8; 2],
    body: Vec<u8>,
}

/// The ID3v2 version and frames at the head of the file, read through `tag_source` so its repairs
/// count as the starting point. No tag reads as none.
fn id3_frames(path: &Path) -> Result<Option<(u8, Vec<RawFrame>)>, String> {
    let mut source = crate::tag_source::open(path).map_err(|e| format!("open: {e}"))?;
    let mut header = [0u8; 10];
    if source.read_exact(&mut header).is_err() || &header[..3] != b"ID3" {
        return Ok(None);
    }

    let version = header[3];
    if !matches!(version, 3 | 4) {
        return Ok(None);
    }
    let size = art::synchsafe(&header[6..10]).ok_or("malformed ID3v2 size")?;
    let mut tag = vec![0u8; size as usize];
    source
        .read_exact(&mut tag)
        .map_err(|e| format!("read: {e}"))?;
    if version == 3 && header[5] & 0x80 != 0 {
        tag = undo_unsync(&tag);
    }

    let mut pos = 0;
    if header[5] & 0x40 != 0 {
        let stated = tag.get(..4).ok_or("truncated extended header")?;
        pos = match version {
            3 => 4 + u32::from_be_bytes(stated.try_into().unwrap()) as usize,
            _ => art::synchsafe(stated).ok_or("malformed extended header")? as usize,
        };
    }

    let mut frames = Vec::new();
    while let Some(head) = tag.get(pos..pos + 10) {
        if !head[..4]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            // Padding is zeros. Anything else means the walk lost its place, and a short frame
            // list would drop every frame after this one from the rewrite.
            if tag[pos..].iter().any(|&b| b != 0) {
                return Err(
                    "the ID3v2 tag has bytes after its last frame that aren't padding".into(),
                );
            }

            break;
        }
        let stated = &head[4..8];
        let len = match version {
            4 => art::synchsafe(stated).ok_or("malformed frame size")?,
            _ => u32::from_be_bytes(stated.try_into().unwrap()),
        } as usize;
        let body = tag
            .get(pos + 10..pos + 10 + len)
            .ok_or("a frame runs past the end of the tag")?;
        frames.push(RawFrame {
            id: head[..4].try_into().unwrap(),
            flags: head[8..10].try_into().unwrap(),
            body: body.to_vec(),
        });
        pos += 10 + len;
    }
    Ok(Some((version, frames)))
}

/// v2.3 frames lofty folds into v2.4 ones on read, and what it folds them into. The rewrite as
/// v2.4 needs them converted, so they're the one exception to keeping a frame as stored.
const ID3V23_UPGRADED: [&str; 5] = ["TYER", "TDAT", "TIME", "TORY", "IPLS"];
const ID3V24_UPGRADES: [&str; 5] = ["TDRC", "TDOR", "TIPL", "TDAT", "TIME"];

/// A frame as a reader sees it: per-frame unsynchronisation and length prefix undone, and the
/// status flags in a form both versions share.
#[derive(Debug, PartialEq, Eq)]
struct PlainFrame {
    id: [u8; 4],
    status: [bool; 3],
    body: Vec<u8>,
}

impl PlainFrame {
    fn id(&self) -> &str {
        std::str::from_utf8(&self.id).unwrap_or_default()
    }

    /// The frame's `mpeg_unknown_key`, read off the stored bytes.
    fn key(&self) -> String {
        let body = &self.body;
        match &self.id {
            b"TXXX" | b"WXXX" => id3_text(
                body.first().copied().unwrap_or(0),
                &body[1.min(body.len())..],
            ),
            b"PRIV" | b"UFID" => format!("{}:{}", self.id(), id3_text(0, body)),
            _ => self.id().to_string(),
        }
    }

    fn carried(&self) -> Frame<'static> {
        let mut frame = lofty::id3::v2::BinaryFrame::new(
            lofty::id3::v2::FrameId::Valid(Cow::Owned(self.id().to_string())),
            self.body.clone(),
        );
        frame.set_flags(lofty::id3::v2::FrameFlags {
            tag_alter_preservation: self.status[0],
            file_alter_preservation: self.status[1],
            read_only: self.status[2],
            ..Default::default()
        });
        Frame::Binary(frame)
    }
}

/// None for a frame lofty can't write back unchanged: compressed, encrypted, grouped, or with a
/// flag it doesn't know.
fn plain_frame(version: u8, frame: &RawFrame) -> Option<PlainFrame> {
    let [a, b] = frame.flags;
    let (status, unsync, length) = match version {
        4 => {
            if a & 0x8F != 0 || b & !0x03 != 0 {
                return None;
            }
            (
                [a & 0x40 != 0, a & 0x20 != 0, a & 0x10 != 0],
                b & 0x02 != 0,
                b & 0x01 != 0,
            )
        }
        _ => {
            if a & 0x1F != 0 || b != 0 {
                return None;
            }
            ([a & 0x80 != 0, a & 0x40 != 0, a & 0x20 != 0], false, false)
        }
    };

    let body = if length {
        frame.body.get(4..)?
    } else {
        &frame.body[..]
    };
    let body = if unsync {
        undo_unsync(body)
    } else {
        body.to_vec()
    };
    Some(PlainFrame {
        id: frame.id,
        status,
        body,
    })
}

/// The first string in an ID3v2 text field, up to its terminator.
fn id3_text(encoding: u8, bytes: &[u8]) -> String {
    match encoding {
        1 | 2 => {
            let mut units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| match encoding {
                    2 => u16::from_be_bytes(pair),
                    _ => u16::from_le_bytes(pair),
                })
                .take_while(|&unit| unit != 0)
                .collect();
            match units.first() {
                Some(0xFFFE) => {
                    units.remove(0);
                    units.iter_mut().for_each(|unit| *unit = unit.swap_bytes());
                }
                Some(0xFEFF) => drop(units.remove(0)),
                _ => {}
            }
            String::from_utf16_lossy(&units)
        }

        3 => String::from_utf8_lossy(bytes.split(|&b| b == 0).next().unwrap_or_default())
            .into_owned(),

        _ => bytes
            .iter()
            .take_while(|&&b| b != 0)
            .map(|&b| char::from(b))
            .collect(),
    }
}

/// `merged` is the tag the edit produced through lofty's generic tag. Every frame the edit
/// doesn't own goes back as the file stored it instead.
fn keep_unowned_frames(
    merged: Id3v2Tag,
    before: &(u8, Vec<RawFrame>),
    touched: &Touched,
    pictures: bool,
) -> Result<Id3v2Tag, WriteError> {
    let (version, frames) = before;
    let mut out = Id3v2Tag::default();
    out.set_flags(*merged.flags());

    for frame in frames {
        let id = String::from_utf8_lossy(&frame.id).into_owned();
        if *version == 3 && ID3V23_UPGRADED.contains(&id.as_str()) {
            continue;
        }
        let plain = plain_frame(*version, frame);
        let key = plain.as_ref().map_or_else(|| id.clone(), PlainFrame::key);
        if touched.owns_frame(&id, &key, pictures) {
            continue;
        }
        let Some(plain) = plain else {
            let detail = format!(
                "writing tags into an MP3 file with a compressed, encrypted or grouped {id} frame \
                 is not supported"
            );
            return Err(WriteError::refused(Refusal::Mp3Frame(id), detail));
        };
        let _ = out.insert(plain.carried());
    }

    for frame in merged {
        let id = frame.id_str().to_string();
        let upgrade = *version == 3 && ID3V24_UPGRADES.contains(&id.as_str());
        if upgrade || touched.owns_frame(&id, &mpeg_unknown_key(&frame), pictures) {
            let _ = out.insert(frame);
        }
    }
    Ok(out)
}

fn verify_id3(
    before: &(u8, Vec<RawFrame>),
    tmp: &Path,
    touched: &Touched,
    pictures: bool,
) -> Result<(), String> {
    // lofty strips a tag left with no frames.
    let (version, after) = id3_frames(tmp)?.unwrap_or((4, Vec::new()));
    let kept = |version: u8, frames: &[RawFrame], skip: &[&str]| -> Vec<PlainFrame> {
        frames
            .iter()
            .filter_map(|frame| plain_frame(version, frame))
            .filter(|frame| {
                !(before.0 == 3 && skip.contains(&frame.id()))
                    && !touched.owns_frame(frame.id(), &frame.key(), pictures)
            })
            .collect()
    };

    let old = kept(before.0, &before.1, &ID3V23_UPGRADED);
    let new = kept(version, &after, &ID3V24_UPGRADES);
    if old != new {
        let at = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let id = old.get(at).or(new.get(at)).map_or("", PlainFrame::id);
        return Err(format!(
            "verify: a frame the commit didn't touch changed across the write: {id}"
        ));
    }
    Ok(())
}

/// What follows the audio of an MP3: an ID3v1 or APE tag, which a commit never rewrites.
fn mpeg_tail(path: &Path) -> Result<Vec<u8>, String> {
    let end = audio_span(path, FileType::Mpeg)?
        .last()
        .map_or(0, |&(_, end)| end);
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    file.seek(SeekFrom::Start(end))
        .map_err(|e| format!("seek: {e}"))?;

    let mut tail = Vec::new();
    file.read_to_end(&mut tail)
        .map_err(|e| format!("read: {e}"))?;
    Ok(tail)
}

/// The ident an ilst child is filed under, read off its stored bytes.
fn atom_ident(raw: &[u8]) -> Option<AtomIdent<'static>> {
    let fourcc: [u8; 4] = raw.get(4..8)?.try_into().ok()?;
    if &fourcc != b"----" {
        return Some(AtomIdent::Fourcc(fourcc));
    }

    let children = atom_children(raw.get(8..)?)?;
    let text = |kind: &[u8; 4], child: Option<&(&[u8; 4], &[u8])>| -> Option<String> {
        let (found, body) = child?;
        (*found == kind)
            .then(|| String::from_utf8(body.get(4..)?.to_vec()).ok())
            .flatten()
    };
    Some(AtomIdent::Freeform {
        mean: Cow::Owned(text(b"mean", children.first())?),
        name: Cow::Owned(text(b"name", children.get(1))?),
    })
}

fn atom_children(mut bytes: &[u8]) -> Option<Vec<(&[u8; 4], &[u8])>> {
    let mut out = Vec::new();
    while !bytes.is_empty() {
        let size = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
        if size < 8 || size > bytes.len() {
            return None;
        }
        out.push((bytes[4..8].try_into().ok()?, &bytes[8..size]));
        bytes = &bytes[size..];
    }
    Some(out)
}

/// The child as lofty will write it back, or None when that wouldn't reproduce its bytes: lofty
/// zeroes the locale and version fields and drops any child that isn't `data`.
fn carried_atom(raw: &[u8]) -> Option<Atom<'static>> {
    if u32::from_be_bytes(raw.get(..4)?.try_into().ok()?) as usize != raw.len() {
        return None;
    }
    let ident = atom_ident(raw)?;
    let mut children = atom_children(&raw[8..])?;
    if matches!(ident, AtomIdent::Freeform { .. }) {
        let header = children
            .drain(..2)
            .all(|(_, body)| body.get(..4) == Some(&[0; 4]));
        if !header {
            return None;
        }
    }

    let mut data = Vec::with_capacity(children.len());
    for (kind, body) in children {
        if kind != b"data" || body.len() < 8 || body[0] != 0 || body[4..8] != [0; 4] {
            return None;
        }
        let code = u32::from_be_bytes([0, body[1], body[2], body[3]]);
        data.push(AtomData::Unknown {
            code: lofty::mp4::DataType::from(code),
            data: body[8..].to_vec(),
        });
    }
    Atom::from_collection(ident, data)
}

fn is_ilst_padding(raw: &[u8]) -> bool {
    matches!(raw.get(4..8), Some(b"free" | b"skip"))
}

/// The MP4 counterpart of `keep_unowned_frames`.
fn keep_unowned_atoms(
    merged: Ilst,
    before: &[Vec<u8>],
    tmp: &Path,
    touched: &Touched,
    pictures: bool,
) -> Result<Ilst, WriteError> {
    let mut kept = Vec::new();

    for raw in before.iter().filter(|raw| !is_ilst_padding(raw)) {
        let Some(ident) = atom_ident(raw) else {
            return Err(WriteError::refused(
                Refusal::Mp4Entry,
                "writing tags into an MP4 file with an ilst entry that doesn't parse is not \
                 supported"
                    .into(),
            ));
        };
        if touched.owns_atom(&ident, pictures) {
            continue;
        }
        let Some(atom) = carried_atom(raw) else {
            let key = ilst_key(&ident);
            let detail = format!(
                "writing tags into an MP4 file with a {key} atom that can't be written back \
                 unchanged is not supported"
            );
            return Err(WriteError::refused(Refusal::Mp4Atom(key), detail));
        };
        kept.push((raw.as_slice(), atom));
    }

    // lofty's insert folds a second atom of one ident into the first, but the tag lofty parsed
    // keeps them apart. The repeats come from there when lofty writes them back byte for byte:
    // in place if everything up to the last repeat survives that, or else ahead of the rest.
    // Failing both they fold. verify_mp4 accepts exactly these three shapes.
    let idents: Vec<&AtomIdent<'_>> = kept.iter().map(|(_, atom)| atom.ident()).collect();
    let repeated = repeated_idents(&idents);

    let mut held = vec![false; kept.len()];
    let mut out = Ilst::default();
    if let Some(last) = repeated.iter().rposition(|r| *r) {
        let in_place: Vec<bool> = (0..kept.len()).map(|ix| ix <= last).collect();
        for candidate in [in_place, repeated] {
            if let Some(ilst) = parsed_atoms(tmp, &kept, &candidate) {
                (out, held) = (ilst, candidate);
                break;
            }
        }
    }

    for ((_, atom), held) in kept.into_iter().zip(held) {
        if !held {
            out.insert(atom);
        }
    }

    for atom in merged {
        if touched.owns_atom(atom.ident(), pictures) {
            out.insert(atom);
        }
    }
    Ok(out)
}

fn repeated_idents(idents: &[&AtomIdent<'_>]) -> Vec<bool> {
    idents
        .iter()
        .map(|ident| idents.iter().filter(|other| other == &ident).count() > 1)
        .collect()
}

/// The kept atoms marked in `take`, as lofty parsed them, or None when lofty wouldn't write them
/// back as they're stored.
fn parsed_atoms(tmp: &Path, kept: &[(&[u8], Atom<'static>)], take: &[bool]) -> Option<Ilst> {
    let wanted: Vec<&(&[u8], Atom<'static>)> = kept
        .iter()
        .zip(take)
        .filter_map(|(atom, take)| take.then_some(atom))
        .collect();

    let mut file = fs::File::open(tmp).ok()?;
    let mp4 = Mp4File::read_from(&mut file, parse_opts().implicit_conversions(false)).ok()?;
    let mut ilst = mp4.ilst()?.clone();

    // Both lists are in file order, so one pass pairs them. An atom lofty skipped leaves the
    // pass short, and the byte comparison below then fails.
    let mut next = 0;
    ilst.retain(|atom| {
        let matched = wanted
            .get(next)
            .is_some_and(|(_, kept)| kept.ident() == atom.ident());
        next += usize::from(matched);
        matched
    });

    let mut dumped = Vec::new();
    ilst.dump_to(&mut dumped, WriteOptions::default()).ok()?;
    let stored: Vec<u8> = wanted
        .iter()
        .flat_map(|(raw, _)| raw.iter().copied())
        .collect();
    (dumped.get(8..) == Some(stored.as_slice())).then_some(ilst)
}

/// The atoms with every repeated ident moved ahead of the rest, each group keeping its order.
fn repeats_first(atoms: &[Vec<u8>]) -> Option<Vec<Vec<u8>>> {
    let idents = atoms
        .iter()
        .map(|raw| atom_ident(raw))
        .collect::<Option<Vec<_>>>()?;
    let repeated = repeated_idents(&idents.iter().collect::<Vec<_>>());

    let (mut first, mut rest) = (Vec::new(), Vec::new());
    for (raw, repeated) in atoms.iter().zip(repeated) {
        if repeated {
            first.push(raw.clone());
        } else {
            rest.push(raw.clone());
        }
    }

    first.extend(rest);
    Some(first)
}

/// The atoms as lofty's insert leaves them: each repeat's data children appended to the first
/// atom of its ident.
fn fold_repeats(atoms: &[Vec<u8>]) -> Option<Vec<Vec<u8>>> {
    let mut out: Vec<(AtomIdent<'static>, Vec<u8>)> = Vec::new();

    for raw in atoms {
        let ident = atom_ident(raw)?;
        let Some((_, first)) = out.iter_mut().find(|(seen, _)| *seen == ident) else {
            out.push((ident, raw.clone()));
            continue;
        };

        // A freeform atom's mean and name come before its data.
        let mut start = 8;
        if matches!(ident, AtomIdent::Freeform { .. }) {
            for _ in 0..2 {
                start += u32::from_be_bytes(raw.get(start..start + 4)?.try_into().ok()?) as usize;
            }
        }
        first.extend_from_slice(raw.get(start..)?);
        let size = u32::try_from(first.len()).ok()?;
        first[..4].copy_from_slice(&size.to_be_bytes());
    }

    Some(out.into_iter().map(|(_, raw)| raw).collect())
}

fn verify_mp4(
    before: &[Vec<u8>],
    tmp: &Path,
    touched: &Touched,
    pictures: bool,
) -> Result<(), String> {
    let after = crate::mp4::ilst_children(tmp).ok_or("verify: the rewritten ilst doesn't parse")?;
    let kept = |atoms: &[Vec<u8>]| -> Vec<Vec<u8>> {
        atoms
            .iter()
            .filter(|raw| {
                !is_ilst_padding(raw)
                    && !atom_ident(raw).is_some_and(|ident| touched.owns_atom(&ident, pictures))
            })
            .cloned()
            .collect()
    };

    let (old, new) = (kept(before), kept(&after));
    let shaped = |shape: Option<Vec<Vec<u8>>>| shape.as_ref() == Some(&new);
    if old != new && !shaped(repeats_first(&old)) && !shaped(fold_repeats(&old)) {
        let at = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let key = old
            .get(at)
            .or(new.get(at))
            .and_then(|raw| atom_ident(raw))
            .map_or_else(String::new, |ident| ilst_key(&ident));
        return Err(format!(
            "verify: an atom the commit didn't touch changed across the write: {key}"
        ));
    }
    Ok(())
}

fn undo_unsync(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, &b) in bytes.iter().enumerate() {
        if b == 0 && i > 0 && bytes[i - 1] == 0xFF {
            continue;
        }
        out.push(b);
    }
    out
}

fn hash_span(path: &Path, spans: Vec<(u64, u64)>) -> Result<u64, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("open: {e}"))?;
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut buf = [0u8; 64 * 1024];
    for (start, end) in spans {
        file.seek(SeekFrom::Start(start))
            .map_err(|e| format!("seek: {e}"))?;
        let mut remaining = end.saturating_sub(start);
        while remaining > 0 {
            let want = remaining.min(buf.len() as u64) as usize;
            let got = file
                .read(&mut buf[..want])
                .map_err(|e| format!("read: {e}"))?;
            if got == 0 {
                break;
            }
            for &b in &buf[..got] {
                hash = (hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
            }
            remaining -= got as u64;
        }
    }
    Ok(hash)
}

#[cfg(test)]
pub(crate) use tests::{flac_file, m4a_file, mp3_file, opus_file, scratch};

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn scratch(tmp: &tempfile::TempDir, name: &str) -> PathBuf {
        let dir = tmp.path().join(format!("rox-writer-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn set(field: Field, value: &str) -> Change {
        Change {
            field,
            value: Some(value.to_string()),
        }
    }

    fn clear(field: Field) -> Change {
        Change { field, value: None }
    }

    fn mpeg_audio() -> Vec<u8> {
        let mut audio = Vec::new();
        for frame in 0..3u32 {
            audio.extend([0xFF, 0xFB, 0x90, 0x00]);
            audio.extend((0..413u32).map(|i| ((frame * 413 + i) * 7 % 251) as u8));
        }
        audio
    }

    pub(crate) fn mp3_file(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, mpeg_audio()).unwrap();
        path
    }

    pub(crate) fn flac_file(dir: &Path, name: &str) -> PathBuf {
        let mut bytes = b"fLaC".to_vec();
        bytes.extend([0x80, 0, 0, 34]);
        let mut info = [0u8; 34];
        info[..4].copy_from_slice(&[0x10, 0x00, 0x10, 0x00]);
        info[10..18].copy_from_slice(&[0x0A, 0xC4, 0x42, 0xF0, 0, 0, 0, 0]);
        bytes.extend(info);
        bytes.extend((0..600u32).map(|i| (i * 11 % 253) as u8));
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn opus_fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../rox-playback/tests/fixtures/tone-440.opus")
    }

    pub(crate) fn opus_file(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::copy(opus_fixture(), &path).unwrap();
        path
    }

    fn m4a_atom(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(payload);
        out
    }

    fn m4a_audio() -> Vec<u8> {
        (0..1024u32).map(|i| (i * 13 % 251) as u8).collect()
    }

    fn m4a_mvhd() -> Vec<u8> {
        let mut payload = vec![0u8; 100];
        payload[12..16].copy_from_slice(&44_100u32.to_be_bytes());
        m4a_atom(b"mvhd", &payload)
    }

    fn m4a_bytes(moov_children: &[Vec<u8>]) -> Vec<u8> {
        let mut moov = Vec::new();
        for child in moov_children {
            moov.extend_from_slice(child);
        }
        let mut out = m4a_atom(b"ftyp", b"M4A \0\0\0\0M4A mp42isom");
        out.extend(m4a_atom(b"moov", &moov));
        out.extend(m4a_atom(b"mdat", &m4a_audio()));
        out
    }

    pub(crate) fn m4a_file(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, m4a_bytes(&[m4a_mvhd()])).unwrap();
        path
    }

    fn m4a_moof(tfhd_flags: u32) -> Vec<u8> {
        let mut tfhd = tfhd_flags.to_be_bytes().to_vec();
        tfhd.extend_from_slice(&1u32.to_be_bytes());
        if tfhd_flags & 1 != 0 {
            tfhd.extend_from_slice(&[0u8; 8]);
        }
        m4a_atom(b"moof", &m4a_atom(b"traf", &m4a_atom(b"tfhd", &tfhd)))
    }

    fn m4a_fragmented_bytes(tfhd_flags: u32) -> Vec<u8> {
        let mvex = m4a_atom(b"mvex", &m4a_atom(b"mehd", &[0, 0, 0, 0, 0, 1, 0, 0]));
        let mut moov = m4a_mvhd();
        moov.extend(mvex);
        let mut out = m4a_atom(b"ftyp", b"isom\0\0\0\0iso5");
        out.extend(m4a_atom(b"moov", &moov));
        out.extend(m4a_moof(tfhd_flags));
        out.extend(m4a_atom(b"mdat", &m4a_audio()));
        out
    }

    fn atoms_under(path: &Path, key: &str) -> Vec<String> {
        parse_mp4(path)
            .unwrap()
            .ilst()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|atom| ilst_key(atom.ident()) == key)
            .flat_map(|atom| atom.into_data())
            .filter_map(|data| atom_text(&data))
            .collect()
    }

    fn value_of(fields: &[(Field, String)], field: &Field) -> Option<String> {
        fields
            .iter()
            .find(|(f, _)| f == field)
            .map(|(_, v)| v.clone())
    }

    fn unknown_of(rows: &[(String, UnknownValue)], key: &str) -> Option<UnknownValue> {
        rows.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    fn text_of(rows: &[(String, UnknownValue)], key: &str) -> Option<String> {
        match unknown_of(rows, key) {
            Some(UnknownValue::Text(text)) => Some(text),
            _ => None,
        }
    }

    #[test]
    fn mp3_unknown_tags_cover_the_three_tiers() {
        use lofty::TextEncoding;
        use lofty::id3::v2::{
            BinaryFrame, ExtendedTextFrame, FrameId, Id3v2Tag, PrivateFrame, TextInformationFrame,
        };
        use std::borrow::Cow;

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "mp3-unknown");
        let path = mp3_file(&dir, "track.mp3");
        let txxx = |description: &str, content: &str| {
            Frame::UserText(ExtendedTextFrame::new(
                TextEncoding::UTF8,
                description.to_string(),
                content.to_string(),
            ))
        };
        let mut tag = Id3v2Tag::default();
        tag.insert(Frame::Text(TextInformationFrame::new(
            FrameId::Valid(Cow::Borrowed("TIT2")),
            TextEncoding::UTF8,
            "Known",
        )));
        tag.insert(txxx("MY NOTE", "kept"));
        tag.insert(Frame::Text(TextInformationFrame::new(
            FrameId::Valid(Cow::Borrowed("TBPM")),
            TextEncoding::UTF8,
            "128",
        )));
        tag.insert(txxx("MusicBrainz Artist Id", "f4ab-1"));
        tag.insert(txxx("REPLAYGAIN_TRACK_GAIN", "-7.35 dB"));
        tag.insert(txxx(rating::FMPS_KEY, "0.8"));
        tag.insert(txxx(&embed_tag::key("test-model"), "v1;dim=2;f16;AAAA"));
        tag.insert(Frame::Private(PrivateFrame::new(
            "rox.test",
            vec![7u8; 1500],
        )));
        tag.insert(Frame::Binary(BinaryFrame::new(
            FrameId::Valid(Cow::Borrowed("GEOB")),
            vec![3u8; 2048],
        )));
        tag.save_to_path(&path, WriteOptions::default()).unwrap();

        let rows = read_unknown(&path).unwrap();
        assert_eq!(text_of(&rows, "MY NOTE").as_deref(), Some("kept"));
        assert_eq!(text_of(&rows, "TBPM").as_deref(), Some("128"));
        assert_eq!(
            text_of(&rows, "MusicBrainz Artist Id").as_deref(),
            Some("f4ab-1")
        );
        assert_eq!(
            unknown_of(&rows, "PRIV:rox.test"),
            Some(UnknownValue::Binary(1500))
        );
        assert_eq!(unknown_of(&rows, "GEOB"), Some(UnknownValue::Binary(2048)));
        assert_eq!(
            unknown_of(&rows, "PRIV:rox.test").unwrap().display(),
            "1.5 KB binary"
        );
        for key in [
            "TIT2",
            "REPLAYGAIN_TRACK_GAIN",
            rating::FMPS_KEY,
            &embed_tag::key("test-model"),
        ] {
            assert!(
                unknown_of(&rows, key).is_none(),
                "{key} must stay out of the unknown list"
            );
        }
    }

    #[test]
    fn flac_unknown_tags_cover_the_tiers_and_exclusions() {
        use lofty::ogg::VorbisComments;

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "flac-unknown");
        let path = flac_file(&dir, "track.flac");
        let mut tag = VorbisComments::default();
        tag.push("TITLE".into(), "Known".into());
        tag.push("MY NOTE".into(), "kept".into());
        tag.push("BPM".into(), "128".into());
        tag.push("MUSICBRAINZ_ARTISTID".into(), "f4ab-1".into());
        tag.push("REPLAYGAIN_TRACK_GAIN".into(), "-7.35 dB".into());
        tag.push(rating::FMPS_KEY.into(), "0.8".into());
        tag.push("RATING:rox@example.com".into(), "196".into());
        tag.push(embed_tag::key("test-model"), "v1;dim=2;f16;AAAA".into());
        tag.save_to_path(&path, WriteOptions::default()).unwrap();

        let rows = read_unknown(&path).unwrap();
        assert_eq!(text_of(&rows, "MY NOTE").as_deref(), Some("kept"));
        assert_eq!(text_of(&rows, "BPM").as_deref(), Some("128"));
        assert_eq!(
            text_of(&rows, "MUSICBRAINZ_ARTISTID").as_deref(),
            Some("f4ab-1")
        );
        for key in [
            "TITLE",
            "REPLAYGAIN_TRACK_GAIN",
            rating::FMPS_KEY,
            "RATING:rox@example.com",
            &embed_tag::key("test-model"),
            "ENCODER",
        ] {
            assert!(
                unknown_of(&rows, key).is_none(),
                "{key} must stay out of the unknown list"
            );
        }
    }

    #[test]
    fn mp3_unknown_edits_address_every_tier() {
        use lofty::TextEncoding;
        use lofty::id3::v2::{
            ExtendedTextFrame, FrameId, Id3v2Tag, PrivateFrame, TextInformationFrame,
        };
        use std::borrow::Cow;

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "mp3-unknown-edit");
        let path = mp3_file(&dir, "track.mp3");
        let mut tag = Id3v2Tag::default();
        tag.insert(Frame::UserText(ExtendedTextFrame::new(
            TextEncoding::UTF8,
            "MY NOTE".to_string(),
            "old".to_string(),
        )));
        tag.insert(Frame::Text(TextInformationFrame::new(
            FrameId::Valid(Cow::Borrowed("TBPM")),
            TextEncoding::UTF8,
            "128",
        )));
        tag.insert(Frame::Private(PrivateFrame::new("rox.test", vec![7u8; 64])));
        tag.save_to_path(&path, WriteOptions::default()).unwrap();

        commit(
            &path,
            &[
                set(Field::Unknown("MY NOTE".into()), "new"),
                set(Field::Unknown("TBPM".into()), "90"),
            ],
        )
        .unwrap();
        let rows = read_unknown(&path).unwrap();
        assert_eq!(text_of(&rows, "MY NOTE").as_deref(), Some("new"));
        assert_eq!(text_of(&rows, "TBPM").as_deref(), Some("90"));
        let tag = parse_mpeg(&path).unwrap().id3v2().cloned().unwrap();
        assert!(
            tag.get_user_text("TBPM").is_none(),
            "a mapped set must not leave a TXXX twin"
        );

        commit(
            &path,
            &[
                clear(Field::Unknown("MY NOTE".into())),
                clear(Field::Unknown("TBPM".into())),
                clear(Field::Unknown("PRIV:rox.test".into())),
            ],
        )
        .unwrap();
        let rows = read_unknown(&path).unwrap();
        for key in ["MY NOTE", "TBPM", "PRIV:rox.test"] {
            assert!(unknown_of(&rows, key).is_none(), "{key} should be gone");
        }
    }

    #[test]
    fn flac_unknown_edits_write_and_clear_by_key() {
        use lofty::ogg::VorbisComments;

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "flac-unknown-edit");
        let path = flac_file(&dir, "track.flac");
        let mut tag = VorbisComments::default();
        tag.push("MY NOTE".into(), "old".into());
        tag.push("BPM".into(), "128".into());
        tag.save_to_path(&path, WriteOptions::default()).unwrap();

        commit(
            &path,
            &[
                set(Field::Unknown("MY NOTE".into()), "new"),
                set(Field::Unknown("BPM".into()), "90"),
            ],
        )
        .unwrap();
        let rows = read_unknown(&path).unwrap();
        assert_eq!(text_of(&rows, "MY NOTE").as_deref(), Some("new"));
        assert_eq!(text_of(&rows, "BPM").as_deref(), Some("90"));

        commit(
            &path,
            &[
                clear(Field::Unknown("MY NOTE".into())),
                clear(Field::Unknown("BPM".into())),
            ],
        )
        .unwrap();
        let rows = read_unknown(&path).unwrap();
        for key in ["MY NOTE", "BPM"] {
            assert!(unknown_of(&rows, key).is_none(), "{key} should be gone");
        }
    }

    #[test]
    fn unknown_tags_refuse_an_unsupported_format() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "unknown-unsupported");
        let path = dir.join("track.wav");
        let mut bytes = b"RIFF".to_vec();
        bytes.extend(36u32.to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend([1, 0, 1, 0]);
        bytes.extend(44100u32.to_le_bytes());
        bytes.extend(88200u32.to_le_bytes());
        bytes.extend([2, 0, 16, 0]);
        bytes.extend(b"data");
        bytes.extend(0u32.to_le_bytes());
        fs::write(&path, bytes).unwrap();

        assert!(!supported(&path));
        assert!(read_unknown(&path).is_err());
    }

    #[test]
    fn mp3_fields_round_trip_over_untouched_audio() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "mp3-round-trip");
        let path = mp3_file(&dir, "track.mp3");
        commit(
            &path,
            &[
                set(Field::Title, "Ninety"),
                set(Field::Artist, "Nine"),
                set(Field::Year, "2020"),
                set(Field::Custom("ROX_TEST".into()), "kept"),
            ],
        )
        .unwrap();
        let fields = read(&path).unwrap();
        assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some("Ninety"));
        assert_eq!(value_of(&fields, &Field::Artist).as_deref(), Some("Nine"));
        assert_eq!(value_of(&fields, &Field::Year).as_deref(), Some("2020"));
        assert_eq!(
            value_of(&fields, &Field::Custom("ROX_TEST".into())).as_deref(),
            Some("kept")
        );
        let bytes = fs::read(&path).unwrap();
        assert!(bytes.ends_with(&mpeg_audio()), "audio must survive whole");
    }

    #[test]
    fn flac_fields_round_trip_over_untouched_audio() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "flac-round-trip");
        let path = flac_file(&dir, "track.flac");
        commit(
            &path,
            &[
                set(Field::Title, "Stream"),
                set(Field::AlbumArtist, "Info"),
                set(Field::Custom("ROX_TEST".into()), "kept"),
            ],
        )
        .unwrap();
        let fields = read(&path).unwrap();
        assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some("Stream"));
        assert_eq!(
            value_of(&fields, &Field::AlbumArtist).as_deref(),
            Some("Info")
        );
        assert_eq!(
            value_of(&fields, &Field::Custom("ROX_TEST".into())).as_deref(),
            Some("kept")
        );
        let audio: Vec<u8> = (0..600u32).map(|i| (i * 11 % 253) as u8).collect();
        assert!(fs::read(&path).unwrap().ends_with(&audio));
    }

    #[test]
    fn zero_padded_numbers_verify_as_their_integer() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "zero-padded");
        let files = [
            mp3_file(&dir, "track.mp3"),
            flac_file(&dir, "track.flac"),
            m4a_file(&dir, "track.m4a"),
        ];
        for path in &files {
            commit(path, &[set(Field::TrackNo, "01"), set(Field::DiscNo, "02")])
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            // ID3 keeps the text as typed. The others read the number back as an integer.
            let mpeg = path.extension().is_some_and(|e| e == "mp3");
            let (track, disc) = if mpeg { ("01", "02") } else { ("1", "2") };
            let fields = read(path).unwrap();
            assert_eq!(value_of(&fields, &Field::TrackNo).as_deref(), Some(track));
            assert_eq!(value_of(&fields, &Field::DiscNo).as_deref(), Some(disc));
        }
    }

    #[test]
    fn sort_names_round_trip_on_both_carriers() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "sort-names");
        let fields = [
            (Field::TitleSort, "Lemon"),
            (Field::ArtistSort, "Yonezu, Kenshi"),
            (Field::AlbumArtistSort, "Yonezu, Kenshi"),
            (Field::AlbumSort, "Bootleg"),
        ];
        for path in [mp3_file(&dir, "track.mp3"), flac_file(&dir, "track.flac")] {
            let changes: Vec<Change> = fields
                .iter()
                .map(|(field, value)| set(field.clone(), value))
                .collect();
            commit(&path, &changes).unwrap();
            let read_back = read(&path).unwrap();
            for (field, value) in &fields {
                assert_eq!(
                    value_of(&read_back, field).as_deref(),
                    Some(*value),
                    "{field:?} on {}",
                    path.display()
                );
            }

            let cleared: Vec<Change> = fields
                .iter()
                .map(|(field, _)| clear(field.clone()))
                .collect();
            commit(&path, &cleared).unwrap();
            let read_back = read(&path).unwrap();
            for (field, _) in &fields {
                assert_eq!(
                    value_of(&read_back, field),
                    None,
                    "{field:?} must clear on {}",
                    path.display()
                );
            }
        }
    }

    #[test]
    fn m4a_fields_round_trip_over_untouched_audio() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-round-trip");
        let path = m4a_file(&dir, "track.m4a");
        let fields = [
            (Field::Title, "Lemon"),
            (Field::Artist, "米津玄師"),
            (Field::Album, "Bootleg"),
            (Field::AlbumArtist, "米津玄師"),
            (Field::Genre, "J-Pop"),
            (Field::Year, "2018"),
            (Field::TrackNo, "3"),
            (Field::DiscNo, "1"),
            (Field::Comment, "kept"),
            (Field::Composer, "Kenshi Yonezu"),
            (Field::TitleSort, "Lemon"),
            (Field::ArtistSort, "Yonezu, Kenshi"),
            (Field::AlbumArtistSort, "Yonezu, Kenshi"),
            (Field::AlbumSort, "Bootleg"),
            (Field::Lyrics, "夢ならばどれほどよかったでしょう"),
            (Field::Custom("ROX_TEST".into()), "kept"),
        ];

        let changes: Vec<Change> = fields
            .iter()
            .map(|(field, value)| set(field.clone(), value))
            .collect();
        commit(&path, &changes).unwrap();
        let read_back = read(&path).unwrap();
        for (field, value) in &fields {
            assert_eq!(
                value_of(&read_back, field).as_deref(),
                Some(*value),
                "{field:?} must read back off the atom it was written to"
            );
        }
        assert!(
            fs::read(&path).unwrap().ends_with(&m4a_audio()),
            "the mdat moved, but its bytes are the same bytes"
        );
        assert_eq!(atoms_under(&path, "©lyr").len(), 1);

        let cleared: Vec<Change> = fields
            .iter()
            .map(|(field, _)| clear(field.clone()))
            .collect();
        commit(&path, &cleared).unwrap();
        let read_back = read(&path).unwrap();
        for (field, _) in &fields {
            assert_eq!(value_of(&read_back, field), None, "{field:?} must clear");
        }
    }

    #[test]
    fn m4a_custom_edits_change_one_atom_rather_than_growing_a_twin() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-custom");
        let path = m4a_file(&dir, "track.m4a");
        let bare = Field::Custom("ROX_TEST".into());
        let owned = Field::Custom("com.rox.test:NOTE".into());

        commit(
            &path,
            &[set(bare.clone(), "first"), set(owned.clone(), "a")],
        )
        .unwrap();
        commit(
            &path,
            &[set(bare.clone(), "second"), set(owned.clone(), "b")],
        )
        .unwrap();

        assert_eq!(atoms_under(&path, "ROX_TEST"), vec!["second".to_string()]);
        assert_eq!(
            atoms_under(&path, "com.rox.test:NOTE"),
            vec!["b".to_string()]
        );
        let fields = read(&path).unwrap();
        assert_eq!(value_of(&fields, &bare).as_deref(), Some("second"));
        assert_eq!(value_of(&fields, &owned).as_deref(), Some("b"));

        commit(&path, &[clear(bare.clone()), clear(owned.clone())]).unwrap();
        assert!(atoms_under(&path, "ROX_TEST").is_empty());
        assert!(atoms_under(&path, "com.rox.test:NOTE").is_empty());
    }

    #[test]
    fn m4a_unknown_tags_read_and_edit_under_one_key() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-unknown");
        let path = m4a_file(&dir, "track.m4a");
        let freeform = |name: &str, value: &str| {
            Atom::new(
                AtomIdent::Freeform {
                    mean: Cow::Borrowed(ITUNES_MEAN),
                    name: Cow::Owned(name.to_string()),
                },
                AtomData::UTF8(value.to_string()),
            )
        };
        let mut tag = Ilst::default();
        tag.insert(freeform("ISRC", "JPX000000001"));
        tag.insert(Atom::new(
            AtomIdent::Fourcc(*b"\xa9st3"),
            AtomData::UTF8("Sound engineer".to_string()),
        ));
        tag.insert(freeform(rating::FMPS_KEY, "0.8"));
        tag.insert(freeform("replaygain_track_gain", "-7.35 dB"));
        tag.insert(freeform(&embed_tag::key("test-model"), "v1;dim=2;f16;AAAA"));
        tag.save_to_path(&path, WriteOptions::default()).unwrap();

        let rows = read_unknown(&path).unwrap();
        assert_eq!(text_of(&rows, "ISRC").as_deref(), Some("JPX000000001"));
        assert_eq!(text_of(&rows, "©st3").as_deref(), Some("Sound engineer"));
        for key in [
            rating::FMPS_KEY,
            "replaygain_track_gain",
            &embed_tag::key("test-model"),
        ] {
            assert!(
                unknown_of(&rows, key).is_none(),
                "{key} must stay out of the unknown list"
            );
        }

        commit(
            &path,
            &[
                set(Field::Unknown("ISRC".into()), "JPX000000002"),
                set(Field::Unknown("©st3".into()), "Mastering engineer"),
            ],
        )
        .unwrap();
        let rows = read_unknown(&path).unwrap();
        assert_eq!(text_of(&rows, "ISRC").as_deref(), Some("JPX000000002"));
        assert_eq!(
            text_of(&rows, "©st3").as_deref(),
            Some("Mastering engineer")
        );
        assert_eq!(atoms_under(&path, "ISRC").len(), 1);
        assert_eq!(atoms_under(&path, "©st3").len(), 1);

        commit(&path, &[clear(Field::Unknown("©st3".into()))]).unwrap();
        assert!(atoms_under(&path, "©st3").is_empty());
    }

    #[test]
    fn m4a_rating_round_trips_through_fmps_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-rating");
        let path = m4a_file(&dir, "track.m4a");

        commit(&path, &[set(Field::Rating, "7.5")]).unwrap();
        let fields = read(&path).unwrap();
        assert_eq!(value_of(&fields, &Field::Rating).as_deref(), Some("7.5"));
        assert_eq!(rating::read_path(&path), Some(75));
        assert_eq!(
            atoms_under(&path, rating::FMPS_KEY),
            vec!["0.75".to_string()]
        );
        assert_eq!(
            value_of(&fields, &Field::Custom(rating::FMPS_KEY.into())),
            None
        );

        commit(&path, &[clear(Field::Rating)]).unwrap();
        assert_eq!(rating::read_path(&path), None);
        assert!(atoms_under(&path, rating::FMPS_KEY).is_empty());
    }

    #[test]
    fn m4a_rating_edits_a_foreign_mean_fmps_atom_in_place() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-rating-mean");
        let path = m4a_file(&dir, "track.m4a");
        let mut tag = Ilst::default();
        tag.insert(Atom::new(
            AtomIdent::Freeform {
                mean: Cow::Borrowed("org.example.tagger"),
                name: Cow::Borrowed(rating::FMPS_KEY),
            },
            AtomData::UTF8("0.60".to_string()),
        ));
        tag.save_to_path(&path, WriteOptions::default()).unwrap();

        let fields = read(&path).unwrap();
        assert_eq!(value_of(&fields, &Field::Rating).as_deref(), Some("6"));
        assert!(
            !fields.iter().any(|(f, _)| matches!(f, Field::Custom(_))),
            "the rating atom must not surface as a custom row: {fields:?}"
        );
        assert!(read_unknown(&path).unwrap().is_empty());

        commit(&path, &[set(Field::Rating, "7.5")]).unwrap();
        assert_eq!(rating::read_path(&path), Some(75));
        assert_eq!(fmps_atoms(&path), vec!["0.75".to_string()]);
    }

    fn fmps_atoms(path: &Path) -> Vec<String> {
        parse_mp4(path)
            .unwrap()
            .ilst()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|atom| is_fmps_atom(atom.ident()))
            .flat_map(|atom| atom.into_data())
            .filter_map(|data| atom_text(&data))
            .collect()
    }

    #[test]
    fn m4a_cover_round_trips() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-cover");
        let path = m4a_file(&dir, "track.m4a");

        commit_with(&path, &[], &[set_pic(PicKind::Front, jpeg(0x11))]).unwrap();
        let pictures = read_pictures(&path).unwrap();
        assert_eq!(pictures.len(), 1);
        assert_eq!(pictures[0].0, PicKind::Front);
        assert_eq!(pictures[0].1, jpeg(0x11));

        commit_with(
            &path,
            &[],
            &[PicChange {
                kind: PicKind::Front,
                data: None,
            }],
        )
        .unwrap();
        assert!(read_pictures(&path).unwrap().is_empty());
        assert!(fs::read(&path).unwrap().ends_with(&m4a_audio()));
    }

    /// An ID3v2.4 tag holding one title, the way some rippers put it in front of a FLAC.
    fn id3_prefix() -> Vec<u8> {
        let body = [&[3u8][..], b"Front tag"].concat();
        let mut frame = b"TIT2".to_vec();
        frame.extend(synch(body.len() as u32));
        frame.extend([0, 0]);
        frame.extend(&body);

        let mut tag = b"ID3\x04\x00\x00".to_vec();
        tag.extend(synch(frame.len() as u32));
        tag.extend(frame);
        tag
    }

    #[test]
    fn a_flac_behind_an_id3_tag_takes_an_edit_and_keeps_the_tag_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "flac-id3");
        let path = flac_file(&dir, "track.flac");
        let flac = fs::read(&path).unwrap();
        let prefix = id3_prefix();
        fs::write(&path, [prefix.clone(), flac.clone()].concat()).unwrap();

        commit(&path, &[set(Field::Title, "Edited")]).unwrap();

        let after = fs::read(&path).unwrap();
        assert!(
            after.starts_with(&prefix),
            "the ID3 block stays byte for byte"
        );
        assert!(
            after.ends_with(&flac[flac.len() - 600..]),
            "and the audio too"
        );
        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Title).as_deref(),
            Some("Edited")
        );
    }

    fn png() -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        out.extend([0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);
        out
    }

    /// The raw `ilst` children named `name`.
    fn ilst_children_named(path: &Path, name: &[u8; 4]) -> Vec<Vec<u8>> {
        crate::mp4::ilst_children(path)
            .unwrap()
            .into_iter()
            .filter(|raw| raw.get(4..8) == Some(&name[..]))
            .collect()
    }

    fn data_children(raw: &[u8]) -> usize {
        atom_children(&raw[8..])
            .unwrap()
            .iter()
            .filter(|(kind, _)| *kind == b"data")
            .count()
    }

    #[test]
    fn m4a_takes_two_genres_in_one_atom() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-genres");
        let path = m4a_file(&dir, "track.m4a");

        commit(&path, &[set(Field::Genre, "Rock; Pop")]).unwrap();

        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Genre).as_deref(),
            Some("Rock; Pop")
        );
        let genres = ilst_children_named(&path, b"\xa9gen");
        assert_eq!(genres.len(), 1);
        assert_eq!(data_children(&genres[0]), 2);
    }

    #[test]
    fn m4a_reads_every_genre_an_atom_holds_and_keeps_it_through_an_edit() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-genre-atom");
        let genre = m4a_atom(
            b"\xa9gen",
            &[ilst_data(1, b"Rock"), ilst_data(1, b"Pop")].concat(),
        );
        let path = m4a_with(
            &dir,
            "track.m4a",
            &[m4a_atom(b"\xa9nam", &ilst_data(1, b"Old")), genre.clone()],
        );

        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Genre).as_deref(),
            Some("Rock; Pop")
        );

        commit(&path, &[set(Field::Title, "New")]).unwrap();
        assert_eq!(ilst_children_named(&path, b"\xa9gen"), [genre]);
    }

    #[test]
    fn m4a_with_two_covers_keeps_the_second_when_the_front_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-covers");
        let covers = m4a_atom(
            b"covr",
            &[ilst_data(13, &jpeg(0x11)), ilst_data(14, &png())].concat(),
        );
        let path = m4a_with(&dir, "track.m4a", std::slice::from_ref(&covers));

        commit(&path, &[set(Field::Title, "New")]).unwrap();
        assert_eq!(ilst_children_named(&path, b"covr"), [covers]);

        commit_with(&path, &[], &[set_pic(PicKind::Front, jpeg(0x22))]).unwrap();
        let stored = ilst_children_named(&path, b"covr");
        assert_eq!(stored.len(), 1);
        assert_eq!(
            data_children(&stored[0]),
            2,
            "the second cover is still stored"
        );

        let images: Vec<Vec<u8>> = embedded_pictures(&path, FileType::Mp4)
            .unwrap()
            .into_iter()
            .map(|(_, data, _)| data)
            .collect();
        assert_eq!(images, [jpeg(0x22), png()]);
        assert_eq!(read_pictures(&path).unwrap()[0].1, jpeg(0x22));
    }

    #[test]
    fn m4a_refuses_a_cover_kind_it_cannot_store() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-back");
        let path = m4a_file(&dir, "track.m4a");
        commit_with(&path, &[], &[set_pic(PicKind::Front, jpeg(0x11))]).unwrap();
        let before = fs::read(&path).unwrap();

        let refused = commit_with(&path, &[], &[set_pic(PicKind::Back, png())]).unwrap_err();

        assert_eq!(refused.refusal(), Some(&Refusal::Mp4CoverKind));
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn m4a_audio_hashes_the_same_after_the_tag_moves_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-span");
        let path = m4a_file(&dir, "track.m4a");
        let before = crate::mp4::stream_spans(&path).unwrap();

        commit(&path, &[set(Field::Comment, &"padding ".repeat(512))]).unwrap();

        let after = crate::mp4::stream_spans(&path).unwrap();
        assert_eq!(after.len(), 1);
        assert!(
            after[0].start > before[0].start + 4000,
            "the tag has to actually move the audio: {} to {}",
            before[0].start,
            after[0].start
        );
        assert_eq!(after[0].end - after[0].start, m4a_audio().len() as u64);
        let bytes = fs::read(&path).unwrap();
        assert_eq!(&bytes[after[0].start as usize..], &m4a_audio()[..]);
    }

    #[test]
    fn fragmented_m4a_with_relative_offsets_commits() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-fragmented-relative");
        let path = dir.join("track.m4a");
        fs::write(&path, m4a_fragmented_bytes(0x02_0000)).unwrap();
        let before = crate::mp4::stream_spans(&path).unwrap();
        assert_eq!(before.len(), 2);

        assert!(supported(&path));
        commit(
            &path,
            &[
                set(Field::Title, "Yesterwynde"),
                set(Field::Comment, &"padding ".repeat(512)),
            ],
        )
        .unwrap();

        let fields = read(&path).unwrap();
        assert!(fields.contains(&(Field::Title, "Yesterwynde".into())));
        let after = crate::mp4::stream_spans(&path).unwrap();
        assert_eq!(after.len(), 2);
        assert!(
            after[0].start > before[0].start + 4000,
            "the tag has to actually move the fragment: {} to {}",
            before[0].start,
            after[0].start
        );
        let bytes = fs::read(&path).unwrap();
        let moof = m4a_moof(0x02_0000);
        assert_eq!(
            &bytes[after[0].start as usize..after[0].end as usize],
            &moof[8..]
        );
        assert!(bytes.ends_with(&m4a_audio()));
    }

    #[test]
    fn fragmented_m4a_with_absolute_offsets_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-fragmented-absolute");
        let offset = dir.join("offset.m4a");
        fs::write(&offset, m4a_fragmented_bytes(0x02_0001)).unwrap();
        let indexed = dir.join("indexed.m4a");
        let mut bytes = m4a_fragmented_bytes(0x02_0000);
        bytes.extend(m4a_atom(b"sidx", &[0u8; 32]));
        fs::write(&indexed, &bytes).unwrap();

        for path in [&offset, &indexed] {
            assert!(!supported(path), "{}", path.display());
            let error = commit(path, &[set(Field::Title, "Nope")]).unwrap_err();
            assert_eq!(error.refusal(), Some(&Refusal::FragmentedMp4), "{error}");
            assert!(read(path).is_err());
        }
        assert!(fs::read(&offset).unwrap().ends_with(&m4a_audio()));
        assert_eq!(fs::read(&indexed).unwrap(), bytes);
    }

    #[test]
    fn replaygain_survives_a_field_edit() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "replaygain-kept");

        for path in [mp3_file(&dir, "track.mp3"), flac_file(&dir, "track.flac")] {
            commit(
                &path,
                &[
                    set(Field::Custom("REPLAYGAIN_TRACK_GAIN".into()), "-7.35 dB"),
                    set(Field::Custom("REPLAYGAIN_TRACK_PEAK".into()), "0.987654"),
                ],
            )
            .unwrap();
            commit(&path, &[set(Field::Title, "Levelled")]).unwrap();

            let rg = crate::scanner::read_one(&path).unwrap().replay_gain;
            assert_eq!(rg.track_db, Some(-7.35), "{}", path.display());
            assert_eq!(rg.track_peak, Some(0.987654), "{}", path.display());
        }
    }

    #[test]
    fn a_vector_written_into_a_file_outlives_its_database_row() {
        use crate::embeddings;

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "embedding-round-trip");
        let vec: Vec<f32> = (0..64)
            .map(|i| (i as f32 - 32.0) * 0.37 + (i as f32) * (i as f32) * 0.02)
            .collect();

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::store::init_schema(&conn).unwrap();

        for path in [mp3_file(&dir, "track.mp3"), flac_file(&dir, "track.flac")] {
            let name = path.display().to_string();
            commit_embedding(&path, "builtin-v1", &vec).unwrap();

            let fields = read(&path).unwrap();
            assert!(
                !fields
                    .iter()
                    .any(|(f, _)| matches!(f, Field::Custom(k) if embed_tag::is_key(k))),
                "the vector must stay out of the field list, {name}"
            );

            conn.execute(
                "INSERT INTO tracks (path, title, artist, album, genre, year, track_no,
                    duration_ms, size, mtime)
                 VALUES (?1, 'T', 'A', 'Al', 'g', 0, 1, 200000, 0, 0)",
                rusqlite::params![name],
            )
            .unwrap();
            let id = conn.last_insert_rowid();
            embeddings::upsert(&conn, id, "builtin-v1", &vec).unwrap();
            embeddings::clear(&conn, "builtin-v1").unwrap();
            assert_eq!(embeddings::vector(&conn, id, "builtin-v1").unwrap(), None);

            let recovered = embed_tag::read(&path, "builtin-v1", vec.len())
                .unwrap_or_else(|| panic!("no vector came back off {name}"));
            embeddings::upsert(&conn, id, "builtin-v1", &recovered).unwrap();
            let stored = embeddings::vector(&conn, id, "builtin-v1")
                .unwrap()
                .unwrap();
            assert_eq!(stored.len(), vec.len(), "{name}");
            for (a, b) in vec.iter().zip(&stored) {
                let tolerance = (a.abs() * 1e-3).max(1e-6);
                assert!((a - b).abs() <= tolerance, "{a} came back as {b}, {name}");
            }

            assert!(embed_tag::read(&path, "panns-cnn10", vec.len()).is_none());
            assert!(embed_tag::read(&path, "builtin-v1", vec.len() + 1).is_none());
        }
    }

    fn generic_tag(path: &Path) -> Tag {
        match file_type(path).unwrap() {
            FileType::Mpeg => {
                parse_mpeg(path)
                    .unwrap()
                    .id3v2()
                    .cloned()
                    .unwrap_or_default()
                    .split_tag()
                    .1
            }
            FileType::Flac => {
                parse_flac(path)
                    .unwrap()
                    .vorbis_comments()
                    .cloned()
                    .unwrap_or_default()
                    .split_tag()
                    .1
            }
            _ => unreachable!("the fixtures are mp3 and flac"),
        }
    }

    #[test]
    fn replay_gain_writes_the_four_tags_and_clears_on_none() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "replay-gain-write");
        for path in [mp3_file(&dir, "track.mp3"), flac_file(&dir, "track.flac")] {
            let file = path.display().to_string();
            commit(
                &path,
                &[
                    set(Field::Title, "Measured"),
                    set(Field::Custom("MOOD_ROX".into()), "calm"),
                ],
            )
            .unwrap();

            commit_replay_gain(
                &path,
                ReplayGain {
                    track_db: Some(-6.5),
                    track_peak: Some(0.998762),
                    album_db: Some(-8.1),
                    album_peak: Some(1.023),
                },
            )
            .unwrap();

            let tag = generic_tag(&path);
            assert_eq!(
                tag.get_string(ItemKey::ReplayGainTrackGain),
                Some("-6.50 dB"),
                "{file}"
            );
            assert_eq!(
                tag.get_string(ItemKey::ReplayGainTrackPeak),
                Some("0.998762"),
                "{file}"
            );
            assert_eq!(
                tag.get_string(ItemKey::ReplayGainAlbumGain),
                Some("-8.10 dB"),
                "{file}"
            );
            assert_eq!(
                tag.get_string(ItemKey::ReplayGainAlbumPeak),
                Some("1.023000"),
                "{file}"
            );

            let rg = replaygain::read(&tag);
            assert_eq!(rg.track_db, Some(-6.5), "{file}");
            assert_eq!(rg.track_peak, Some(0.998762), "{file}");
            assert_eq!(rg.album_db, Some(-8.1), "{file}");
            assert_eq!(rg.album_peak, Some(1.023), "{file}");

            let fields = read(&path).unwrap();
            assert_eq!(
                value_of(&fields, &Field::Title).as_deref(),
                Some("Measured"),
                "{file}"
            );
            assert_eq!(
                value_of(&fields, &Field::Custom("MOOD_ROX".into())).as_deref(),
                Some("calm"),
                "{file}"
            );

            commit_replay_gain(
                &path,
                ReplayGain {
                    track_db: Some(-6.0),
                    ..ReplayGain::default()
                },
            )
            .unwrap();
            let rg = replaygain::read(&generic_tag(&path));
            assert_eq!(rg.track_db, Some(-6.0), "{file}");
            assert_eq!(rg.track_peak, None, "{file}");
            assert_eq!(rg.album_db, None, "{file}");
            assert_eq!(rg.album_peak, None, "{file}");

            commit_replay_gain(&path, ReplayGain::default()).unwrap();
            assert_eq!(
                replaygain::read(&generic_tag(&path)),
                ReplayGain::default(),
                "{file}"
            );
            assert_eq!(
                value_of(&read(&path).unwrap(), &Field::Title).as_deref(),
                Some("Measured"),
                "{file}"
            );
        }
    }

    #[test]
    fn replay_gain_replaces_a_differently_cased_tag() {
        let mut body = vec![0x00];
        body.extend(b"replaygain_track_gain\0");
        body.extend(b"-3.00 dB");
        let mut frames = b"TXXX".to_vec();
        frames.extend(synch(body.len() as u32));
        frames.extend([0x00, 0x00]);
        frames.extend(&body);
        let mut bytes = b"ID3\x04\x00\x00".to_vec();
        bytes.extend(synch(frames.len() as u32));
        bytes.extend(&frames);
        bytes.extend(mpeg_audio());

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "replay-gain-case");
        let path = dir.join("track.mp3");
        fs::write(&path, bytes).unwrap();
        assert_eq!(
            replaygain::read(&generic_tag(&path)).track_db,
            Some(-3.0),
            "the fixture starts out levelled"
        );

        commit_replay_gain(
            &path,
            ReplayGain {
                track_db: Some(-9.25),
                ..ReplayGain::default()
            },
        )
        .unwrap();
        assert_eq!(replaygain::read(&generic_tag(&path)).track_db, Some(-9.25));
        let raw = parse_mpeg(&path).unwrap().id3v2().cloned().unwrap();
        let descriptions: Vec<String> = (&raw)
            .into_iter()
            .filter_map(|frame| match frame {
                Frame::UserText(f) => Some(f.description.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(descriptions, ["REPLAYGAIN_TRACK_GAIN"]);

        commit_replay_gain(&path, ReplayGain::default()).unwrap();
        assert_eq!(replaygain::read(&generic_tag(&path)), ReplayGain::default());
        assert!(fs::read(&path).unwrap().ends_with(&mpeg_audio()));
    }

    #[test]
    fn genre_list_round_trips_as_native_multiples() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "genre-multi");

        let mp3 = mp3_file(&dir, "track.mp3");
        commit(&mp3, &[set(Field::Genre, "Electronic; Ambient")]).unwrap();
        let fields = read(&mp3).unwrap();
        assert_eq!(
            value_of(&fields, &Field::Genre).as_deref(),
            Some("Electronic; Ambient")
        );
        let generic = parse_mpeg(&mp3)
            .unwrap()
            .id3v2()
            .unwrap()
            .clone()
            .split_tag()
            .1;
        let parts: Vec<&str> = generic.get_strings(ItemKey::Genre).collect();
        assert_eq!(parts, ["Electronic", "Ambient"]);

        let flac = flac_file(&dir, "track.flac");
        commit(&flac, &[set(Field::Genre, " Electronic ;; Ambient")]).unwrap();
        let fields = read(&flac).unwrap();
        assert_eq!(
            value_of(&fields, &Field::Genre).as_deref(),
            Some("Electronic; Ambient")
        );
        let vorbis = parse_flac(&flac)
            .unwrap()
            .vorbis_comments()
            .unwrap()
            .clone();
        let parts: Vec<&str> = vorbis.get_all("GENRE").collect();
        assert_eq!(parts, ["Electronic", "Ambient"]);

        commit(&flac, &[set(Field::Genre, "Jazz")]).unwrap();
        let vorbis = parse_flac(&flac)
            .unwrap()
            .vorbis_comments()
            .unwrap()
            .clone();
        assert_eq!(vorbis.get_all("GENRE").count(), 1);
        commit(&flac, &[set(Field::Genre, " ; ")]).unwrap();
        assert_eq!(value_of(&read(&flac).unwrap(), &Field::Genre), None);
    }

    #[test]
    fn unrelated_commit_keeps_other_fields() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "retention");
        let path = mp3_file(&dir, "track.mp3");
        commit(
            &path,
            &[
                set(Field::Title, "Original"),
                set(Field::Custom("MOOD_ROX".into()), "calm"),
            ],
        )
        .unwrap();
        commit(&path, &[set(Field::Artist, "Someone")]).unwrap();
        let fields = read(&path).unwrap();
        assert_eq!(
            value_of(&fields, &Field::Title).as_deref(),
            Some("Original")
        );
        assert_eq!(
            value_of(&fields, &Field::Custom("MOOD_ROX".into())).as_deref(),
            Some("calm")
        );
    }

    #[test]
    fn rating_round_trips_with_half_points() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "rating");
        for path in [mp3_file(&dir, "track.mp3"), flac_file(&dir, "track.flac")] {
            commit(&path, &[set(Field::Rating, "7.5")]).unwrap();
            let fields = read(&path).unwrap();
            assert_eq!(value_of(&fields, &Field::Rating).as_deref(), Some("7.5"));
            assert!(
                !fields.iter().any(
                    |(f, _)| matches!(f, Field::Custom(k) if k.eq_ignore_ascii_case("FMPS_Rating"))
                ),
                "the FMPS carrier reads as the rating, not a custom"
            );
            assert_eq!(crate::rating::read_path(&path), Some(75));

            commit(&path, &[clear(Field::Rating)]).unwrap();
            assert_eq!(value_of(&read(&path).unwrap(), &Field::Rating), None);
            assert_eq!(crate::rating::read_path(&path), None);
        }
    }

    #[test]
    fn unrelated_flac_commit_keeps_a_bare_rating() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "bare-rating");
        let path = flac_file(&dir, "track.flac");
        commit(&path, &[set(Field::Custom("RATING".into()), "80")]).unwrap();
        commit(&path, &[set(Field::Title, "Untouched rating")]).unwrap();
        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Rating).as_deref(),
            Some("8")
        );
    }

    #[test]
    fn clearing_removes_the_field() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "clear");
        let path = mp3_file(&dir, "track.mp3");
        commit(&path, &[set(Field::Comment, "temporary")]).unwrap();
        commit(&path, &[clear(Field::Comment)]).unwrap();
        assert_eq!(value_of(&read(&path).unwrap(), &Field::Comment), None);
    }

    #[test]
    fn failure_leaves_the_original_and_no_clone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "failure");
        let path = dir.join("bad.mp3");
        fs::write(&path, b"nothing resembling an audio stream").unwrap();
        let before = fs::read(&path).unwrap();
        assert!(commit(&path, &[set(Field::Title, "Nope")]).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!tmp_path(&path).exists(), "the clone must be unlinked");
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_planted_at_the_clone_name_is_replaced_and_the_write_still_lands() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "planted-clone");
        let path = mp3_file(&dir, "track.mp3");
        let decoy = dir.join("decoy");
        fs::write(&decoy, b"not yours").unwrap();
        std::os::unix::fs::symlink(&decoy, tmp_path(&path)).unwrap();

        commit(&path, &[set(Field::Title, "Landed")]).unwrap();

        assert_eq!(fs::read(&decoy).unwrap(), b"not yours");
        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Title).as_deref(),
            Some("Landed")
        );
        assert!(
            tmp_path(&path).symlink_metadata().is_err(),
            "no clone or link is left behind"
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_edit_through_a_symlink_lands_on_its_target_and_keeps_the_link() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "symlinked");
        let store = dir.join("store");
        let library = dir.join("library");
        fs::create_dir_all(&store).unwrap();
        fs::create_dir_all(&library).unwrap();

        let target = flac_file(&store, "real.flac");
        let link = library.join("link.flac");
        std::os::unix::fs::symlink(&target, &link).unwrap();

        commit(&link, &[set(Field::Title, "Through the link")]).unwrap();

        assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(fs::read_link(&link).unwrap(), target);
        assert_eq!(
            value_of(&read(&target).unwrap(), &Field::Title).as_deref(),
            Some("Through the link")
        );
        assert!(!tmp_path(&link).exists() && !tmp_path(&target).exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_hard_linked_file_is_refused_and_both_names_keep_their_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "hard-linked");
        let real = flac_file(&dir, "real.flac");
        let other = dir.join("other.flac");
        fs::hard_link(&real, &other).unwrap();
        let before = fs::read(&real).unwrap();

        let refused = commit(&real, &[set(Field::Title, "Split")]).unwrap_err();

        assert_eq!(refused.refusal(), Some(&Refusal::HardLinked));
        assert_eq!(fs::read(&real).unwrap(), before);
        assert_eq!(fs::read(&other).unwrap(), before);
        assert!(!tmp_path(&real).exists());
    }

    #[cfg(unix)]
    #[test]
    fn an_edit_keeps_the_files_extended_attributes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "xattrs");
        let path = flac_file(&dir, "track.flac");
        if xattr::set(&path, "user.rox.test", b"kept").is_err() {
            eprintln!("skipped: {} takes no extended attributes", dir.display());
            return;
        }

        commit(&path, &[set(Field::Title, "New")]).unwrap();

        assert_eq!(
            xattr::get(&path, "user.rox.test").unwrap().as_deref(),
            Some(&b"kept"[..])
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_sweep_skips_a_clone_outside_the_root_or_one_being_written() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "sweep-bounds");
        let (root, elsewhere) = (dir.join("library"), dir.join("elsewhere"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, root.join("linked")).unwrap();

        let old = std::time::SystemTime::now() - STALE_CLONE * 2;
        let stale = |path: &Path| {
            let clone = tmp_path(path);
            fs::write(&clone, b"half a copy").unwrap();
            fs::File::options()
                .write(true)
                .open(&clone)
                .unwrap()
                .set_modified(old)
                .unwrap();
            clone
        };
        let outside = stale(&mp3_file(&elsewhere, "far.mp3"));
        let through_link = root.join("linked").join(outside.file_name().unwrap());
        let owned = stale(&mp3_file(&root, "busy.mp3"));

        let canon = fs::canonicalize(&root).unwrap();
        assert!(!stale_clone(&canon, &through_link, &[]));
        assert!(!stale_clone(&canon, &owned, std::slice::from_ref(&owned)));
        assert!(
            stale_clone(&canon, &owned, &[]),
            "and only that held it back"
        );
    }

    #[test]
    fn a_read_only_file_is_refused_in_words_and_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "read-only");
        let path = flac_file(&dir, "track.flac");
        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&path, perms).unwrap();
        let before = fs::read(&path).unwrap();

        let failed = commit(&path, &[set(Field::Title, "New")]).unwrap_err();

        assert_eq!(failed.failure(), Some(&Failure::ReadOnly));
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!tmp_path(&path).exists());
    }

    #[test]
    fn a_failed_commit_says_which_step_stopped_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "failures");
        let failure = |path: &Path, value: &str| {
            commit(path, &[set(Field::Title, value)])
                .unwrap_err()
                .failure()
                .cloned()
        };

        assert_eq!(failure(&dir.join("gone.flac"), "x"), Some(Failure::Missing));

        let folder = dir.join("folder.flac");
        fs::create_dir(&folder).unwrap();
        assert_eq!(failure(&folder, "x"), Some(Failure::NotAFile));

        let empty = dir.join("empty.flac");
        fs::write(&empty, b"").unwrap();
        assert_eq!(failure(&empty, "x"), Some(Failure::Unreadable));

        // ID3 splits values on a NUL, so this one can't read back as it was written.
        let mp3 = mp3_file(&dir, "nul.mp3");
        assert_eq!(failure(&mp3, "a\0b"), Some(Failure::Verify));
    }

    /// Run as a plain user: root writes into a read-only folder anyway.
    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_is_refused_in_words() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "read-only-folder");
        let path = flac_file(&dir, "track.flac");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
        let probe = dir.join("probe");
        if fs::write(&probe, b"").is_ok() {
            let _ = fs::remove_file(&probe);
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
            eprintln!("skipped: this user writes into read-only folders");
            return;
        }

        let failed = commit(&path, &[set(Field::Title, "New")]).unwrap_err();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(failed.failure(), Some(&Failure::FolderReadOnly));
    }

    #[test]
    fn batch_isolates_the_malformed_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "batch");
        let good = mp3_file(&dir, "good.mp3");
        let bad = dir.join("bad.mp3");
        fs::write(&bad, b"nothing resembling an audio stream").unwrap();
        let edits = vec![
            Edit {
                path: good.clone(),
                changes: vec![set(Field::Title, "Made it")],
                pictures: Vec::new(),
            },
            Edit {
                path: bad,
                changes: vec![set(Field::Title, "Nope")],
                pictures: Vec::new(),
            },
        ];
        let results = commit_batch(&edits);
        assert!(results[0].1.is_ok());
        assert!(results[1].1.is_err());
        assert_eq!(
            value_of(&read(&good).unwrap(), &Field::Title).as_deref(),
            Some("Made it")
        );
    }

    fn stuff(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for (i, b) in data.iter().enumerate() {
            out.push(*b);
            if *b == 0xFF && data.get(i + 1).is_some_and(|n| *n == 0x00 || *n >= 0xE0) {
                out.push(0x00);
            }
        }
        out
    }

    fn synch(n: u32) -> [u8; 4] {
        [
            (n >> 21) as u8 & 0x7F,
            (n >> 14) as u8 & 0x7F,
            (n >> 7) as u8 & 0x7F,
            n as u8 & 0x7F,
        ]
    }

    #[test]
    fn malformed_date_frame_costs_only_itself() {
        let mut frames = Vec::new();
        for (id, text) in [(b"TIT2", "Harry"), (b"TDRC", "06-08")] {
            frames.extend(id);
            frames.extend(synch(text.len() as u32 + 1));
            frames.extend([0x00, 0x00]);
            frames.push(0x00);
            frames.extend(text.as_bytes());
        }
        let mut bytes = b"ID3\x04\x00\x00".to_vec();
        bytes.extend(synch(frames.len() as u32));
        bytes.extend(&frames);
        bytes.extend(mpeg_audio());

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "bad-date");
        let path = dir.join("track.mp3");
        fs::write(&path, bytes).unwrap();

        let fields = read(&path).unwrap();
        assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some("Harry"));
        assert_eq!(value_of(&fields, &Field::Year), None);

        commit(&path, &[set(Field::Artist, "Highland")]).unwrap();
        let fields = read(&path).unwrap();
        assert_eq!(
            value_of(&fields, &Field::Artist).as_deref(),
            Some("Highland")
        );
        assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some("Harry"));
    }

    #[test]
    fn text_commit_keeps_unsync_apic_bytes() {
        let image = [
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0xFF, 0x00, 0x59, 0xFF, 0xFF, 0xD9,
        ];
        let mut body = vec![0x00];
        body.extend(b"image/jpeg\0");
        body.push(3);
        body.extend(b"c\0");
        body.extend(image);
        let stored = stuff(&body);
        let mut frame = b"APIC".to_vec();
        frame.extend(synch(stored.len() as u32 + 4));
        frame.extend([0x00, 0x03]);
        frame.extend(synch(body.len() as u32));
        frame.extend(&stored);
        let mut tag = b"ID3\x04\x00\x80".to_vec();
        tag.extend(synch(frame.len() as u32));
        tag.extend(&frame);

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "unsync-apic");
        let path = dir.join("track.mp3");
        let mut bytes = tag;
        bytes.extend(mpeg_audio());
        fs::write(&path, bytes).unwrap();

        commit(&path, &[set(Field::Title, "Fixed")]).unwrap();
        let (cover, mime) = crate::art::cover_art(&path).expect("the cover must survive");
        assert_eq!(cover, image);
        assert_eq!(mime, "image/jpeg");
        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Title).as_deref(),
            Some("Fixed")
        );
    }

    #[test]
    fn no_op_commit_repairs_the_unsync_shape() {
        let image = [
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0xFF, 0x00, 0x59, 0xFF, 0xFF, 0xD9,
        ];
        let mut body = vec![0x00];
        body.extend(b"image/jpeg\0");
        body.push(3);
        body.extend(b"c\0");
        body.extend(image);
        let stored = stuff(&body);
        let mut frame = b"APIC".to_vec();
        frame.extend(synch(stored.len() as u32 + 4));
        frame.extend([0x00, 0x03]);
        frame.extend(synch(body.len() as u32));
        frame.extend(&stored);
        let mut tag = b"ID3\x04\x00\x80".to_vec();
        tag.extend(synch(frame.len() as u32));
        tag.extend(&frame);

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "no-op-repair");
        let path = dir.join("track.mp3");
        let mut bytes = tag;
        bytes.extend(mpeg_audio());
        fs::write(&path, bytes).unwrap();

        assert!(
            crate::tag_source::needs_repair(&path),
            "the shape flags before repair"
        );
        commit(&path, &[]).unwrap();
        assert!(
            !crate::tag_source::needs_repair(&path),
            "the rewrite clears the shape"
        );
        let (cover, mime) = crate::art::cover_art(&path).expect("the cover survives the repair");
        assert_eq!(cover, image);
        assert_eq!(mime, "image/jpeg");
        assert!(fs::read(&path).unwrap().ends_with(&mpeg_audio()));
    }

    #[test]
    fn commit_folds_padding_left_outside_the_tag() {
        let mut frames = b"TIT2".to_vec();
        frames.extend(synch("Warchief".len() as u32 + 1));
        frames.extend([0x00, 0x00]);
        frames.push(0x00);
        frames.extend(b"Warchief");
        let mut bytes = b"ID3\x04\x00\x00".to_vec();
        bytes.extend(synch(frames.len() as u32));
        bytes.extend(&frames);
        bytes.extend(std::iter::repeat_n(0u8, 1500));
        bytes.extend(mpeg_audio());

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "fold-gap");
        let path = dir.join("track.mp3");
        fs::write(&path, bytes).unwrap();

        assert!(crate::tag_source::needs_repair(&path), "the gap flags");
        commit(&path, &[set(Field::Artist, "Redpill")]).unwrap();
        assert!(
            !crate::tag_source::needs_repair(&path),
            "the fold clears it"
        );
        let fields = read(&path).unwrap();
        assert_eq!(
            value_of(&fields, &Field::Title).as_deref(),
            Some("Warchief")
        );
        assert_eq!(
            value_of(&fields, &Field::Artist).as_deref(),
            Some("Redpill")
        );
        assert!(fs::read(&path).unwrap().ends_with(&mpeg_audio()));
    }

    #[test]
    fn no_op_commit_repairs_the_stray_utf16_null() {
        let title = "Everybody's Safe Until\u{2026}";
        let mut body = vec![0x01];
        body.extend([0xFF, 0xFE]);
        for ch in title.encode_utf16() {
            body.extend(ch.to_le_bytes());
        }
        body.extend([0x00, 0x00]);
        body.push(0x00);
        let mut frames = b"TIT2".to_vec();
        frames.extend((body.len() as u32).to_be_bytes());
        frames.extend([0x00, 0x00]);
        frames.extend(&body);
        let mut bytes = b"ID3\x03\x00\x00".to_vec();
        bytes.extend(synch(frames.len() as u32));
        bytes.extend(&frames);
        bytes.extend(mpeg_audio());

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "stray-null");
        let path = dir.join("track.mp3");
        fs::write(&path, bytes).unwrap();

        assert!(
            crate::tag_source::needs_repair(&path),
            "the stray null flags"
        );
        commit(&path, &[]).unwrap();
        assert!(
            !crate::tag_source::needs_repair(&path),
            "the rewrite clears it"
        );
        let fields = read(&path).unwrap();
        assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some(title));
        assert!(fs::read(&path).unwrap().ends_with(&mpeg_audio()));
    }

    fn jpeg(marker: u8) -> Vec<u8> {
        vec![0xFF, 0xD8, 0xFF, 0xE0, marker, 0x2A, 0xFF, 0xD9]
    }

    fn set_pic(kind: PicKind, bytes: Vec<u8>) -> PicChange {
        PicChange {
            kind,
            data: Some((bytes, "image/jpeg".into())),
        }
    }

    #[test]
    fn cover_set_replace_remove_round_trips() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "covers");
        for (path, audio) in [
            (mp3_file(&dir, "track.mp3"), mpeg_audio()),
            (
                flac_file(&dir, "track.flac"),
                (0..600u32).map(|i| (i * 11 % 253) as u8).collect(),
            ),
        ] {
            let front = jpeg(0x11);
            commit_with(&path, &[], &[set_pic(PicKind::Front, front.clone())]).unwrap();
            let pics = read_pictures(&path).unwrap();
            assert_eq!(pics.len(), 1);
            assert_eq!(pics[0].0, PicKind::Front);
            assert_eq!(pics[0].1, front);
            assert!(fs::read(&path).unwrap().ends_with(&audio), "audio survives");

            let back = jpeg(0x22);
            let front2 = jpeg(0x33);
            commit_with(
                &path,
                &[],
                &[
                    set_pic(PicKind::Back, back.clone()),
                    set_pic(PicKind::Front, front2.clone()),
                ],
            )
            .unwrap();
            let pics = read_pictures(&path).unwrap();
            assert_eq!(pics.len(), 2);
            let of = |kind| {
                pics.iter()
                    .find(|(k, _, _)| *k == kind)
                    .map(|(_, d, _)| d.clone())
            };
            assert_eq!(of(PicKind::Front).as_deref(), Some(front2.as_slice()));
            assert_eq!(of(PicKind::Back).as_deref(), Some(back.as_slice()));

            commit_with(
                &path,
                &[],
                &[PicChange {
                    kind: PicKind::Front,
                    data: None,
                }],
            )
            .unwrap();
            let pics = read_pictures(&path).unwrap();
            assert_eq!(pics.len(), 1);
            assert_eq!(pics[0].0, PicKind::Back);
            assert!(fs::read(&path).unwrap().ends_with(&audio), "audio survives");
        }
    }

    #[test]
    fn cover_replace_on_unsync_mp3() {
        let image = [
            0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0xFF, 0x00, 0x59, 0xFF, 0xFF, 0xD9,
        ];
        let mut body = vec![0x00];
        body.extend(b"image/jpeg\0");
        body.push(3);
        body.extend(b"c\0");
        body.extend(image);
        let stored = stuff(&body);
        let mut frame = b"APIC".to_vec();
        frame.extend(synch(stored.len() as u32 + 4));
        frame.extend([0x00, 0x03]);
        frame.extend(synch(body.len() as u32));
        frame.extend(&stored);
        let mut tag = b"ID3\x04\x00\x80".to_vec();
        tag.extend(synch(frame.len() as u32));
        tag.extend(&frame);

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "unsync-cover");
        let path = dir.join("track.mp3");
        let mut bytes = tag;
        bytes.extend(mpeg_audio());
        fs::write(&path, bytes).unwrap();

        let new = jpeg(0x44);
        commit_with(&path, &[], &[set_pic(PicKind::Front, new.clone())]).unwrap();
        let (cover, mime) = crate::art::cover_art(&path).expect("the new cover resolves");
        assert_eq!(cover, new);
        assert_eq!(mime, "image/jpeg");
        assert!(fs::read(&path).unwrap().ends_with(&mpeg_audio()));
    }

    #[test]
    fn front_slot_owns_an_untyped_cover() {
        let image = jpeg(0x55);
        let mut body = vec![0x00];
        body.extend(b"image/jpeg\0");
        body.push(0);
        body.push(0);
        body.extend(&image);
        let mut frame = b"APIC".to_vec();
        frame.extend((body.len() as u32).to_be_bytes());
        frame.extend([0x00, 0x00]);
        frame.extend(&body);
        let mut tag = b"ID3\x03\x00\x00".to_vec();
        tag.extend(synch(frame.len() as u32));
        tag.extend(&frame);

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "untyped-cover");
        let path = dir.join("track.mp3");
        let mut bytes = tag;
        bytes.extend(mpeg_audio());
        fs::write(&path, bytes).unwrap();

        let pics = read_pictures(&path).unwrap();
        assert_eq!(pics.len(), 1);
        assert_eq!(pics[0].0, PicKind::Front);
        assert_eq!(pics[0].1, image);

        let new = jpeg(0x66);
        commit_with(&path, &[], &[set_pic(PicKind::Front, new.clone())]).unwrap();
        let pics = read_pictures(&path).unwrap();
        assert_eq!(pics.len(), 1, "the untyped cover must not orphan");
        assert_eq!(pics[0].1, new);
        assert_eq!(crate::art::cover_art(&path).unwrap().0, new);
    }

    fn mislabelled_png_mp3(dir: &Path) -> (PathBuf, Vec<u8>) {
        let mut image = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        image.extend(b"IEND\xAEB\x60\x82");
        let mut body = vec![0x00];
        body.extend(b"image/jpeg\0");
        body.push(3);
        body.push(0);
        body.extend(&image);
        let mut frame = b"APIC".to_vec();
        frame.extend(synch(body.len() as u32));
        frame.extend([0x00, 0x00]);
        frame.extend(&body);
        let mut tag = b"ID3\x04\x00\x00".to_vec();
        tag.extend(synch(frame.len() as u32));
        tag.extend(&frame);

        let path = dir.join("track.mp3");
        let mut bytes = tag;
        bytes.extend(mpeg_audio());
        fs::write(&path, bytes).unwrap();
        (path, image)
    }

    #[test]
    fn cover_art_trusts_the_bytes_over_the_declared_mime() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "mislabelled-cover-art");
        let (path, image) = mislabelled_png_mp3(&dir);

        let (bytes, mime) = crate::art::cover_art_of(&path, crate::art::ArtKind::Front)
            .expect("the cover resolves");
        assert_eq!(bytes, image);
        assert_eq!(mime, "image/png");
    }

    #[test]
    fn read_pictures_trusts_the_bytes_over_the_declared_mime() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "mislabelled-read-pictures");
        let (path, image) = mislabelled_png_mp3(&dir);

        let pics = read_pictures(&path).unwrap();
        assert_eq!(pics.len(), 1);
        assert_eq!(pics[0].0, PicKind::Front);
        assert_eq!(pics[0].1, image);
        assert_eq!(pics[0].2, "image/png");
    }

    #[test]
    fn a_tempo_lands_in_each_formats_own_key_as_whole_beats() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "tempo-round-trip");
        let mp3 = mp3_file(&dir, "track.mp3");
        let flac = flac_file(&dir, "track.flac");

        for (path, key) in [(&mp3, "TBPM"), (&flac, "BPM")] {
            commit(path, &[tempo_change(127.6)]).unwrap();

            let rows = read_unknown(path).unwrap();
            assert_eq!(text_of(&rows, key).as_deref(), Some("128"), "{key}");
            assert_eq!(
                crate::scanner::read_one(path).unwrap().bpm,
                Some(128.0),
                "the scan reads the written tempo back as {key}"
            );
        }

        let tag = parse_mpeg(&mp3).unwrap().id3v2().cloned().unwrap();
        assert!(tag.get_user_text("TBPM").is_none());
    }

    #[test]
    fn a_tempo_into_an_mp4_is_refused_before_the_file_is_touched() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "tempo-mp4");
        let path = m4a_file(&dir, "track.m4a");
        let before = fs::read(&path).unwrap();

        let err = commit(&path, &[tempo_change(120.0)]).unwrap_err();
        assert_eq!(err.refusal(), Some(&Refusal::Tempo), "{err}");
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!tmp_path(&path).exists());
    }

    fn raw_pages(bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut pages = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            let segments = usize::from(bytes[at + 26]);
            let body: usize = bytes[at + 27..at + 27 + segments]
                .iter()
                .map(|&s| usize::from(s))
                .sum();
            let end = at + 27 + segments + body;
            pages.push(bytes[at..end].to_vec());
            at = end;
        }
        pages
    }

    fn reseal(page: &mut [u8]) {
        page[22..26].fill(0);
        let crc = ogg::crc(page);
        page[22..26].copy_from_slice(&crc.to_le_bytes());
    }

    fn renumber(pages: &mut [Vec<u8>], from: u32) {
        for (i, page) in pages.iter_mut().enumerate() {
            page[18..22].copy_from_slice(&(from + i as u32).to_le_bytes());
            reseal(page);
        }
    }

    fn ogg_page(serial: u32, sequence: u32, packets: &[&[u8]]) -> Vec<u8> {
        let mut lacing = Vec::new();
        let mut body = Vec::new();
        for packet in packets {
            lacing.extend(std::iter::repeat_n(255u8, packet.len() / 255));
            lacing.push((packet.len() % 255) as u8);
            body.extend_from_slice(packet);
        }
        assert!(lacing.len() <= 255, "the test page fits one page");

        let mut page = b"OggS\0\0".to_vec();
        page.extend(0u64.to_le_bytes());
        page.extend(serial.to_le_bytes());
        page.extend(sequence.to_le_bytes());
        page.extend([0u8; 4]);
        page.push(lacing.len() as u8);
        page.extend(lacing);
        page.extend(body);
        reseal(&mut page);
        page
    }

    fn opus_tags(vendor: &[u8], items: &[&[u8]], trailing: &[u8]) -> Vec<u8> {
        let mut tags = b"OpusTags".to_vec();
        tags.extend((vendor.len() as u32).to_le_bytes());
        tags.extend_from_slice(vendor);
        tags.extend((items.len() as u32).to_le_bytes());
        for item in items {
            tags.extend((item.len() as u32).to_le_bytes());
            tags.extend_from_slice(item);
        }
        tags.extend_from_slice(trailing);
        tags
    }

    fn opus_with_page(dir: &Path, name: &str, tags_page: Vec<u8>) -> PathBuf {
        let pages = raw_pages(&fs::read(opus_fixture()).unwrap());
        let mut audio = pages[2..].to_vec();
        renumber(&mut audio, 2);

        let mut bytes = pages[0].clone();
        bytes.extend(tags_page);
        bytes.extend(audio.concat());
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn opus_serial() -> u32 {
        let bytes = fs::read(opus_fixture()).unwrap();
        u32::from_le_bytes(bytes[14..18].try_into().unwrap())
    }

    fn opus_with(dir: &Path, name: &str, tags: &[u8]) -> PathBuf {
        opus_with_page(dir, name, ogg_page(opus_serial(), 1, &[tags]))
    }

    /// The fixture has two audio pages, so this cuts its first into pages of ten packets.
    fn opus_paged(dir: &Path, name: &str) -> PathBuf {
        let pages = raw_pages(&fs::read(opus_fixture()).unwrap());
        let big = &pages[2];
        let lacing = &big[27..27 + usize::from(big[26])];
        let body = &big[27 + lacing.len()..];

        let mut packets: Vec<&[u8]> = Vec::new();
        let (mut start, mut len) = (0, 0);
        for &lace in lacing {
            len += usize::from(lace);
            if lace < 255 {
                packets.push(&body[start..start + len]);
                start += len;
                len = 0;
            }
        }

        let last_granule = u64::from_le_bytes(big[6..14].try_into().unwrap());
        let mut out = vec![pages[0].clone(), pages[1].clone()];
        for (i, chunk) in packets.chunks(10).enumerate() {
            let done = (i * 10 + chunk.len()) as u64;
            let mut page = ogg_page(opus_serial(), 0, chunk);
            let granule = last_granule * done / packets.len() as u64;
            page[6..14].copy_from_slice(&granule.to_le_bytes());
            out.push(page);
        }
        out.extend(pages[3..].iter().cloned());
        renumber(&mut out[2..], 2);

        let path = dir.join(name);
        fs::write(&path, out.concat()).unwrap();
        path
    }

    fn raw_comments(path: &Path) -> (Vec<u8>, Vec<String>, Vec<u8>) {
        let stream = ogg::Stream::read(path).unwrap();
        let comments = ogg::comments(&stream.tags).unwrap();
        (
            comments.vendor.to_vec(),
            comments
                .items
                .iter()
                .map(|item| String::from_utf8(item.to_vec()).unwrap())
                .collect(),
            comments.trailing.to_vec(),
        )
    }

    fn flac_with(dir: &Path, name: &str, vendor: &[u8], items: &[&[u8]]) -> PathBuf {
        let body = opus_tags(vendor, items, &[]);
        let body = &body[b"OpusTags".len()..];

        let path = flac_file(dir, name);
        let bytes = fs::read(&path).unwrap();
        let mut out = b"fLaC\x00\x00\x00\x22".to_vec();
        out.extend_from_slice(&bytes[8..42]);
        out.push(0x84);
        out.extend_from_slice(&(body.len() as u32).to_be_bytes()[1..]);
        out.extend_from_slice(body);
        out.extend_from_slice(&bytes[42..]);
        fs::write(&path, out).unwrap();
        path
    }

    fn raw_flac(path: &Path) -> (Vec<u8>, Vec<String>) {
        let tags = flac_comments(path).unwrap();
        let comments = ogg::comments(&tags).unwrap();
        (
            comments.vendor.to_vec(),
            comments
                .items
                .iter()
                .map(|item| String::from_utf8(item.to_vec()).unwrap())
                .collect(),
        )
    }

    #[test]
    fn flac_keeps_what_the_commit_didnt_touch() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "flac-survivors");
        let vendor = "reference libFLAC 1.4.3 20230623 \u{2603}".as_bytes();
        let items: [&[u8]; 12] = [
            b"TITLE=Old",
            b"ENCODER=Lavf61.7.100",
            b"TRACKNUMBER=03/12",
            b"DESCRIPTION=",
            b"ZETA_UNKNOWN=kept",
            b"ARTIST=First",
            b"ARTIST=Second",
            b"Album=Mixed Case Key",
            "LABEL=\u{dc}n\u{ef}c\u{f6}d\u{e9} \u{2603}".as_bytes(),
            b"DATE=2020",
            b"RATING=80",
            b"discnumber=1/2",
        ];
        let path = flac_with(&dir, "track.flac", vendor, &items);

        commit(&path, &[set(Field::Title, "New")]).unwrap();

        let (got_vendor, got) = raw_flac(&path);
        assert_eq!(
            got_vendor, vendor,
            "the vendor string is kept byte for byte"
        );
        let expected: Vec<String> = items
            .iter()
            .filter(|c| !c.ends_with(b"="))
            .map(|c| match c.starts_with(b"TITLE=") {
                true => "TITLE=New".to_string(),
                false => String::from_utf8(c.to_vec()).unwrap(),
            })
            .collect();
        assert_eq!(
            got, expected,
            "repeats, order, case and unconverted numbers survive; lofty drops the empty comment"
        );
        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Rating).as_deref(),
            Some("8")
        );
    }

    #[test]
    fn flac_named_edits_change_only_their_own_comments() {
        let items: [&[u8]; 20] = [
            b"ENCODER=Lavf61.7.100",
            b"TITLE=Old",
            b"ARTIST=Old",
            b"ALBUM=Old",
            b"ALBUMARTIST=Old",
            b"GENRE=Old",
            b"GENRE=Older",
            b"DATE=1999",
            b"TRACKNUMBER=03/12",
            b"DISCNUMBER=1/2",
            b"COMMENT=Old",
            b"COMPOSER=Old",
            b"TITLESORT=Old",
            b"ARTISTSORT=Old",
            b"ALBUMARTISTSORT=Old",
            b"ALBUMSORT=Old",
            b"UNSYNCEDLYRICS=Old",
            b"FMPS_Rating=0.4",
            b"RATING=80",
            b"ZETA_UNKNOWN=kept",
        ];
        let cases: [(Field, &str, &[&str]); 15] = [
            (Field::Title, "New", &["TITLE"]),
            (Field::Artist, "New", &["ARTIST"]),
            (Field::Album, "New", &["ALBUM"]),
            (Field::AlbumArtist, "New", &["ALBUMARTIST"]),
            (Field::Genre, "Jazz; Funk", &["GENRE"]),
            (Field::Year, "2020", &["DATE"]),
            (Field::TrackNo, "5", &["TRACKNUMBER", "TRACKTOTAL"]),
            (Field::DiscNo, "2", &["DISCNUMBER", "DISCTOTAL"]),
            (Field::Comment, "New", &["COMMENT"]),
            (Field::Composer, "New", &["COMPOSER"]),
            (Field::TitleSort, "New", &["TITLESORT"]),
            (Field::ArtistSort, "New", &["ARTISTSORT"]),
            (Field::AlbumArtistSort, "New", &["ALBUMARTISTSORT"]),
            (Field::AlbumSort, "New", &["ALBUMSORT"]),
            (Field::Lyrics, "New", &["LYRICS", "UNSYNCEDLYRICS"]),
        ];
        let rating: (Field, &str, &[&str]) = (Field::Rating, "7.5", &["RATING", "FMPS_RATING"]);

        for (field, value, owned) in cases.iter().chain([&rating]) {
            let tmp = tempfile::tempdir().unwrap();
            let dir = scratch(&tmp, &format!("flac-owned-{field:?}"));
            let path = flac_with(&dir, "track.flac", b"rox", &items);
            let others = |comments: &[String]| -> Vec<String> {
                comments
                    .iter()
                    .filter(|c| {
                        let key = c.split(['=', ':']).next().unwrap().to_ascii_uppercase();
                        !owned.contains(&key.as_str())
                    })
                    .cloned()
                    .collect()
            };
            let before = others(&raw_flac(&path).1);

            commit(&path, &[set(field.clone(), value)])
                .unwrap_or_else(|e| panic!("{field:?}: {e}"));
            assert_eq!(others(&raw_flac(&path).1), before, "{field:?} set");
            assert_eq!(
                value_of(&read(&path).unwrap(), field).as_deref(),
                Some(*value),
                "{field:?} reads back"
            );

            commit(&path, &[clear(field.clone())]).unwrap_or_else(|e| panic!("{field:?}: {e}"));
            assert_eq!(others(&raw_flac(&path).1), before, "{field:?} cleared");
            assert_eq!(value_of(&read(&path).unwrap(), field), None, "{field:?}");
        }
    }

    #[test]
    fn flac_track_number_edits_stay_coherent() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "flac-track-number");
        let joined = flac_with(&dir, "joined.flac", b"rox", &[b"TRACKNUMBER=03/12"]);
        let split = flac_with(
            &dir,
            "split.flac",
            b"rox",
            &[b"TRACKNUMBER=3", b"TRACKTOTAL=12"],
        );
        let both = flac_with(
            &dir,
            "both.flac",
            b"rox",
            &[b"TRACKNUMBER=03/12", b"TRACKTOTAL=12"],
        );

        // A joined number keeps its total in the same comment.
        let cases: [(&PathBuf, &[&str]); 3] = [
            (&joined, &["TRACKNUMBER=5/12"]),
            (&split, &["TRACKNUMBER=5", "TRACKTOTAL=12"]),
            (&both, &["TRACKNUMBER=5/12", "TRACKTOTAL=12"]),
        ];
        for (path, expected) in cases {
            commit(path, &[set(Field::TrackNo, "5")]).unwrap();
            let (_, got) = raw_flac(path);
            let mut got = got;
            got.sort();
            assert_eq!(got, expected, "{}", path.display());
            assert_eq!(
                value_of(&read(path).unwrap(), &Field::TrackNo).as_deref(),
                Some("5")
            );
        }
    }

    #[test]
    fn opus_number_edits_keep_the_total_and_lowercase_keys_dont_block_a_write() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "opus-track-number");
        let path = opus_with(
            &dir,
            "track.opus",
            &opus_tags(b"rox", &[b"TRACKNUMBER=03/12", b"discnumber=1/2"], &[]),
        );

        commit(&path, &[set(Field::Title, "New")]).unwrap();
        let (_, got, _) = raw_comments(&path);
        assert_eq!(got, ["TRACKNUMBER=03/12", "discnumber=1/2", "TITLE=New"]);

        commit(&path, &[set(Field::TrackNo, "5")]).unwrap();
        let (_, mut got, _) = raw_comments(&path);
        got.sort();
        assert_eq!(got, ["TITLE=New", "TRACKNUMBER=5/12", "discnumber=1/2"]);
    }

    #[test]
    fn number_keys_keep_their_case_across_a_write() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "number-key-case");
        let items: [&[u8]; 4] = [
            b"tracknumber=03/12",
            b"Title=Old",
            b"DiscNumber=1",
            b"tracknumber=4",
        ];
        let flac = flac_with(&dir, "case.flac", b"rox", &items);
        let opus = opus_with(&dir, "case.opus", &opus_tags(b"rox", &items, &[]));
        type Raw = fn(&Path) -> Vec<String>;
        let files: [(&PathBuf, Raw); 2] =
            [(&flac, |p| raw_flac(p).1), (&opus, |p| raw_comments(p).1)];

        for (path, raw) in files {
            commit(path, &[set(Field::Album, "New")]).unwrap();
            assert_eq!(
                raw(path),
                [
                    "tracknumber=03/12",
                    "Title=Old",
                    "DiscNumber=1",
                    "tracknumber=4",
                    "ALBUM=New"
                ],
                "{}",
                path.display()
            );

            // A total row rewrites the joined number in place, under the key it had.
            commit(path, &[row("DISCTOTAL", Some("2"))]).unwrap();
            assert_eq!(
                raw(path),
                [
                    "tracknumber=03/12",
                    "Title=Old",
                    "DiscNumber=1",
                    "tracknumber=4",
                    "ALBUM=New",
                    "DISCTOTAL=2"
                ],
                "{}",
                path.display()
            );
        }
    }

    #[test]
    fn edited_vorbis_keys_keep_their_case_and_place() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "named-key-case");
        let items: [&[u8]; 4] = [b"tracknumber=4", b"title=x", b"album=y", b"Title=second"];
        let flac = flac_with(&dir, "case.flac", b"rox", &items);
        let opus = opus_with(&dir, "case.opus", &opus_tags(b"rox", &items, &[]));
        type Raw = fn(&Path) -> Vec<String>;
        let files: [(&PathBuf, Raw); 2] =
            [(&flac, |p| raw_flac(p).1), (&opus, |p| raw_comments(p).1)];

        for (path, raw) in files {
            let edit = [set(Field::TrackNo, "5"), set(Field::Title, "New")];
            commit(path, &edit).unwrap();

            // Both title comments are the one field, so the edit leaves one, where the first was.
            assert_eq!(
                raw(path),
                ["tracknumber=5", "title=New", "album=y"],
                "{}",
                path.display()
            );

            commit(path, &[set(Field::Artist, "Added")]).unwrap();
            assert_eq!(
                raw(path).last().map(String::as_str),
                Some("ARTIST=Added"),
                "a new key goes at the end, {}",
                path.display()
            );
        }
    }

    #[test]
    fn flac_refuses_a_write_that_would_lose_a_comment() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "flac-lossy");
        let path = flac_with(
            &dir,
            "track.flac",
            b"rox",
            &[b"TITLE=Old", b"NO SEPARATOR", b"MY NOTE=kept"],
        );
        let before = fs::read(&path).unwrap();

        let err = commit(&path, &[set(Field::Title, "New")]).unwrap_err();
        assert!(err.detail().contains("NO SEPARATOR"), "{err}");
        assert_eq!(err.refusal(), None, "a verify failure isn't a refusal");
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!tmp_path(&path).exists());
    }

    fn id3_frame(version: u8, id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        match version {
            4 => out.extend(synch(body.len() as u32)),
            _ => out.extend((body.len() as u32).to_be_bytes()),
        }
        out.extend([0, 0]);
        out.extend_from_slice(body);
        out
    }

    fn latin1(text: &str) -> Vec<u8> {
        let mut out = vec![0];
        out.extend(text.bytes());
        out
    }

    /// The shapes real libraries carry, as each version stores them.
    fn library_frames(version: u8) -> Vec<Vec<u8>> {
        let mut utf16 = vec![1, 0xFF, 0xFE];
        for unit in "\u{c4}rtist \u{2603}".encode_utf16() {
            utf16.extend(unit.to_le_bytes());
        }
        let mut popm = b"Windows Media Player 9 Series\0".to_vec();
        popm.extend([196, 0, 0, 0, 3]);
        let mut apic = b"\0image/jpeg\0\x03\0".to_vec();
        apic.extend(jpeg(0x11));
        let mut private = b"WM/MediaClassPrimaryID\0".to_vec();
        private.extend([0xBC, 0x7D, 0x60, 0xD1, 0x23, 0xE3, 0xE2, 0x4B]);

        let mut frames = vec![
            id3_frame(version, b"TIT2", &latin1("Old")),
            id3_frame(version, b"TPE1", &utf16),
            id3_frame(version, b"TCON", &latin1("(17)Rock")),
            id3_frame(version, b"TRCK", &latin1("03/12")),
            id3_frame(version, b"TPOS", &latin1("01/02")),
            id3_frame(version, b"TKEY", &latin1("Am")),
            id3_frame(version, b"TXXX", b"\0MY NOTE\0kept"),
            id3_frame(version, b"COMM", b"\0eng\0hi"),
            id3_frame(version, b"POPM", &popm),
            id3_frame(version, b"APIC", &apic),
            id3_frame(version, b"PRIV", &private),
            id3_frame(version, b"MCDI", &[1, 2, 3, 4, 5, 6, 7, 8]),
            id3_frame(version, b"TSSE", &latin1("LAME 3.100")),
        ];
        match version {
            3 => {
                frames.push(id3_frame(version, b"TYER", &latin1("2020")));
                frames.push(id3_frame(version, b"TDAT", &latin1("0105")));
            }
            _ => frames.push(id3_frame(version, b"TDRC", &latin1("2020-05-01"))),
        }
        frames
    }

    fn id3v1() -> Vec<u8> {
        let mut tag = b"TAG".to_vec();
        for (text, len) in [("Old", 30), ("Artist", 30), ("Album", 30), ("2020", 4)] {
            let mut field = text.as_bytes().to_vec();
            field.resize(len, 0);
            tag.extend(field);
        }
        tag.extend([0u8; 28]);
        tag.extend([0, 3, 17]);
        tag
    }

    fn mp3_with(dir: &Path, name: &str, version: u8, frames: &[Vec<u8>], v1: bool) -> PathBuf {
        let body = frames.concat();
        let mut bytes = vec![b'I', b'D', b'3', version, 0, 0];
        bytes.extend(synch(body.len() as u32 + 64));
        bytes.extend(body);
        bytes.extend([0u8; 64]);
        bytes.extend(mpeg_audio());
        if v1 {
            bytes.extend(id3v1());
        }
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    fn ilst_data(kind: u32, payload: &[u8]) -> Vec<u8> {
        let mut body = kind.to_be_bytes().to_vec();
        body.extend([0u8; 4]);
        body.extend_from_slice(payload);
        m4a_atom(b"data", &body)
    }

    fn ilst_freeform(name: &str, payload: &[u8]) -> Vec<u8> {
        let mut body = m4a_atom(b"mean", &[&[0u8; 4][..], ITUNES_MEAN.as_bytes()].concat());
        body.extend(m4a_atom(
            b"name",
            &[&[0u8; 4][..], name.as_bytes()].concat(),
        ));
        body.extend(ilst_data(1, payload));
        m4a_atom(b"----", &body)
    }

    /// The atoms an iTunes or ffmpeg file carries, stored as those tools store them.
    fn library_atoms() -> Vec<Vec<u8>> {
        vec![
            m4a_atom(b"\xa9nam", &ilst_data(1, b"Old")),
            m4a_atom(b"\xa9ART", &ilst_data(1, b"Artist")),
            m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf61.7.100")),
            m4a_atom(b"trkn", &ilst_data(0, &[0, 0, 0, 3, 0, 12, 0, 0])),
            m4a_atom(b"disk", &ilst_data(0, &[0, 0, 0, 1, 0, 2])),
            m4a_atom(b"gnre", &ilst_data(0, &[0, 18])),
            m4a_atom(b"tmpo", &ilst_data(21, &[0, 120])),
            m4a_atom(b"cpil", &ilst_data(21, &[1])),
            m4a_atom(b"rtng", &ilst_data(21, &[0])),
            ilst_freeform("MY NOTE", "\u{dc}n\u{ef}c\u{f6}d\u{e9}".as_bytes()),
            ilst_freeform("iTunNORM", b" 00000A2B 00000A2B"),
            ilst_freeform("FMPS_Rating", b"0.8"),
            m4a_atom(b"covr", &ilst_data(13, &jpeg(0x11))),
            m4a_atom(b"xid ", &ilst_data(1, b"label:isrc:XX0000000000")),
        ]
    }

    fn m4a_with(dir: &Path, name: &str, atoms: &[Vec<u8>]) -> PathBuf {
        let mut hdlr = vec![0u8; 8];
        hdlr.extend(b"mdirappl");
        hdlr.extend([0u8; 9]);
        let mut meta = vec![0u8; 4];
        meta.extend(m4a_atom(b"hdlr", &hdlr));
        meta.extend(m4a_atom(b"ilst", &atoms.concat()));
        let udta = m4a_atom(b"udta", &m4a_atom(b"meta", &meta));

        let path = dir.join(name);
        fs::write(&path, m4a_bytes(&[m4a_mvhd(), udta])).unwrap();
        path
    }

    fn plain_frames(path: &Path) -> (u8, Vec<PlainFrame>) {
        let (version, frames) = id3_frames(path).unwrap().unwrap();
        let plain = frames
            .iter()
            .map(|frame| plain_frame(version, frame).unwrap())
            .collect();
        (version, plain)
    }

    fn tail(path: &Path) -> Vec<u8> {
        let bytes = fs::read(path).unwrap();
        bytes[bytes.len() - 128..].to_vec()
    }

    #[test]
    fn mp3_keeps_what_the_commit_didnt_touch() {
        for version in [3u8, 4] {
            let tmp = tempfile::tempdir().unwrap();
            let dir = scratch(&tmp, &format!("mp3-survivors-{version}"));
            let path = mp3_with(&dir, "track.mp3", version, &library_frames(version), true);
            let (_, before) = plain_frames(&path);

            commit(&path, &[set(Field::Title, "New")]).unwrap();

            let (written, after) = plain_frames(&path);
            assert_eq!(
                written, 4,
                "a v2.{version} tag is written as v2.4, as before this fix"
            );
            assert_eq!(tail(&path), id3v1(), "the ID3v1 tag is left as it was");

            let survivors: Vec<&PlainFrame> = before
                .iter()
                .filter(|f| !matches!(f.id(), "TIT2" | "TYER" | "TDAT"))
                .collect();
            let kept: Vec<&PlainFrame> = after
                .iter()
                .filter(|f| !matches!(f.id(), "TIT2") && !(version == 3 && f.id() == "TDRC"))
                .collect();
            assert_eq!(
                kept, survivors,
                "v2.{version}: order, encodings and values survive"
            );

            let fields = read(&path).unwrap();
            assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some("New"));
            assert_eq!(
                value_of(&fields, &Field::Year).as_deref(),
                Some("2020-05-01")
            );
            assert_eq!(value_of(&fields, &Field::TrackNo).as_deref(), Some("03"));
            assert_eq!(crate::art::cover_art(&path).unwrap().0, jpeg(0x11));
        }
    }

    #[test]
    fn mp3_named_edits_change_only_their_own_frames() {
        let cases: [(Field, &str, &[&str]); 16] = [
            (Field::Title, "New", &["TIT2"]),
            (Field::Artist, "New", &["TPE1"]),
            (Field::Album, "New", &["TALB"]),
            (Field::AlbumArtist, "New", &["TPE2"]),
            (Field::Genre, "Jazz; Funk", &["TCON"]),
            (Field::Year, "1999", &["TDRC"]),
            (Field::TrackNo, "5", &["TRCK"]),
            (Field::DiscNo, "2", &["TPOS"]),
            (Field::Comment, "New", &["COMM"]),
            (Field::Composer, "New", &["TCOM"]),
            (Field::TitleSort, "New", &["TSOT"]),
            (Field::ArtistSort, "New", &["TSOP"]),
            (Field::AlbumArtistSort, "New", &["TSO2"]),
            (Field::AlbumSort, "New", &["TSOA"]),
            (Field::Lyrics, "New", &["USLT"]),
            (Field::Rating, "7.5", &["POPM", rating::FMPS_KEY]),
        ];

        for (field, value, owned) in &cases {
            let tmp = tempfile::tempdir().unwrap();
            let dir = scratch(&tmp, &format!("mp3-owned-{field:?}"));
            let path = mp3_with(&dir, "track.mp3", 4, &library_frames(4), true);
            let others = |path: &Path| -> Vec<PlainFrame> {
                plain_frames(path)
                    .1
                    .into_iter()
                    .filter(|f| !owned.contains(&f.key().as_str()))
                    .collect()
            };
            let before = others(&path);

            commit(&path, &[set(field.clone(), value)]).unwrap();
            assert_eq!(others(&path), before, "{field:?} set");
            assert_eq!(
                value_of(&read(&path).unwrap(), field).as_deref(),
                Some(*value),
                "{field:?} reads back"
            );

            commit(&path, &[clear(field.clone())]).unwrap();
            assert_eq!(others(&path), before, "{field:?} cleared");
            assert_eq!(value_of(&read(&path).unwrap(), field), None, "{field:?}");
            assert_eq!(tail(&path), id3v1());
        }
    }

    #[test]
    fn mp3_number_edits_keep_the_total() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "mp3-track-number");
        let path = mp3_with(&dir, "track.mp3", 4, &library_frames(4), false);

        commit(&path, &[set(Field::TrackNo, "5"), set(Field::DiscNo, "2")]).unwrap();
        let frames = plain_frames(&path).1;
        let text = |id: &str| frames.iter().find(|f| f.id() == id).map(|f| f.body.clone());
        assert_eq!(text("TRCK"), Some(b"\x035/12".to_vec()));
        assert_eq!(text("TPOS"), Some(b"\x032/02".to_vec()));
    }

    #[test]
    fn clearing_a_number_with_a_total_follows_each_format() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "clear-totals");
        let numbers = [clear(Field::TrackNo), clear(Field::DiscNo)];
        let gone = |path: &Path| {
            let fields = read(path).unwrap();
            assert_eq!(value_of(&fields, &Field::TrackNo), None, "{path:?}");
            assert_eq!(value_of(&fields, &Field::DiscNo), None, "{path:?}");
        };

        // ID3 keeps the total inside the frame, so the frame goes whole.
        let mp3 = mp3_with(&dir, "track.mp3", 4, &library_frames(4), false);
        commit(&mp3, &numbers).unwrap();
        let frames = plain_frames(&mp3).1;
        let ids: Vec<&str> = frames.iter().map(PlainFrame::id).collect();
        assert!(
            !ids.iter().any(|id| ["TRCK", "TPOS"].contains(id)),
            "{ids:?}"
        );
        gone(&mp3);

        let flac = flac_with(
            &dir,
            "track.flac",
            b"rox",
            &[
                b"TITLE=Old",
                b"TRACKNUMBER=03/12",
                b"DISCNUMBER=1",
                b"DISCTOTAL=2",
            ],
        );
        commit(&flac, &numbers).unwrap();
        assert_eq!(
            raw_flac(&flac).1,
            ["TITLE=Old", "DISCTOTAL=2", "TRACKTOTAL=12"]
        );
        gone(&flac);

        let opus = opus_with(
            &dir,
            "track.opus",
            &opus_tags(b"rox", &[b"TRACKNUMBER=03/12", b"DISCNUMBER=1/2"], &[]),
        );
        commit(&opus, &numbers).unwrap();
        let (_, mut comments, _) = raw_comments(&opus);
        comments.sort();
        assert_eq!(comments, ["DISCTOTAL=2", "TRACKTOTAL=12"]);
        gone(&opus);

        let m4a = m4a_with(&dir, "track.m4a", &library_atoms());
        commit(&m4a, &numbers).unwrap();
        let numbered: Vec<Vec<u8>> = crate::mp4::ilst_children(&m4a)
            .unwrap()
            .into_iter()
            .filter(|raw| &raw[4..8] == b"trkn" || &raw[4..8] == b"disk")
            .collect();
        assert_eq!(
            numbered,
            [
                m4a_atom(b"trkn", &ilst_data(0, &[0, 0, 0, 0, 0, 12, 0, 0])),
                m4a_atom(b"disk", &ilst_data(0, &[0, 0, 0, 0, 0, 2, 0, 0])),
            ]
        );
        gone(&m4a);
    }

    #[test]
    fn mp3_refuses_a_frame_lofty_cant_write_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "mp3-compressed");
        let zlib = [0, 0, 0, 3, 120, 156, 99, 112, 204, 5, 0, 0, 242, 0, 175];
        let mut compressed = id3_frame(4, b"TKEY", &zlib);
        compressed[9] = 0x09;
        let frames = [id3_frame(4, b"TIT2", &latin1("Old")), compressed];
        let path = mp3_with(&dir, "track.mp3", 4, &frames, false);
        let before = fs::read(&path).unwrap();

        let err = commit(&path, &[set(Field::Title, "New")]).unwrap_err();
        assert_eq!(err.refusal(), Some(&Refusal::Mp3Frame("TKEY".into())));
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!tmp_path(&path).exists());
    }

    #[test]
    fn m4a_keeps_what_the_commit_didnt_touch() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-survivors");
        let atoms = library_atoms();
        let path = m4a_with(&dir, "track.m4a", &atoms);

        commit(&path, &[set(Field::Title, "New")]).unwrap();

        let after = crate::mp4::ilst_children(&path).unwrap();
        let expected: Vec<Vec<u8>> = atoms[1..]
            .iter()
            .cloned()
            .chain([m4a_atom(b"\xa9nam", &ilst_data(1, b"New"))])
            .collect();
        assert_eq!(
            after, expected,
            "every other atom keeps its bytes and its place"
        );
        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Genre).as_deref(),
            Some("Rock"),
            "the numeric gnre still reads as its genre"
        );
    }

    #[test]
    fn m4a_named_edits_change_only_their_own_atoms() {
        let cases: [(Field, &str, &[&[u8; 4]]); 4] = [
            (Field::Genre, "Jazz", &[b"\xa9gen", b"gnre"]),
            (Field::TrackNo, "5", &[b"trkn"]),
            (Field::DiscNo, "2", &[b"disk"]),
            (Field::Artist, "New", &[b"\xa9ART"]),
        ];

        for (field, value, owned) in &cases {
            let tmp = tempfile::tempdir().unwrap();
            let dir = scratch(&tmp, &format!("m4a-owned-{field:?}"));
            let path = m4a_with(&dir, "track.m4a", &library_atoms());
            let others = |path: &Path| -> Vec<Vec<u8>> {
                crate::mp4::ilst_children(path)
                    .unwrap()
                    .into_iter()
                    .filter(|raw| !owned.iter().any(|kind| &raw[4..8] == *kind))
                    .collect()
            };
            let before = others(&path);

            commit(&path, &[set(field.clone(), value)]).unwrap();
            assert_eq!(others(&path), before, "{field:?}");
            assert_eq!(
                value_of(&read(&path).unwrap(), field).as_deref(),
                Some(*value),
                "{field:?} reads back"
            );
        }

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-owned-total");
        let path = m4a_with(&dir, "track.m4a", &library_atoms());
        commit(&path, &[set(Field::TrackNo, "5")]).unwrap();
        let mp4 = parse_mp4(&path).unwrap();
        let ilst = mp4.ilst().unwrap();
        assert_eq!((ilst.track(), ilst.track_total()), (Some(5), Some(12)));
    }

    #[test]
    fn m4a_refuses_an_atom_lofty_cant_write_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-locale");
        let mut localised = m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf"));
        localised[23] = 0x01;
        let atoms = [m4a_atom(b"\xa9nam", &ilst_data(1, b"Old")), localised];
        let path = m4a_with(&dir, "track.m4a", &atoms);
        let before = fs::read(&path).unwrap();

        let err = commit(&path, &[set(Field::Title, "New")]).unwrap_err();
        assert_eq!(err.refusal(), Some(&Refusal::Mp4Atom("\u{a9}too".into())));
        assert_eq!(fs::read(&path).unwrap(), before);
        assert!(!tmp_path(&path).exists());
    }

    fn repeated_atoms(between: Vec<u8>) -> Vec<Vec<u8>> {
        vec![
            m4a_atom(b"\xa9nam", &ilst_data(1, b"Old")),
            m4a_atom(b"\xa9ART", &ilst_data(1, b"One")),
            ilst_freeform("MY NOTE", b"a"),
            between,
            m4a_atom(b"\xa9ART", &ilst_data(1, b"Two")),
            ilst_freeform("MY NOTE", b"b"),
            m4a_atom(b"cpil", &ilst_data(21, &[1])),
        ]
    }

    fn artists(path: &Path) -> Vec<String> {
        read(path)
            .unwrap()
            .into_iter()
            .filter(|(field, _)| *field == Field::Artist)
            .map(|(_, value)| value)
            .collect()
    }

    #[test]
    fn m4a_keeps_repeated_atoms_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-repeats");
        let atoms = repeated_atoms(m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf")));
        let path = m4a_with(&dir, "track.m4a", &atoms);

        commit(&path, &[set(Field::Title, "New")]).unwrap();

        let expected: Vec<Vec<u8>> = atoms[1..]
            .iter()
            .cloned()
            .chain([m4a_atom(b"\xa9nam", &ilst_data(1, b"New"))])
            .collect();
        assert_eq!(crate::mp4::ilst_children(&path).unwrap(), expected);
        assert_eq!(artists(&path), ["One", "Two"]);
    }

    #[test]
    fn m4a_moves_repeats_ahead_when_a_neighbour_cant_stay_in_place() {
        // lofty parses a two byte tmpo and writes four, so the stretch can't stay as parsed.
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-moved-repeats");
        let atoms = repeated_atoms(m4a_atom(b"tmpo", &ilst_data(21, &[0, 99])));
        let path = m4a_with(&dir, "track.m4a", &atoms);

        commit(&path, &[set(Field::Title, "New")]).unwrap();

        let order = [1, 2, 4, 5, 3, 6];
        let expected: Vec<Vec<u8>> = order
            .iter()
            .map(|&ix| atoms[ix].clone())
            .chain([m4a_atom(b"\xa9nam", &ilst_data(1, b"New"))])
            .collect();
        assert_eq!(crate::mp4::ilst_children(&path).unwrap(), expected);
        assert_eq!(artists(&path), ["One", "Two"]);
    }

    #[test]
    fn m4a_folds_repeats_lofty_cant_write_back_apart() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "m4a-folded-repeats");
        let tmpo = |bpm: u8| m4a_atom(b"tmpo", &ilst_data(21, &[0, bpm]));
        let tool = m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf"));
        let atoms = [
            m4a_atom(b"\xa9nam", &ilst_data(1, b"Old")),
            tmpo(99),
            tool.clone(),
            tmpo(120),
        ];
        let path = m4a_with(&dir, "track.m4a", &atoms);

        commit(&path, &[set(Field::Title, "New")]).unwrap();

        let both = [ilst_data(21, &[0, 99]), ilst_data(21, &[0, 120])].concat();
        let expected = vec![
            m4a_atom(b"tmpo", &both),
            tool,
            m4a_atom(b"\xa9nam", &ilst_data(1, b"New")),
        ];
        assert_eq!(crate::mp4::ilst_children(&path).unwrap(), expected);
    }

    #[test]
    fn m4a_edits_that_own_a_repeated_ident_replace_every_copy() {
        let tool = || m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf"));
        let cases = [
            (set(Field::Artist, "New"), b"\xa9ART".to_vec()),
            (set(Field::Custom("MY NOTE".into()), "c"), b"----".to_vec()),
            (
                Change {
                    field: Field::Unknown("MY NOTE".into()),
                    value: Some("c".into()),
                },
                b"----".to_vec(),
            ),
        ];

        for (ix, (change, kind)) in cases.into_iter().enumerate() {
            let tmp = tempfile::tempdir().unwrap();
            let dir = scratch(&tmp, &format!("m4a-owned-repeats-{ix}"));
            let atoms = repeated_atoms(tool());
            let path = m4a_with(&dir, "track.m4a", &atoms);

            commit(&path, std::slice::from_ref(&change)).unwrap();

            let after = crate::mp4::ilst_children(&path).unwrap();
            let owned: Vec<&Vec<u8>> = after.iter().filter(|raw| raw[4..8] == kind[..]).collect();
            assert_eq!(owned.len(), 1, "{change:?}");
            let others: Vec<&Vec<u8>> = after.iter().filter(|raw| raw[4..8] != kind[..]).collect();
            let expected: Vec<&Vec<u8>> =
                atoms.iter().filter(|raw| raw[4..8] != kind[..]).collect();
            assert_eq!(others, expected, "{change:?}");
        }
    }

    #[test]
    fn the_ilst_check_accepts_a_fold_and_nothing_looser() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "verify-folds");
        let touched = Touched::new(&[set(Field::Title, "New")]);
        let one = m4a_atom(b"\xa9ART", &ilst_data(1, b"One"));
        let two = m4a_atom(b"\xa9ART", &ilst_data(1, b"Two"));
        let tool = m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf"));
        let both = m4a_atom(
            b"\xa9ART",
            &[ilst_data(1, b"One"), ilst_data(1, b"Two")].concat(),
        );
        let swapped = m4a_atom(
            b"\xa9ART",
            &[ilst_data(1, b"Two"), ilst_data(1, b"One")].concat(),
        );

        let source = m4a_with(
            &dir,
            "source.m4a",
            &[one.clone(), tool.clone(), two.clone()],
        );
        let before = crate::mp4::ilst_children(&source).unwrap();
        let check = |name: &str, atoms: &[Vec<u8>]| {
            let path = m4a_with(&dir, name, atoms);
            verify_mp4(&before, &path, &touched, false)
        };

        assert!(check("kept.m4a", &[one.clone(), tool.clone(), two.clone()]).is_ok());
        assert!(check("folded.m4a", &[both, tool.clone()]).is_ok());
        assert!(check("ahead.m4a", &[one.clone(), two.clone(), tool.clone()]).is_ok());
        assert!(check("swapped.m4a", &[swapped, tool.clone()]).is_err());
        assert!(check("moved.m4a", &[tool.clone(), one.clone(), two]).is_err());
        assert!(check("lost.m4a", &[one, tool]).is_err());
    }

    fn row(key: &str, value: Option<&str>) -> Change {
        Change {
            field: Field::Unknown(key.into()),
            value: value.map(str::to_string),
        }
    }

    #[test]
    fn mp3_and_m4a_total_rows_keep_the_number() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "total-rows");
        let body = |path: &Path, id: &str| {
            plain_frames(path)
                .1
                .into_iter()
                .find(|f| f.id() == id)
                .map(|f| f.body)
        };
        let pair = |path: &Path, kind: &[u8; 4]| {
            crate::mp4::ilst_children(path)
                .unwrap()
                .into_iter()
                .find(|raw| &raw[4..8] == kind)
                .map(|raw| raw[raw.len() - 8..].to_vec())
        };

        for (id, total) in [("TRCK", "13"), ("TPOS", "5")] {
            let mp3 = mp3_with(&dir, &format!("{id}.mp3"), 4, &library_frames(4), false);
            let number = if id == "TRCK" { "03" } else { "01" };

            commit(&mp3, &[row(id, Some(total))]).unwrap();
            assert_eq!(
                body(&mp3, id),
                Some(format!("\x03{number}/{total}").into_bytes())
            );

            commit(&mp3, &[row(id, None)]).unwrap();
            assert_eq!(body(&mp3, id), Some(format!("\x03{number}").into_bytes()));
        }

        for (kind, number) in [(b"trkn", 3u8), (b"disk", 1u8)] {
            let name = String::from_utf8_lossy(kind).to_string();
            let m4a = m4a_with(&dir, &format!("{name}.m4a"), &library_atoms());

            commit(&m4a, &[row(&name, Some("13"))]).unwrap();
            assert_eq!(pair(&m4a, kind), Some(vec![0, 0, 0, number, 0, 13, 0, 0]));

            commit(&m4a, &[row(&name, None)]).unwrap();
            assert_eq!(pair(&m4a, kind), Some(vec![0, 0, 0, number, 0, 0, 0, 0]));
        }
    }

    #[test]
    fn vorbis_total_rows_edit_the_total_where_the_file_keeps_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "vorbis-total-rows");
        let flac = |name: &str, items: &[&[u8]]| flac_with(&dir, name, b"rox", items);

        let joined = flac(
            "joined.flac",
            &[b"TITLE=Old", b"TRACKNUMBER=03/12", b"ARTIST=A"],
        );
        commit(&joined, &[row("TRACKTOTAL", Some("13"))]).unwrap();
        assert_eq!(
            raw_flac(&joined).1,
            ["TITLE=Old", "TRACKNUMBER=03/13", "ARTIST=A"]
        );
        commit(&joined, &[row("TRACKTOTAL", None)]).unwrap();
        assert_eq!(
            raw_flac(&joined).1,
            ["TITLE=Old", "TRACKNUMBER=03", "ARTIST=A"]
        );

        let spelled = flac(
            "spelled.flac",
            &[b"DISCNUMBER=1", b"TOTALDISCS=2", b"ARTIST=A"],
        );
        commit(&spelled, &[row("DISCTOTAL", Some("3"))]).unwrap();
        assert_eq!(
            raw_flac(&spelled).1,
            ["DISCNUMBER=1", "TOTALDISCS=3", "ARTIST=A"]
        );

        let opus = opus_with(
            &dir,
            "joined.opus",
            &opus_tags(b"rox", &[b"TRACKNUMBER=3/12", b"discnumber=1/2"], &[]),
        );
        commit(&opus, &[row("DISCTOTAL", Some("4"))]).unwrap();
        assert_eq!(
            raw_comments(&opus).1,
            ["TRACKNUMBER=3/12", "discnumber=1/4"]
        );
    }

    #[test]
    fn the_number_check_catches_a_dropped_number() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "number-check");
        let with = mp3_with(&dir, "with.mp3", 4, &library_frames(4), false);
        let frames: Vec<Vec<u8>> = library_frames(4)
            .into_iter()
            .filter(|f| &f[..4] != b"TRCK")
            .collect();
        let without = mp3_with(&dir, "without.mp3", 4, &frames, false);

        let before = numbers(&with).unwrap();
        let err = verify_numbers(&before, &without, &[row("TRCK", Some("13"))]).unwrap_err();
        assert!(err.contains("TrackNumber"), "{err}");
        assert!(verify_numbers(&before, &without, &[clear(Field::TrackNo)]).is_ok());

        // Same numbers, different digits: `03/12` read back as `3/12` is a change.
        let frames: Vec<Vec<u8>> = library_frames(4)
            .into_iter()
            .map(|f| match &f[..4] {
                b"TRCK" => id3_frame(4, b"TRCK", &latin1("3/12")),
                _ => f,
            })
            .collect();
        let unpadded = mp3_with(&dir, "unpadded.mp3", 4, &frames, false);
        let err = verify_numbers(&before, &unpadded, &[row("TPOS", Some("3"))]).unwrap_err();
        assert!(err.contains("TrackNumber"), "{err}");
        assert!(verify_numbers(&before, &unpadded, &[set(Field::TrackNo, "3")]).is_ok());
    }

    #[test]
    fn number_and_total_edits_keep_the_other_part_as_stored() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "number-text");
        let trck = |path: &Path| {
            plain_frames(path)
                .1
                .into_iter()
                .find(|f| f.id() == "TRCK")
                .map(|f| String::from_utf8_lossy(&f.body[1..]).to_string())
        };
        let mp3 = |name: &str, text: &str| {
            let frames: Vec<Vec<u8>> = library_frames(4)
                .into_iter()
                .map(|f| match &f[..4] {
                    b"TRCK" => id3_frame(4, b"TRCK", &latin1(text)),
                    _ => f,
                })
                .collect();
            mp3_with(&dir, name, 4, &frames, false)
        };

        // The total edit keeps `03`, and the typed `013` keeps its zero too.
        let path = mp3("total.mp3", "03/12");
        commit(&path, &[row("TRCK", Some("013"))]).unwrap();
        assert_eq!(trck(&path).as_deref(), Some("03/013"));

        // The number edit keeps `012` and writes the number as typed.
        let path = mp3("number.mp3", "3/012");
        commit(&path, &[set(Field::TrackNo, "05")]).unwrap();
        assert_eq!(trck(&path).as_deref(), Some("05/012"));

        // Both at once.
        let path = mp3("both.mp3", "03/12");
        commit(&path, &[set(Field::TrackNo, "4"), row("TRCK", Some("09"))]).unwrap();
        assert_eq!(trck(&path).as_deref(), Some("4/09"));

        // A Vorbis number edit on a joined comment keeps the total in that comment.
        let items: [&[u8]; 3] = [b"TITLE=Old", b"TRACKNUMBER=03/012", b"ARTIST=A"];
        let flac = flac_with(&dir, "joined.flac", b"rox", &items);
        commit(&flac, &[set(Field::TrackNo, "05")]).unwrap();
        assert_eq!(
            raw_flac(&flac).1,
            ["TITLE=Old", "TRACKNUMBER=05/012", "ARTIST=A"]
        );

        let opus = opus_with(&dir, "joined.opus", &opus_tags(b"rox", &items, &[]));
        commit(&opus, &[set(Field::TrackNo, "05")]).unwrap();
        assert_eq!(
            raw_comments(&opus).1,
            ["TITLE=Old", "TRACKNUMBER=05/012", "ARTIST=A"]
        );

        // A clear still leaves the total as a comment of its own.
        commit(&flac, &[clear(Field::TrackNo)]).unwrap();
        assert_eq!(
            raw_flac(&flac).1,
            ["TITLE=Old", "ARTIST=A", "TRACKTOTAL=012"]
        );
    }

    #[test]
    fn number_edits_leave_the_total_comments_as_stored() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "vorbis-total-keys");
        let items: [&[u8]; 6] = [
            b"TITLE=Old",
            b"TRACKNUMBER=3",
            b"totaltracks=12",
            b"TRACKTOTAL=12",
            b"DISCNUMBER=1",
            b"TOTALDISCS=2",
        ];
        let totals = |comments: Vec<String>| -> Vec<String> {
            comments
                .into_iter()
                .filter(|c| c.to_ascii_uppercase().contains("TOTAL"))
                .collect()
        };
        let stored = ["totaltracks=12", "TRACKTOTAL=12", "TOTALDISCS=2"];

        let edits = [
            set(Field::TrackNo, "5"),
            clear(Field::TrackNo),
            set(Field::DiscNo, "4"),
            clear(Field::DiscNo),
        ];
        for (ix, change) in edits.iter().enumerate() {
            let flac = flac_with(&dir, &format!("{ix}.flac"), b"rox", &items);
            commit(&flac, std::slice::from_ref(change)).unwrap();
            assert_eq!(totals(raw_flac(&flac).1), stored, "flac {change:?}");

            let opus = opus_with(
                &dir,
                &format!("{ix}.opus"),
                &opus_tags(b"rox", &items[1..], &[]),
            );
            commit(&opus, std::slice::from_ref(change)).unwrap();
            assert_eq!(totals(raw_comments(&opus).1), stored, "opus {change:?}");
        }

        // A total comment holds its place among the others too.
        let flac = flac_with(&dir, "order.flac", b"rox", &items);
        commit(&flac, &[set(Field::TrackNo, "5")]).unwrap();
        assert_eq!(
            raw_flac(&flac).1,
            [
                "TITLE=Old",
                "TRACKNUMBER=5",
                "totaltracks=12",
                "TRACKTOTAL=12",
                "DISCNUMBER=1",
                "TOTALDISCS=2"
            ]
        );
    }

    #[test]
    fn two_total_comments_edit_together_and_read_as_one() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "two-totals");
        let text = |path: &Path, key: &str| {
            read_unknown(path)
                .unwrap()
                .into_iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| match v {
                    UnknownValue::Text(text) => text,
                    UnknownValue::Binary(_) => panic!("{key} read as binary"),
                })
        };

        let items: [&[u8]; 7] = [
            b"TRACKNUMBER=3",
            b"totaltracks=12",
            b"MOOD=Calm",
            b"TRACKTOTAL=12",
            b"DISCNUMBER=1/2",
            b"TOTALDISCS=2",
            b"MOOD=Calm",
        ];
        let differ: [&[u8]; 3] = [b"TRACKNUMBER=3", b"TRACKTOTAL=12", b"TOTALTRACKS=13"];

        // Each format gets the same files: equal totals, a joined number beside a total, and
        // totals that disagree.
        type Raw = fn(&Path) -> Vec<String>;
        let make = |name: &str, items: &[&[u8]], opus: bool| -> PathBuf {
            if opus {
                opus_with(
                    &dir,
                    &format!("{name}.opus"),
                    &opus_tags(b"rox", items, &[]),
                )
            } else {
                flac_with(&dir, &format!("{name}.flac"), b"rox", items)
            }
        };
        let formats: [(bool, Raw); 2] = [(false, |p| raw_flac(p).1), (true, |p| raw_comments(p).1)];

        for (opus, raw) in formats {
            let path = make("equal", &items, opus);
            assert_eq!(
                text(&path, "TRACKTOTAL").as_deref(),
                Some("12"),
                "opus {opus}"
            );
            assert_eq!(
                text(&path, "DISCTOTAL").as_deref(),
                Some("2"),
                "opus {opus}"
            );
            // Any other repeated comment still reads as two values, equal or not.
            assert_eq!(
                text(&path, "MOOD").as_deref(),
                Some("Calm; Calm"),
                "opus {opus}"
            );

            commit(
                &path,
                &[row("TRACKTOTAL", Some("13")), row("DISCTOTAL", Some("3"))],
            )
            .unwrap();
            assert_eq!(
                raw(&path),
                [
                    "TRACKNUMBER=3",
                    "totaltracks=13",
                    "MOOD=Calm",
                    "TRACKTOTAL=13",
                    "DISCNUMBER=1/3",
                    "TOTALDISCS=3",
                    "MOOD=Calm"
                ],
                "opus {opus}"
            );
            assert_eq!(
                text(&path, "TRACKTOTAL").as_deref(),
                Some("13"),
                "opus {opus}"
            );
            assert_eq!(
                text(&path, "DISCTOTAL").as_deref(),
                Some("3"),
                "opus {opus}"
            );

            commit(&path, &[row("TRACKTOTAL", None), row("DISCTOTAL", None)]).unwrap();
            assert_eq!(
                raw(&path),
                ["TRACKNUMBER=3", "MOOD=Calm", "DISCNUMBER=1", "MOOD=Calm"],
                "opus {opus}"
            );
            assert_eq!(text(&path, "TRACKTOTAL"), None, "opus {opus}");

            // Totals that disagree show both, and an edit gives them one value.
            let path = make("differ", &differ, opus);
            assert_eq!(
                text(&path, "TRACKTOTAL").as_deref(),
                Some("12; 13"),
                "opus {opus}"
            );
            commit(&path, &[row("TRACKTOTAL", Some("14"))]).unwrap();
            assert_eq!(
                raw(&path),
                ["TRACKNUMBER=3", "TRACKTOTAL=14", "TOTALTRACKS=14"],
                "opus {opus}"
            );
            assert_eq!(
                text(&path, "TRACKTOTAL").as_deref(),
                Some("14"),
                "opus {opus}"
            );
        }
    }

    #[test]
    fn an_id3_walk_that_loses_its_place_reads_as_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "id3-lost-walk");

        let clean = mp3_with(&dir, "clean.mp3", 4, &library_frames(4), false);
        let whole = id3_frames(&clean).unwrap().unwrap().1.len();
        assert_eq!(whole, library_frames(4).len());

        // Bytes that are neither a frame id nor padding, with real frames after them.
        let mut frames = vec![id3_frame(4, b"TIT2", &latin1("Kept"))];
        frames.push(b"\x01\x02not a frame".to_vec());
        frames.extend(library_frames(4));
        let lost = mp3_with(&dir, "lost.mp3", 4, &frames, false);

        assert!(id3_frames(&lost).is_err());
    }

    #[test]
    fn id3_and_ilst_checks_catch_a_changed_neighbour() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "verify-neighbours");
        let touched = Touched::new(&[set(Field::Title, "New")]);

        let mp3 = mp3_with(&dir, "a.mp3", 4, &library_frames(4), false);
        let before = id3_frames(&mp3).unwrap().unwrap();
        let mut frames = library_frames(4);
        frames[5] = id3_frame(4, b"TKEY", &latin1("Bm"));
        let changed = mp3_with(&dir, "b.mp3", 4, &frames, false);
        let err = verify_id3(&before, &changed, &touched, false).unwrap_err();
        assert!(err.contains("TKEY"), "{err}");

        let m4a = m4a_with(&dir, "a.m4a", &library_atoms());
        let before = crate::mp4::ilst_children(&m4a).unwrap();
        let mut atoms = library_atoms();
        atoms[6] = m4a_atom(b"tmpo", &ilst_data(21, &[0, 0, 0, 120]));
        let changed = m4a_with(&dir, "b.m4a", &atoms);
        let err = verify_mp4(&before, &changed, &touched, false).unwrap_err();
        assert!(err.contains("tmpo"), "{err}");
    }

    #[test]
    fn opus_writes_every_field_and_reads_it_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "opus-fields");
        let path = opus_file(&dir, "track.opus");
        let fields = [
            (Field::Title, "Ninety"),
            (Field::Artist, "Nine"),
            (Field::Album, "Numbers"),
            (Field::AlbumArtist, "Various"),
            (Field::Genre, "Electronic; Ambient"),
            (Field::Year, "2020"),
            (Field::TrackNo, "07"),
            (Field::DiscNo, "2"),
            (Field::Comment, "a note"),
            (Field::Composer, "Someone"),
            (Field::TitleSort, "Ninety, The"),
            (Field::ArtistSort, "Nine, The"),
            (Field::AlbumArtistSort, "Various, The"),
            (Field::AlbumSort, "Numbers, The"),
            (Field::Lyrics, "la la la"),
            (Field::Rating, "7.5"),
            (Field::Custom("ROX_TEST".into()), "kept"),
            (Field::Unknown("MY NOTE".into()), "unknown"),
        ];
        let mut changes: Vec<Change> = fields.iter().map(|(f, v)| set(f.clone(), v)).collect();
        changes.push(tempo_change(127.6));
        commit(&path, &changes).unwrap();

        let got = read(&path).unwrap();
        for (field, value) in &fields {
            let expected = match field {
                Field::TrackNo => "7",
                Field::Unknown(_) => continue,
                _ => value,
            };
            assert_eq!(
                value_of(&got, field).as_deref(),
                Some(expected),
                "{field:?}"
            );
        }
        let rows = read_unknown(&path).unwrap();
        assert_eq!(text_of(&rows, "MY NOTE").as_deref(), Some("unknown"));
        assert_eq!(text_of(&rows, "BPM").as_deref(), Some("128"));

        let row = crate::scanner::read_one(&path).unwrap();
        assert_eq!(row.title, "Ninety");
        assert_eq!(row.bpm, Some(128.0));
        assert_eq!(row.rating, 75);
        assert_eq!(crate::rating::read_path(&path), Some(75));

        let (_, items, _) = raw_comments(&path);
        assert!(
            items.iter().any(|c| c == "FMPS_Rating=0.75"),
            "the rating rides FMPS_Rating like FLAC's: {items:?}"
        );
        assert_eq!(
            items.iter().filter(|c| c.starts_with("GENRE=")).count(),
            2,
            "a genre list writes one comment per genre"
        );

        commit(&path, &[clear(Field::Title), clear(Field::Rating)]).unwrap();
        let got = read(&path).unwrap();
        assert_eq!(value_of(&got, &Field::Title), None);
        assert_eq!(value_of(&got, &Field::Rating), None);
        assert_eq!(value_of(&got, &Field::Artist).as_deref(), Some("Nine"));
    }

    #[test]
    fn opus_cover_reads_back_with_its_bytes_and_type() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "opus-cover");
        let path = opus_file(&dir, "track.opus");
        let front = jpeg(0x11);
        let back = jpeg(0x22);
        commit_with(
            &path,
            &[set(Field::Title, "Covered")],
            &[
                set_pic(PicKind::Front, front.clone()),
                set_pic(PicKind::Back, back.clone()),
            ],
        )
        .unwrap();

        let pics = read_pictures(&path).unwrap();
        assert_eq!(pics.len(), 2);
        for (kind, bytes) in [(PicKind::Front, &front), (PicKind::Back, &back)] {
            let (_, data, mime) = pics.iter().find(|(k, _, _)| *k == kind).unwrap();
            assert_eq!(data, bytes, "{kind:?}");
            assert_eq!(mime, "image/jpeg");
        }

        let stored = parse_opus(&path).unwrap();
        let types: Vec<PictureType> = stored
            .vorbis_comments()
            .pictures()
            .iter()
            .map(|(p, _)| p.pic_type())
            .collect();
        assert_eq!(types, [PictureType::CoverFront, PictureType::CoverBack]);
        let (_, items, _) = raw_comments(&path);
        assert_eq!(
            items
                .iter()
                .filter(|c| c.starts_with("METADATA_BLOCK_PICTURE="))
                .count(),
            2
        );
        assert_eq!(crate::art::cover_art(&path).unwrap().0, front);

        commit_with(
            &path,
            &[],
            &[PicChange {
                kind: PicKind::Front,
                data: None,
            }],
        )
        .unwrap();
        let pics = read_pictures(&path).unwrap();
        assert_eq!(pics.len(), 1);
        assert_eq!((pics[0].0, &pics[0].1), (PicKind::Back, &back));
    }

    #[test]
    fn opus_gains_go_in_as_r128_and_read_back_as_measured() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "opus-gain");
        let path = opus_with(
            &dir,
            "track.opus",
            &opus_tags(
                b"rox",
                &[
                    b"replaygain_track_gain=-3.00 dB",
                    b"REPLAYGAIN_TRACK_PEAK=0.5",
                    b"TITLE=Levelled",
                ],
                &[],
            ),
        );
        let head = ogg::Stream::read(&path).unwrap().head;

        commit_replay_gain(
            &path,
            ReplayGain {
                track_db: Some(-6.5),
                track_peak: Some(0.998762),
                album_db: Some(-8.1),
                album_peak: Some(1.023),
            },
        )
        .unwrap();

        let (_, items, _) = raw_comments(&path);
        assert!(
            items.contains(&"R128_TRACK_GAIN=-2944".to_string()),
            "{items:?}"
        );
        assert!(
            items.contains(&"R128_ALBUM_GAIN=-3354".to_string()),
            "{items:?}"
        );
        assert!(
            !items
                .iter()
                .any(|c| c.to_ascii_uppercase().starts_with("REPLAYGAIN_")),
            "no REPLAYGAIN_* and no peaks in an Opus file: {items:?}"
        );
        assert!(items.contains(&"TITLE=Levelled".to_string()));
        assert_eq!(
            ogg::Stream::read(&path).unwrap().head,
            head,
            "OpusHead, output gain included, is untouched"
        );

        let rg = crate::scanner::read_one(&path).unwrap().replay_gain;
        assert_eq!(rg.track_db, Some(-6.5));
        assert!((rg.album_db.unwrap() - -8.1).abs() <= 1.0 / 512.0, "{rg:?}");
        assert_eq!((rg.track_peak, rg.album_peak), (None, None));

        let measured = -6.537_f32;
        commit_replay_gain(
            &path,
            ReplayGain {
                track_db: Some(measured),
                ..ReplayGain::default()
            },
        )
        .unwrap();
        let rg = crate::scanner::read_one(&path).unwrap().replay_gain;
        assert!(
            (rg.track_db.unwrap() - measured).abs() <= 1.0 / 512.0,
            "{rg:?}"
        );
        assert_eq!(rg.album_db, None, "a None clears the album gain");

        let additions = replay_gain_additions(
            &path,
            ReplayGain {
                album_db: Some(-9.0),
                ..ReplayGain::default()
            },
        );
        commit(&path, &additions).unwrap();
        let rg = crate::scanner::read_one(&path).unwrap().replay_gain;
        assert_eq!(rg.album_db, Some(-9.0));
        assert!(
            (rg.track_db.unwrap() - measured).abs() <= 1.0 / 512.0,
            "an addition leaves the track gain alone"
        );

        let err = commit(
            &path,
            &[set(Field::ReplayGain(GainKind::TrackDb), "-1.00 dB")],
        )
        .unwrap_err();
        assert_eq!(err.refusal(), Some(&Refusal::OpusReplayGain), "{err}");
    }

    #[test]
    fn opus_gain_additions_keep_the_gain_they_werent_given() {
        let step = 1.0 / 512.0;
        let track_only = ReplayGain {
            track_db: Some(-6.5),
            ..ReplayGain::default()
        };
        let album_only = ReplayGain {
            album_db: Some(-9.0),
            ..ReplayGain::default()
        };
        let replaygain: [&[u8]; 4] = [
            b"REPLAYGAIN_TRACK_GAIN=-7.00 dB",
            b"REPLAYGAIN_TRACK_PEAK=0.9",
            b"replaygain_album_gain=-8.25 dB",
            b"REPLAYGAIN_ALBUM_PEAK=1.1",
        ];
        let both: Vec<&[u8]> = replaygain
            .iter()
            .copied()
            .chain([&b"R128_TRACK_GAIN=-1000"[..], b"R128_ALBUM_GAIN=-500"])
            .collect();
        let cases: [(&str, &[&[u8]], ReplayGain); 3] = [
            ("track-only", &replaygain, track_only),
            ("album-only", &replaygain, album_only),
            ("both-schemes", &both, track_only),
        ];

        for (name, items, gain) in cases {
            let tmp = tempfile::tempdir().unwrap();
            let dir = scratch(&tmp, &format!("opus-gain-carry-{name}"));
            let path = opus_with(&dir, "track.opus", &opus_tags(b"rox", items, &[]));
            let before = crate::scanner::read_one(&path).unwrap().replay_gain;
            assert_eq!(
                (before.track_db, before.album_db),
                (Some(-7.0), Some(-8.25)),
                "{name}: the scanner starts on the REPLAYGAIN_* pair"
            );

            commit(&path, &replay_gain_additions(&path, gain)).unwrap();

            let after = crate::scanner::read_one(&path).unwrap().replay_gain;
            let expect = |given: Option<f32>, old: Option<f32>| given.or(old).unwrap();
            for (label, got, want) in [
                (
                    "track",
                    after.track_db,
                    expect(gain.track_db, before.track_db),
                ),
                (
                    "album",
                    after.album_db,
                    expect(gain.album_db, before.album_db),
                ),
            ] {
                let got = got.unwrap_or_else(|| panic!("{name}: the {label} gain is gone"));
                assert!(
                    (got - want).abs() <= step,
                    "{name} {label}: {got} vs {want}"
                );
            }

            let (_, items, _) = raw_comments(&path);
            assert!(
                !items
                    .iter()
                    .any(|c| c.to_ascii_uppercase().starts_with("REPLAYGAIN_")),
                "{name}: {items:?}"
            );
        }
    }

    #[test]
    fn opus_replaygain_comments_survive_an_unrelated_edit() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "opus-replaygain-kept");
        let path = opus_with(
            &dir,
            "track.opus",
            &opus_tags(b"rox", &[b"REPLAYGAIN_TRACK_GAIN=-7.35 dB"], &[]),
        );
        commit(&path, &[set(Field::Title, "Levelled")]).unwrap();
        let rg = crate::scanner::read_one(&path).unwrap().replay_gain;
        assert_eq!(rg.track_db, Some(-7.35));
    }

    #[test]
    fn opus_keeps_what_the_commit_didnt_touch() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "opus-survivors");
        let vendor = "rox test vendor \u{2603}".as_bytes();
        let items: [&[u8]; 9] = [
            b"encoder=Lavc62.28.102 libopus",
            b"zeta=last",
            b"MY NOTE=one",
            b"TITLE=Old",
            b"MY NOTE=two",
            b"alpha=first",
            b"TRACKNUMBER=03/12",
            b"RATING=80",
            b"Artist=Mixed Case Key",
        ];
        let path = opus_with(&dir, "track.opus", &opus_tags(vendor, &items, &[0u8; 64]));

        commit(&path, &[set(Field::Title, "New")]).unwrap();

        let (got_vendor, got, trailing) = raw_comments(&path);
        assert_eq!(
            got_vendor, vendor,
            "the vendor string is kept byte for byte"
        );
        let expected: Vec<String> = items
            .iter()
            .map(|c| match c.starts_with(b"TITLE=") {
                true => "TITLE=New".to_string(),
                false => String::from_utf8(c.to_vec()).unwrap(),
            })
            .collect();
        assert_eq!(
            got, expected,
            "repeats, order, case and unconverted numbers all survive"
        );
        assert!(
            trailing.is_empty(),
            "lofty drops zero padding, which RFC 7845 allows"
        );
        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Rating).as_deref(),
            Some("8")
        );
    }

    #[test]
    fn opus_refuses_shapes_lofty_cant_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "opus-refusals");
        let serial = opus_serial();
        let fixture = fs::read(opus_fixture()).unwrap();
        let tags = |items: &[&[u8]], trailing: &[u8]| opus_tags(b"rox", items, trailing);

        let mut cases: Vec<(&str, PathBuf)> = Vec::new();

        let mut other: Vec<Vec<u8>> = raw_pages(&fixture);
        for page in &mut other {
            page[14..18].copy_from_slice(&(serial ^ 1).to_le_bytes());
            reseal(page);
        }
        let chained = dir.join("chained.opus");
        fs::write(&chained, [fixture.clone(), other.concat()].concat()).unwrap();
        cases.push(("more than one logical stream", chained));

        let mut interleaved = Vec::new();
        for (a, b) in raw_pages(&fixture).into_iter().zip(&other) {
            interleaved.extend(a);
            interleaved.extend_from_slice(b);
        }
        let multiplexed = dir.join("multiplexed.opus");
        fs::write(&multiplexed, interleaved).unwrap();
        cases.push(("more than one logical stream", multiplexed));

        cases.push((
            "binary data after the comments",
            opus_with(&dir, "binary.opus", &tags(&[b"TITLE=x"], &[1, 2, 3])),
        ));
        cases.push((
            "a vendor string that isn't UTF-8",
            opus_with(&dir, "vendor.opus", &opus_tags(&[0xff, 0xfe], &[], &[])),
        ));
        cases.push((
            "an empty comment",
            opus_with(&dir, "empty.opus", &tags(&[b"MOOD="], &[])),
        ));
        cases.push((
            "a comment that has no key",
            opus_with(&dir, "keyless.opus", &tags(&[b"just words"], &[])),
        ));
        cases.push((
            "a comment that isn't UTF-8",
            opus_with(&dir, "latin1.opus", &tags(&[b"TITLE=caf\xe9"], &[])),
        ));
        cases.push((
            "a comment key outside the Vorbis character set",
            opus_with(&dir, "key.opus", &tags(&[b"MO~OD=x"], &[])),
        ));
        cases.push((
            "a cover that can't be decoded",
            opus_with(
                &dir,
                "cover.opus",
                &tags(&[b"METADATA_BLOCK_PICTURE=not a picture"], &[]),
            ),
        ));
        cases.push((
            "audio on the last page of the tags",
            opus_with_page(
                &dir,
                "shared.opus",
                ogg_page(serial, 1, &[&tags(&[], &[]), b"audio"]),
            ),
        ));

        let mut corrupt = fixture.clone();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 0x40;
        let crc = dir.join("crc.opus");
        fs::write(&crc, corrupt).unwrap();
        cases.push(("a page that fails its checksum", crc));

        let junk = dir.join("junk.opus");
        fs::write(&junk, [fixture.clone(), vec![b'T'; 128]].concat()).unwrap();
        cases.push(("bytes that aren't an Ogg page", junk));

        let mut gapped = raw_pages(&fixture);
        renumber(&mut gapped[2..], 3);
        let gap = dir.join("gap.opus");
        fs::write(&gap, gapped.concat()).unwrap();
        cases.push(("a gap in the page sequence", gap));

        for (reason, path) in cases {
            let before = fs::read(&path).unwrap();
            let err = commit_with(
                &path,
                &[set(Field::Title, "Nope")],
                &[set_pic(PicKind::Front, jpeg(0x55))],
            )
            .expect_err(reason);
            assert_eq!(
                err.detail(),
                format!(
                    "writing tags into an Opus file with {reason} is not supported: {}",
                    path.display()
                )
            );
            assert!(err.refusal().is_some(), "{reason}");
            assert_eq!(fs::read(&path).unwrap(), before, "{reason}");
            assert!(!tmp_path(&path).exists(), "{reason}");
        }
    }

    #[test]
    fn opus_coverart_comes_back_as_a_block_picture_with_its_bytes() {
        use base64::Engine as _;

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "opus-coverart");
        let image = jpeg(0x66);
        let item = format!(
            "COVERART={}",
            base64::engine::general_purpose::STANDARD.encode(&image)
        );
        let path = opus_with(
            &dir,
            "track.opus",
            &opus_tags(b"rox", &[item.as_bytes()], &[]),
        );

        commit(&path, &[set(Field::Title, "Converted")]).unwrap();
        let (_, items, _) = raw_comments(&path);
        assert!(
            items.iter().all(|c| !c.starts_with("COVERART=")),
            "{items:?}"
        );
        let pics = read_pictures(&path).unwrap();
        assert_eq!(pics.len(), 1);
        assert_eq!((pics[0].0, &pics[0].1), (PicKind::Front, &image));
    }

    #[test]
    fn opus_audio_check_catches_damage() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "opus-damage");
        let path = opus_paged(&dir, "track.opus");
        let original = ogg::Stream::read(&path).unwrap();
        commit(&path, &[set(Field::Title, "Checked")]).unwrap();
        let written = ogg::Stream::read(&path).unwrap();
        original
            .same_audio(&written)
            .expect("a clean rewrite passes");

        let pages = raw_pages(&fs::read(&path).unwrap());
        let damaged = |name: &str, pages: Vec<Vec<u8>>| {
            let out = dir.join(name);
            fs::write(&out, pages.concat()).unwrap();
            let stream = ogg::Stream::read(&out).unwrap();
            assert_eq!(stream.problem(), None, "{name} is a well formed file");
            original.same_audio(&stream).unwrap_err()
        };

        let mut byte = pages.clone();
        let page = &mut byte[3];
        let at = page.len() - 10;
        page[at] ^= 0x01;
        reseal(page);
        assert!(
            damaged("byte.opus", byte).starts_with("audio packets changed"),
            "one flipped audio byte"
        );

        let mut dropped = pages.clone();
        dropped.remove(4);
        renumber(&mut dropped[4..], 4);
        assert!(
            damaged("dropped.opus", dropped).starts_with("audio packets changed"),
            "a dropped page"
        );

        let mut granule = pages.clone();
        let page = &mut granule[3];
        let value = u64::from_le_bytes(page[6..14].try_into().unwrap()) + 960;
        page[6..14].copy_from_slice(&value.to_le_bytes());
        reseal(page);
        assert_eq!(
            damaged("granule.opus", granule),
            "granule positions changed across the write"
        );

        let mut head = pages.clone();
        let page = &mut head[0];
        page[28 + 16] ^= 0x01;
        reseal(page);
        assert_eq!(
            damaged("head.opus", head),
            "OpusHead changed across the write"
        );
    }

    #[test]
    fn opus_tags_grow_past_a_page_and_shrink_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "opus-pages");
        let path = opus_file(&dir, "track.opus");
        let original = ogg::Stream::read(&path).unwrap();
        let pages_before = raw_pages(&fs::read(&path).unwrap()).len();

        let long = "x".repeat(20_000);
        commit(&path, &[set(Field::Custom("LONG".into()), &long)]).unwrap();
        let grown = raw_pages(&fs::read(&path).unwrap()).len();
        assert!(
            grown >= pages_before + 2,
            "the tags now span three pages: {pages_before} then {grown}"
        );
        original
            .same_audio(&ogg::Stream::read(&path).unwrap())
            .unwrap();
        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Custom("LONG".into())).as_deref(),
            Some(long.as_str())
        );

        commit(&path, &[clear(Field::Custom("LONG".into()))]).unwrap();
        assert_eq!(raw_pages(&fs::read(&path).unwrap()).len(), pages_before);
        original
            .same_audio(&ogg::Stream::read(&path).unwrap())
            .unwrap();
        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Custom("LONG".into())),
            None
        );
    }

    #[test]
    fn opus_carries_an_acoustic_vector() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "opus-embedding");
        let path = opus_file(&dir, "track.opus");
        let vec: Vec<f32> = (0..16).map(|i| i as f32 * 0.25 - 2.0).collect();
        assert!(embed_tag::writable(&path));
        commit_embedding(&path, "builtin-v1", &vec).unwrap();
        assert_eq!(embed_tag::read(&path, "builtin-v1", vec.len()), Some(vec));
    }
}
