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
            let mut start = leading_id3_len(&mut file)?;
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
mod tests;
