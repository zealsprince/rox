//! The 1.36.5 originals rox 2 changes, kept under `backup/1.36.5` at the paths they had in the data
//! folder. Copying that folder back over the data folder puts 1.36.5's files back, once rox 2's
//! `library.db-wal` and `library.db-shm` are deleted: SQLite would replay a log left beside the
//! restored library into it.
//!
//! A folder that went back to 1.36.5 and changed there gets a fresh set when rox 2 adopts it
//! again. The set before moves to `backup/1.36.5 (2)` and up, so `backup/1.36.5` always holds what
//! 1.36.5 left last.
//!
//! A release of rox 2 that steps the library keeps what the release before it left the same way,
//! under `backup/<that release>`.
//!
//! Every folder on the way is made here as a real folder, never followed: a link planted at
//! `backup` or `backup/1.36.5` would otherwise send the copy, credentials included, wherever it
//! points. Anything that isn't a plain folder at one of those names stops the backup, and the
//! callers then leave the original alone.

use std::io;
use std::path::{Path, PathBuf};

use super::stamp;

/// Named for the one release rox 2 adopts from, [`crate::release::LAST_V1`]. 1.36.5 names the
/// same folder in its own strings, so the two have to agree.
pub const V1: &str = "backup/1.36.5";

/// The settings files as 1.36.5 splits them, copied before rox 2's first write to any of them.
pub const SETTINGS: [&str; 6] = [
    "settings.json",
    "workspace.json",
    "windows.json",
    "session.json",
    "accounts.json",
    "presets.json",
];

/// The library and its write-ahead log. Committed changes 1.36.5 never checkpointed live only
/// in the log, so a copy without it would be missing them. The `-shm` index is rebuilt by SQLite.
pub const LIBRARY: &str = "library.db";
pub const LIBRARY_LOG: &str = "library.db-wal";

#[derive(Debug, PartialEq, Eq)]
pub enum Kept {
    Copied,

    /// A copy was already there. It's the older one, so it stays.
    Already,
}

/// Makes `backup/1.36.5/<rel_dir>` under `data` one folder at a time and hands back its path.
pub fn ready(data: &Path, rel_dir: &Path) -> io::Result<PathBuf> {
    ready_in(data, Path::new(V1), rel_dir)
}

fn ready_in(data: &Path, set: &Path, rel_dir: &Path) -> io::Result<PathBuf> {
    let mut at = data.to_path_buf();

    for part in set.join(rel_dir).components() {
        at.push(part);

        match std::fs::symlink_metadata(&at) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(not_a_folder(&at)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => std::fs::create_dir(&at)?,
            Err(e) => return Err(e),
        }
    }

    Ok(at)
}

/// Copies `data/rel` into the backup unless a copy is there already.
pub fn keep(data: &Path, rel: &Path) -> io::Result<Kept> {
    keep_in(data, Path::new(V1), rel)
}

fn keep_in(data: &Path, set: &Path, rel: &Path) -> io::Result<Kept> {
    let (dir, name) = split(rel)?;
    let to = ready_in(data, set, dir)?.join(name);

    match std::fs::symlink_metadata(&to) {
        Ok(meta) if meta.is_file() => return Ok(Kept::Already),

        // Not a copy of ours. `copy` takes the link away rather than writing through it.
        Ok(meta) if meta.file_type().is_symlink() => {}

        Ok(_) => return Err(not_a_folder(&to)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    copy(&data.join(rel), &to)?;

    Ok(Kept::Copied)
}

/// Moves `data/rel` into the backup. A name already kept there is never replaced: the file
/// takes `<stem> (2).<ext>` and up instead, the way saved workspaces dodge a taken name. A file
/// whose bytes are already kept under one of those names is dropped, or going back and forward
/// again would keep it twice and the next way back would bring both.
pub fn take(data: &Path, rel: &Path) -> io::Result<PathBuf> {
    let (dir, name) = split(rel)?;
    let dir = ready(data, dir)?;

    let name = Path::new(name);
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let ext = name
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()));
    let ext = ext.unwrap_or_default();

    let from = data.join(rel);
    let names = (1..).map(|n| match n {
        1 => dir.join(name),
        n => dir.join(format!("{stem} ({n}){ext}")),
    });

    for to in names {
        match std::fs::symlink_metadata(&to) {
            Ok(meta) if meta.is_file() && same_bytes(&from, &to)? => {
                std::fs::remove_file(&from)?;

                return Ok(to);
            }

            Ok(_) => {}

            Err(_) => {
                std::fs::rename(&from, &to)?;

                return Ok(to);
            }
        }
    }

    unreachable!("an unbounded range always finds a free name")
}

