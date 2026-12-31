use std::cell::Cell;
use std::fs;
use std::io::ErrorKind;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use lofty::file::FileType;

use super::ape::{stored, verify_ape};
use super::id3::{id3_frames, mpeg_tail, verify_id3};
use super::layout::{audio_span, same_audio};
use super::mp4::verify_mp4;
use super::numbers::{numbers, verify_numbers};
use super::opus::{opus_stream, verify_opus};
use super::pictures::{expected_pictures, kinds_for, verify_pictures};
use super::vorbis::{flac_comments, flac_id3_prefix, verify_comments};
use super::{
    Change, Edit, Field, PicChange, Touched, drop_stale_credits, expand_rating, file_type,
    r128_changes, replay_gain_changes, resolve_tempo, verify_fields, write_tags,
};
use crate::replaygain::ReplayGain;
use crate::{art, embed_tag};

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
    /// From before version 7, which rox doesn't play either.
    OldMusepack,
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
    /// A cue sheet edit that can't go in as asked, with every reason found.
    Cue(Vec<super::cue::CueRefusal>),
    /// A text tag the format has no place for that a reader would look in.
    TextTag(crate::text_tags::TextTag),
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
    pub(super) fn stopped_at(self, stage: Stage, path: &Path) -> WriteError {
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
    commit_linked(path, changes, pictures, break_hard_links())
}

/// The library setting that lets a save split a hard-linked file. Off, such a file is refused.
static BREAK_HARD_LINKS: AtomicBool = AtomicBool::new(false);

pub fn set_break_hard_links(on: bool) {
    BREAK_HARD_LINKS.store(on, Ordering::Relaxed);
}

pub fn break_hard_links() -> bool {
    BREAK_HARD_LINKS.load(Ordering::Relaxed)
}

pub(super) fn commit_linked(
    path: &Path,
    changes: &[Change],
    pictures: &[PicChange],
    break_links: bool,
) -> Result<(), WriteError> {
    let real = landing(path, break_links).map_err(|e| e.stopped_at(Stage::Read, path))?;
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
pub(super) enum Stage {
    Read,
    Copy,
    Write,
    Verify,
    Land,
}

/// The clones this rox is writing right now, which a sweep never touches however old they look.
static WRITING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub struct Writing(PathBuf);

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
pub(super) const STALE_CLONE: Duration = Duration::from_secs(24 * 60 * 60);

/// Removes clones a crashed write left behind, found by a scan of `root`. One goes only when it
/// is a plain file a day old or more, no write here owns it, it sits inside `root`, and the file
/// it was cloned from is still beside it. A clone with nothing beside it may be the only copy
/// of a track, so it stays. A rename's hop has its own suffix and is never swept.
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

pub(super) fn stale_clone(root: &Path, clone: &Path, writing: &[PathBuf]) -> bool {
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
///
/// With `break_links` a hard-linked file goes through as any other: the rename gives this name
/// its own copy with the new tags, and the other names keep the old bytes.
pub(super) fn landing(path: &Path, break_links: bool) -> Result<PathBuf, WriteError> {
    let linked = fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    let real = match linked {
        true => fs::canonicalize(path).map_err(|e| format!("open: {e}"))?,
        false => path.to_path_buf(),
    };

    if !break_links && hard_links(&real) > 1 {
        return Err(WriteError::refused(
            Refusal::HardLinked,
            format!("{} has more than one hard link", real.display()),
        ));
    }

    Ok(real)
}

/// A rename only needs the folder to be writable, so without this check a file this user can't
/// write would be replaced anyway.
///
/// Opening it for writing asks the system itself, so owner, group, ACLs, an immutable flag and a
/// read-only mount all answer in one call. The open neither truncates nor writes, so the file
/// keeps its bytes and its times. A file with every write bit off is refused even for root, who
/// could open it.
pub(super) fn writable(path: &Path) -> Result<(), WriteError> {
    let meta = fs::metadata(path).map_err(|e| format!("stat: {e}"))?;
    if meta.permissions().readonly() {
        let detail = format!("{} is read-only", path.display());
        return Err(WriteError::failed(Failure::ReadOnly, detail));
    }

    match fs::OpenOptions::new().write(true).open(path) {
        Ok(_) => Ok(()),
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
            ) =>
        {
            let detail = format!("{} can't be opened for writing: {e}", path.display());
            Err(WriteError::failed(Failure::ReadOnly, detail))
        }
        Err(e) => Err(format!("open for writing: {e}").into()),
    }
}

/// How many names the file has.
fn hard_links(path: &Path) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;

        // A folder's count is its subfolders, which isn't what this is asking.
        fs::metadata(path).map_or(1, |meta| if meta.is_file() { meta.nlink() } else { 1 })
    }

    // std's count of links is unstable on Windows, so the handle is asked. A folder doesn't
    // open without backup semantics, so it reads as one.
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
        };

        let Ok(file) = fs::File::open(path) else {
            return 1;
        };
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };

        // SAFETY: the handle is open for the length of the call and `info` is a plain struct
        // the call fills.
        match unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } {
            0 => 1,
            _ => u64::from(info.nNumberOfLinks),
        }
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        1
    }
}

/// Sub 0 is the file itself. A cue track's tags are its sheet's lines: in the image they would
/// apply to every track cut from it.
pub fn writes_to_file(sub: u16) -> bool {
    sub == 0
}