/// Copies the library and its log, if it has one. A kept `library.db` marks the pair done, so
/// the log goes first, and a log a cut-short copy left behind is replaced or dropped: replayed
/// into the kept library, it would change what 1.36.5 left.
pub fn keep_library(data: &Path) -> io::Result<Kept> {
    keep_library_in(data, Path::new(V1))
}

fn keep_library_in(data: &Path, set: &Path) -> io::Result<Kept> {
    let dir = ready_in(data, set, Path::new(""))?;
    let kept = dir.join(LIBRARY);

    match std::fs::symlink_metadata(&kept) {
        Ok(meta) if meta.is_file() => return Ok(Kept::Already),
        Ok(meta) if meta.file_type().is_symlink() => {}
        Ok(_) => return Err(not_a_folder(&kept)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    let log = data.join(LIBRARY_LOG);
    let kept_log = dir.join(LIBRARY_LOG);
    if std::fs::symlink_metadata(&log).is_ok_and(|meta| meta.is_file()) {
        copy(&log, &kept_log)?;
    } else {
        match std::fs::remove_file(&kept_log) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }

    copy(&data.join(LIBRARY), &kept)?;

    Ok(Kept::Copied)
}

/// The settings files there are, each copied once.
pub fn keep_settings(data: &Path) -> io::Result<()> {
    keep_settings_in(data, Path::new(V1))
}

fn keep_settings_in(data: &Path, set: &Path) -> io::Result<()> {
    for name in SETTINGS {
        let from = data.join(name);
        if std::fs::symlink_metadata(&from).is_err() {
            continue;
        }

        keep_in(data, set, Path::new(name))?;
    }

    Ok(())
}

/// Whether `data/rel` no longer matches its copy. A copy that isn't there is no difference,
/// since `keep` fills it in. An original gone since its copy was made is one.
pub fn differs(data: &Path, rel: &Path) -> io::Result<bool> {
    differs_in(data, Path::new(V1), rel)
}

fn differs_in(data: &Path, set: &Path, rel: &Path) -> io::Result<bool> {
    let Some(kept) = kept(data, set, rel)? else {
        return Ok(false);
    };

    let from = data.join(rel);
    match std::fs::symlink_metadata(&from) {
        Ok(_) => Ok(!same_bytes(&from, &kept)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
    }
}

/// `differs` for the library and its log as `keep_library` keeps them: a kept `library.db` marks
/// the pair done, and a log on only one side is a difference.
pub fn library_differs(data: &Path) -> io::Result<bool> {
    library_differs_in(data, Path::new(V1))
}

fn library_differs_in(data: &Path, set: &Path) -> io::Result<bool> {
    if kept(data, set, Path::new(LIBRARY))?.is_none() {
        return Ok(false);
    }

    if differs_in(data, set, Path::new(LIBRARY))? {
        return Ok(true);
    }

    match kept(data, set, Path::new(LIBRARY_LOG))? {
        Some(_) => differs_in(data, set, Path::new(LIBRARY_LOG)),
        None => Ok(std::fs::symlink_metadata(data.join(LIBRARY_LOG)).is_ok()),
    }
}

/// Moves `backup/1.36.5` to the first free `backup/1.36.5 (2)` and up, the names `take` gives files, so
/// a fresh set can take its place.
pub fn set_aside(data: &Path) -> io::Result<PathBuf> {
    set_aside_in(data, Path::new(V1))
}

fn set_aside_in(data: &Path, set: &Path) -> io::Result<PathBuf> {
    let v1 = data.join(set);
    for at in [v1.parent().unwrap_or(data), &v1] {
        if !std::fs::symlink_metadata(at)?.is_dir() {
            return Err(not_a_folder(at));
        }
    }

    let name = v1.file_name().unwrap_or_default().to_string_lossy();
    let to = (2..)
        .map(|n| v1.with_file_name(format!("{name} ({n})")))
        .find(|candidate| std::fs::symlink_metadata(candidate).is_err())
        .expect("an unbounded range always finds a free name");

    std::fs::rename(&v1, &to)?;

    Ok(to)
}

/// The set for what `release` of rox 2 left, `backup/<release>`. None unless the name is a plain
/// version: it's read from `format.json`, and a crafted one must never name a folder outside
/// `backup`, or the 1.36.5 set.
pub fn release_set(release: &str) -> Option<PathBuf> {
    let plain = release.len() <= 64
        && release.starts_with(|c: char| c.is_ascii_digit())
        && release
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));

    (plain && release != crate::release::LAST_V1).then(|| Path::new("backup").join(release))
}

/// Copies the settings files, the stamp and the library into `set`, each once, before a newer
/// rox 2 steps the library past what the release that left them reads. The library goes last, and
/// its copy marks the set whole.
///
/// A set that release left on an earlier visit, changed since, moves aside for a fresh one.
pub fn keep_release(data: &Path, set: &Path) -> io::Result<()> {
    if release_changed(data, set)? {
        set_aside_in(data, set)?;
    }

    keep_settings_in(data, set)?;
    if data.join(stamp::FILE).is_file() {
        keep_in(data, set, Path::new(stamp::FILE))?;
    }
    keep_library_in(data, set)?;

    Ok(())
}

fn release_changed(data: &Path, set: &Path) -> io::Result<bool> {
    for name in SETTINGS.iter().copied().chain([stamp::FILE]) {
        if differs_in(data, set, Path::new(name))? {
            return Ok(true);
        }
    }

    library_differs_in(data, set)
}

/// The copy of `rel` in the backup, if a plain file is there. Reads only, and like `ready`
/// follows no link on the way.
fn kept(data: &Path, set: &Path, rel: &Path) -> io::Result<Option<PathBuf>> {
    let (dir, name) = split(rel)?;
    let mut at = data.to_path_buf();

    for part in set.join(dir).components() {
        at.push(part);

        match std::fs::symlink_metadata(&at) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(not_a_folder(&at)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        }
    }

    let at = at.join(name);
    match std::fs::symlink_metadata(&at) {
        Ok(meta) if meta.is_file() => Ok(Some(at)),

        // `keep` replaces a link and stops at anything else, so neither is a copy to compare.
        Ok(_) => Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Streams both, since a library can run to hundreds of megabytes.
fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    use std::io::Read as _;

    let (mut a, mut b) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }

    let (mut left, mut right) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        let read = a.read(&mut left)?;
        if read == 0 {
            return Ok(true);
        }

        b.read_exact(&mut right[..read])?;
        if left[..read] != right[..read] {
            return Ok(false);
        }
    }
}

fn split(rel: &Path) -> io::Result<(&Path, &std::ffi::OsStr)> {
    let name = rel
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;

    Ok((rel.parent().unwrap_or(Path::new("")), name))
}

fn not_a_folder(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("{} is in the way of the backup", path.display()),
    )
}

/// The mode is set as the file is made, before any byte lands: accounts.json holds credentials
/// and must never sit readable by others, even for a moment.
/// Copies through a staged name and renames it into place, since `keep` counts any file at the
/// backup name as done: a copy cut short must never land there.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let mut input = std::fs::File::open(from)?;
    let meta = input.metadata()?;

    let mut staged = to.as_os_str().to_owned();
    staged.push(".partial");
    let staged = PathBuf::from(staged);

    match std::fs::remove_file(&staged) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
        options.mode(meta.permissions().mode() & 0o7777);
    }

    let written = options.open(&staged).and_then(|mut out| {
        let length = io::copy(&mut input, &mut out)?;
        if length != meta.len() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!(
                    "{} copied {length} of its {} bytes",
                    from.display(),
                    meta.len()
                ),
            ));
        }

        out.set_permissions(meta.permissions())?;
        out.sync_all()
    });

    // A rename replaces a link at `to` without following it.
    let landed = written.and_then(|()| std::fs::rename(&staged, to));
    if landed.is_err() {
        let _ = std::fs::remove_file(&staged);
    }

    landed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_is_named_for_the_release_rox_2_adopts_from() {
        assert_eq!(V1, format!("backup/{}", crate::release::LAST_V1));
    }

    fn data() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("rox");
        std::fs::create_dir_all(&data).unwrap();
        (tmp, data)
    }

    #[cfg(unix)]
    #[test]
    fn a_copy_is_staged_and_a_link_at_the_staged_name_is_never_followed() {
        let (tmp, data) = data();
        let outside = tmp.path().join("outside.json");
        std::fs::write(&outside, "outside").unwrap();
        std::fs::write(data.join("accounts.json"), "keys").unwrap();
        std::fs::create_dir_all(data.join(V1)).unwrap();
        let staged = data.join(V1).join("accounts.json.partial");
        std::os::unix::fs::symlink(&outside, &staged).unwrap();

        keep(&data, Path::new("accounts.json")).unwrap();

        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "outside");
        let kept = data.join(V1).join("accounts.json");
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "keys");
        assert!(std::fs::symlink_metadata(&staged).is_err());
    }

    #[test]
    fn the_library_and_its_log_are_kept_once_with_the_log_first() {
        let (_tmp, data) = data();
        std::fs::write(data.join(LIBRARY), "pages").unwrap();
        std::fs::write(data.join(LIBRARY_LOG), "frames").unwrap();
        std::fs::write(data.join("library.db-shm"), "index").unwrap();

        assert_eq!(keep_library(&data).unwrap(), Kept::Copied);
        let v1 = data.join(V1);
        assert_eq!(std::fs::read_to_string(v1.join(LIBRARY)).unwrap(), "pages");
        assert_eq!(
            std::fs::read_to_string(v1.join(LIBRARY_LOG)).unwrap(),
            "frames"
        );
        assert!(
            !v1.join("library.db-shm").exists(),
            "SQLite rebuilds the index"
        );

        std::fs::write(data.join(LIBRARY), "stepped").unwrap();
        std::fs::write(data.join(LIBRARY_LOG), "rox 2").unwrap();
        assert_eq!(keep_library(&data).unwrap(), Kept::Already);
        assert_eq!(std::fs::read_to_string(v1.join(LIBRARY)).unwrap(), "pages");
        assert_eq!(
            std::fs::read_to_string(v1.join(LIBRARY_LOG)).unwrap(),
            "frames"
        );
    }

    #[test]
    fn a_log_left_by_a_copy_cut_short_never_joins_a_library_without_one() {
        let (_tmp, data) = data();
        let v1 = data.join(V1);
        std::fs::create_dir_all(&v1).unwrap();
        std::fs::write(v1.join(LIBRARY_LOG), "stale").unwrap();
        std::fs::write(data.join(LIBRARY), "pages").unwrap();

        assert_eq!(keep_library(&data).unwrap(), Kept::Copied);
        assert!(!v1.join(LIBRARY_LOG).exists());
        assert_eq!(std::fs::read_to_string(v1.join(LIBRARY)).unwrap(), "pages");
    }

    #[test]
    fn a_library_that_cant_be_read_leaves_no_copy() {
        let (_tmp, data) = data();
        std::fs::create_dir_all(data.join(LIBRARY)).unwrap();

        assert!(keep_library(&data).is_err());
        let left: Vec<_> = std::fs::read_dir(data.join(V1))
            .unwrap()
            .flatten()
            .collect();
        assert!(left.is_empty(), "{left:?}");
        assert!(data.join(LIBRARY).is_dir());
    }

    /// procfs reports a length of zero for files that read back bytes, which is a copy whose
    /// length disagrees with its source's.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_copy_whose_length_disagrees_with_its_source_never_lands() {
        let (_tmp, data) = data();
        let to = data.join("status");

        let err = copy(Path::new("/proc/self/status"), &to).unwrap_err();

        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
        assert!(!to.exists());
        assert!(!data.join("status.partial").exists());
    }

    #[test]
    fn a_kept_file_lands_at_its_own_path_once() {
        let (_tmp, data) = data();
        std::fs::write(data.join("windows.json"), "first").unwrap();

        assert_eq!(
            keep(&data, Path::new("windows.json")).unwrap(),
            Kept::Copied
        );
        let kept = data.join("backup/1.36.5/windows.json");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "first");

        std::fs::write(data.join("windows.json"), "second").unwrap();
        assert_eq!(
            keep(&data, Path::new("windows.json")).unwrap(),
            Kept::Already
        );
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "first");
    }

    #[cfg(unix)]
    #[test]
    fn a_kept_file_keeps_its_mode() {
        use std::os::unix::fs::PermissionsExt as _;

        let (_tmp, data) = data();
        let accounts = data.join("accounts.json");
        std::fs::write(&accounts, "{\"token\":\"secret\"}").unwrap();
        std::fs::set_permissions(&accounts, std::fs::Permissions::from_mode(0o600)).unwrap();

        keep_settings(&data).unwrap();
        let kept = std::fs::metadata(data.join("backup/1.36.5/accounts.json")).unwrap();
        assert_eq!(kept.permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn only_the_settings_files_there_are_kept() {
        let (_tmp, data) = data();
        std::fs::write(data.join("settings.json"), "{}").unwrap();
        std::fs::write(data.join("session.json"), "{}").unwrap();

        keep_settings(&data).unwrap();

        let mut kept: Vec<String> = std::fs::read_dir(data.join(V1))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        kept.sort();
        assert_eq!(kept, ["session.json", "settings.json"]);
    }

    #[test]
    fn a_taken_file_moves_and_never_replaces_a_kept_one() {
        let (_tmp, data) = data();
        let workspaces = data.join("workspaces");
        std::fs::create_dir_all(&workspaces).unwrap();

        std::fs::write(workspaces.join("Lacework.json"), "first").unwrap();
        let first = take(&data, Path::new("workspaces/Lacework.json")).unwrap();
        assert_eq!(first, data.join("backup/1.36.5/workspaces/Lacework.json"));
        assert!(!workspaces.join("Lacework.json").exists());

        std::fs::write(workspaces.join("Lacework.json"), "second").unwrap();
        let second = take(&data, Path::new("workspaces/Lacework.json")).unwrap();
        assert_eq!(
            second,
            data.join("backup/1.36.5/workspaces/Lacework (2).json")
        );
        assert_eq!(std::fs::read_to_string(first).unwrap(), "first");
        assert_eq!(std::fs::read_to_string(second).unwrap(), "second");
    }

    #[test]
    fn a_set_aside_takes_the_next_free_number() {
        let (_tmp, data) = data();
        std::fs::write(data.join("settings.json"), "first").unwrap();
        keep_settings(&data).unwrap();
        std::fs::create_dir_all(data.join("backup/1.36.5 (2)")).unwrap();

        let aside = set_aside(&data).unwrap();

        assert_eq!(aside, data.join("backup/1.36.5 (3)"));
        assert_eq!(
            std::fs::read_to_string(aside.join("settings.json")).unwrap(),
            "first"
        );
        assert!(!data.join(V1).exists());
    }

    #[test]
    fn only_a_copy_that_disagrees_differs() {
        let (_tmp, data) = data();
        std::fs::write(data.join("settings.json"), "first").unwrap();
        std::fs::write(data.join("session.json"), "first").unwrap();
        assert!(
            !differs(&data, Path::new("settings.json")).unwrap(),
            "no backup yet"
        );

        keep(&data, Path::new("settings.json")).unwrap();
        assert!(!differs(&data, Path::new("settings.json")).unwrap());
        assert!(
            !differs(&data, Path::new("session.json")).unwrap(),
            "not kept yet"
        );

        std::fs::write(data.join("settings.json"), "second").unwrap();
        assert!(differs(&data, Path::new("settings.json")).unwrap());

        std::fs::remove_file(data.join("settings.json")).unwrap();
        assert!(
            differs(&data, Path::new("settings.json")).unwrap(),
            "gone since"
        );
    }

    #[test]
    fn a_log_on_one_side_of_the_kept_library_differs() {
        let (_tmp, data) = data();
        std::fs::write(data.join(LIBRARY), "pages").unwrap();
        keep_library(&data).unwrap();
        assert!(!library_differs(&data).unwrap());

        std::fs::write(data.join(LIBRARY_LOG), "frames").unwrap();
        assert!(library_differs(&data).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_a_backup_folder_is_never_followed() {
        for name in ["backup", "backup/1.36.5"] {
            let (tmp, data) = data();
            let elsewhere = tmp.path().join("elsewhere");
            std::fs::create_dir_all(&elsewhere).unwrap();
            std::fs::create_dir_all(data.join("backup")).unwrap();
            std::fs::remove_dir(data.join(name)).ok();
            std::os::unix::fs::symlink(&elsewhere, data.join(name)).unwrap();
            std::fs::write(data.join("accounts.json"), "secret").unwrap();

            assert!(keep_settings(&data).is_err(), "{name}");
            assert!(take(&data, Path::new("accounts.json")).is_err(), "{name}");
            assert!(
                differs(&data, Path::new("accounts.json")).is_err(),
                "{name}"
            );
            assert!(set_aside(&data).is_err(), "{name}");
            assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0, "{name}");
            assert!(data.join(name).symlink_metadata().unwrap().is_symlink());
            assert_eq!(
                std::fs::read_to_string(data.join("accounts.json")).unwrap(),
                "secret"
            );
        }
    }

    #[test]
    fn a_file_at_a_backup_folder_stops_it() {
        for name in ["backup", "backup/1.36.5"] {
            let (_tmp, data) = data();
            std::fs::create_dir_all(data.join("backup")).unwrap();
            std::fs::remove_dir(data.join(name)).ok();
            std::fs::write(data.join(name), "in the way").unwrap();
            std::fs::write(data.join("settings.json"), "{}").unwrap();

            assert!(keep_settings(&data).is_err(), "{name}");
            assert_eq!(
                std::fs::read_to_string(data.join(name)).unwrap(),
                "in the way"
            );
            assert!(data.join("settings.json").is_file());
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_link_at_a_backup_name_is_replaced_and_never_written_through() {
        let (tmp, data) = data();
        let target = tmp.path().join("not-yet");
        std::fs::create_dir_all(data.join(V1)).unwrap();
        std::os::unix::fs::symlink(&target, data.join("backup/1.36.5/settings.json")).unwrap();
        std::fs::write(data.join("settings.json"), "original").unwrap();

        assert_eq!(
            keep(&data, Path::new("settings.json")).unwrap(),
            Kept::Copied
        );

        let kept = data.join("backup/1.36.5/settings.json");
        assert!(!target.exists(), "the link's target is never created");
        assert!(!kept.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "original");
    }

    /// Root in a user namespace writes through any mode, so there the check has nothing to show.
    #[cfg(unix)]
    #[test]
    fn an_unwritable_backup_folder_stops_it_and_keeps_the_original() {
        use std::os::unix::fs::PermissionsExt as _;

        let (_tmp, data) = data();
        let v1 = data.join(V1);
        std::fs::create_dir_all(&v1).unwrap();
        std::fs::set_permissions(&v1, std::fs::Permissions::from_mode(0o500)).unwrap();
        if std::fs::write(v1.join(".probe"), "").is_ok() {
            std::fs::set_permissions(&v1, std::fs::Permissions::from_mode(0o700)).unwrap();
            return;
        }

        std::fs::write(data.join("settings.json"), "{}").unwrap();
        let workspaces = data.join("workspaces");
        std::fs::create_dir_all(&workspaces).unwrap();
        std::fs::write(workspaces.join("Old.json"), "{}").unwrap();

        assert!(keep_settings(&data).is_err());
        assert!(take(&data, Path::new("workspaces/Old.json")).is_err());
        assert!(workspaces.join("Old.json").is_file());
        std::fs::set_permissions(&v1, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    #[test]
    fn a_release_set_is_named_only_by_a_plain_version() {
        assert_eq!(release_set("2.1.0"), Some(PathBuf::from("backup/2.1.0")));
        assert_eq!(
            release_set("2.2.0-rc.1"),
            Some(PathBuf::from("backup/2.2.0-rc.1"))
        );

        for crafted in [
            "",
            "..",
            "../2.1.0",
            "2.1.0/..",
            "2.1.0\\up",
            ".2",
            "v2.1.0",
            "2.1.0 (2)",
            crate::release::LAST_V1,
        ] {
            assert_eq!(release_set(crafted), None, "{crafted}");
        }
    }

    #[test]
    fn a_release_is_kept_once_and_a_changed_one_gets_a_fresh_set() {
        let (_tmp, data) = data();
        std::fs::write(data.join("settings.json"), "{}").unwrap();
        std::fs::write(data.join("accounts.json"), "keys").unwrap();
        std::fs::write(data.join(stamp::FILE), "stamp").unwrap();
        std::fs::write(data.join(LIBRARY), "library").unwrap();
        std::fs::write(data.join(LIBRARY_LOG), "log").unwrap();

        let set = release_set("2.1.0").unwrap();
        keep_release(&data, &set).unwrap();

        let kept = data.join(&set);
        for (name, text) in [
            ("settings.json", "{}"),
            ("accounts.json", "keys"),
            (stamp::FILE, "stamp"),
            (LIBRARY, "library"),
            (LIBRARY_LOG, "log"),
        ] {
            assert_eq!(std::fs::read_to_string(kept.join(name)).unwrap(), text);
        }
        assert!(!data.join(V1).exists());

        // The same files again are the same set.
        keep_release(&data, &set).unwrap();
        assert!(!data.join("backup/2.1.0 (2)").exists());

        // That release came back and changed the library: its first set moves aside.
        std::fs::write(data.join(LIBRARY), "library, later").unwrap();
        std::fs::remove_file(data.join(LIBRARY_LOG)).unwrap();
        keep_release(&data, &set).unwrap();

        let aside = data.join("backup/2.1.0 (2)");
        assert_eq!(
            std::fs::read_to_string(aside.join(LIBRARY)).unwrap(),
            "library"
        );
        assert_eq!(
            std::fs::read_to_string(kept.join(LIBRARY)).unwrap(),
            "library, later"
        );
        assert!(!kept.join(LIBRARY_LOG).exists());
        assert_eq!(
            std::fs::read_to_string(kept.join("accounts.json")).unwrap(),
            "keys"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_a_release_set_stops_the_copy() {
        let (tmp, data) = data();
        std::fs::write(data.join("accounts.json"), "keys").unwrap();
        std::fs::write(data.join(LIBRARY), "library").unwrap();

        let elsewhere = tmp.path().join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::create_dir_all(data.join("backup")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, data.join("backup/2.1.0")).unwrap();

        let set = release_set("2.1.0").unwrap();
        assert!(keep_release(&data, &set).is_err());
        assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    }
}