/// Whether a tempo can be written into the file at `path`. MP4 is out: see `resolve_tempo`.
pub fn takes_tempo(path: &Path) -> bool {
    matches!(
        file_type(path),
        Ok(FileType::Mpeg
            | FileType::Flac
            | FileType::Opus
            | FileType::WavPack
            | FileType::Ape
            | FileType::Mpc)
    )
}

pub fn commit_key(
    path: &Path,
    sub: u16,
    changes: &[Change],
    pictures: &[PicChange],
) -> Result<(), WriteError> {
    if writes_to_file(sub) {
        return commit_with(path, changes, pictures);
    }

    // A cue track's tags are its sheet's lines. A save of several tracks hands its cue edits to
    // `commit_cue` together, so a sheet-wide field can go through.
    if !pictures.is_empty() {
        return Err(super::cue::refusal(None, super::cue::CueWhy::Cover));
    }

    // A rating is kept in the library, so it needs no sheet and never looks for one.
    if super::cue::library_only(changes) {
        return Ok(());
    }

    let edit = super::CueEdit {
        image: path,
        number: sub,
        changes,
    };
    super::commit_cue(&[edit])
        .pop()
        .unwrap_or_else(|| Err("no result for the cue edit".into()))
        .map(|_| ())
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
    let ape_before = match kind {
        FileType::WavPack | FileType::Ape | FileType::Mpc => Some(stored(path, kind)?),
        _ => None,
    };
    let id3_in_front = match kind {
        FileType::Flac => Some(flac_id3_prefix(path)?),
        _ => None,
    };
    if pictures.iter().any(|p| !kinds_for(kind).contains(&p.kind)) {
        return Err(WriteError::refused(
            Refusal::Mp4CoverKind,
            "MP4 stores covers without a kind, so only the front cover can be written".into(),
        ));
    }

    let changes = resolve_tempo(kind, expand_rating(changes))?;
    let changes = drop_stale_credits(path, kind.primary_tag_type(), changes)?;
    super::text::refuse_homeless(kind, &changes)?;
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
    let audio_before = match &stream {
        Some(_) => Vec::new(),
        None => audio_span(path, kind)?,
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

    writable(path)?;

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
    } else if !same_audio((path, audio_before), (tmp, audio_span(tmp, kind)?))? {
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
    if let Some(before) = &ape_before {
        verify_ape(before, tmp, changes, pictures)?;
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
pub(super) fn sync_folder(path: &Path) {
    #[cfg(unix)]
    if let Some(folder) = path.parent() {
        let _ = fs::File::open(folder).and_then(|folder| folder.sync_all());
    }

    #[cfg(not(unix))]
    let _ = path;
}

pub const CLONE_SUFFIX: &str = ".rox-write";

/// A case-only rename parks the file under this name between its two renames.
pub const HOP_SUFFIX: &str = ".rox-move";

/// A name rox only ever writes through, so the watcher passes over it.
pub fn is_clone_path(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(CLONE_SUFFIX) || n.ends_with(HOP_SUFFIX))
}

pub fn hop_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(HOP_SUFFIX);
    path.with_file_name(name)
}

/// Keeps a scan off `path` for as long as the guard lives, as a write in progress does.
pub fn hold(path: &Path) -> Writing {
    Writing::start(path)
}

/// Puts back a file a case-only rename left under its hop name, found by a scan of `root`. Until
/// the second rename the hop is the only copy of the track, so a crash between the two would
/// otherwise lose it from the library.
///
/// One goes back only when it is a plain file inside `root`, nothing here holds it, the name
/// without the suffix is an audio file's, and nothing has that name now. Returns the paths put
/// back. Nothing is deleted or overwritten, so a stranger's file that happens to fit only gets
/// the name it already spells out.
pub fn restore_hops(root: &Path, clones: &[PathBuf]) -> Vec<PathBuf> {
    let Ok(root) = fs::canonicalize(root) else {
        return Vec::new();
    };
    let writing = WRITING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();

    let mut restored = Vec::new();
    for hop in clones {
        let Some(original) = orphaned_hop(&root, hop, &writing) else {
            continue;
        };

        // Checked again right before: a rename onto a taken name would replace it.
        if fs::symlink_metadata(&original).is_ok() {
            continue;
        }

        match fs::rename(hop, &original) {
            Ok(()) => {
                log::info!(
                    "put {} back, left by a rename that didn't finish",
                    original.display()
                );
                restored.push(original);
            }
            Err(e) => log::warn!("couldn't put {} back: {e}", hop.display()),
        }
    }

    restored
}

fn orphaned_hop(root: &Path, hop: &Path, writing: &[PathBuf]) -> Option<PathBuf> {
    let meta = fs::symlink_metadata(hop).ok()?;
    if !meta.is_file() || writing.iter().any(|held| held == hop) {
        return None;
    }

    let name = hop.file_name()?.to_str()?.strip_suffix(HOP_SUFFIX)?;
    let original = hop.with_file_name(name);
    let inside = hop
        .parent()
        .and_then(|folder| fs::canonicalize(folder).ok())
        .is_some_and(|folder| folder.starts_with(root));
    let absent = matches!(
        fs::symlink_metadata(&original),
        Err(e) if e.kind() == ErrorKind::NotFound
    );

    (inside && absent && crate::scanner::is_audio(&original)).then_some(original)
}

pub(crate) fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(CLONE_SUFFIX);
    path.with_file_name(name)
}
