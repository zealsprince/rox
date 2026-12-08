//! The 1.36.4 originals rox 2 changes, kept once under `backup/v1` at the paths they had in the
//! data folder. Copying that folder back over the data folder puts 1.36.4's files back.
//!
//! Every folder on the way is made here as a real folder, never followed: a link planted at
//! `backup` or `backup/v1` would otherwise send the copy, credentials included, wherever it
//! points. Anything that isn't a plain folder at one of those names stops the backup, and the
//! callers then leave the original alone.

use std::io;
use std::path::{Path, PathBuf};

pub const V1: &str = "backup/v1";

/// The settings files as 1.36.4 splits them, copied before rox 2's first write to any of them.
pub const SETTINGS: [&str; 6] = [
    "settings.json",
    "workspace.json",
    "windows.json",
    "session.json",
    "accounts.json",
    "presets.json",
];

#[derive(Debug, PartialEq, Eq)]
pub enum Kept {
    Copied,

    /// A copy was already there. It's the older one, so it stays.
    Already,
}

/// Makes `backup/v1/<rel_dir>` under `data` one folder at a time and hands back its path.
pub fn ready(data: &Path, rel_dir: &Path) -> io::Result<PathBuf> {
    let mut at = data.to_path_buf();

    for part in Path::new(V1).join(rel_dir).components() {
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
    let (dir, name) = split(rel)?;
    let to = ready(data, dir)?.join(name);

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
/// takes `<stem> (2).<ext>` and up instead, the way saved workspaces dodge a taken name.
pub fn take(data: &Path, rel: &Path) -> io::Result<PathBuf> {
    let (dir, name) = split(rel)?;
    let dir = ready(data, dir)?;

    let name = Path::new(name);
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let ext = name
        .extension()
        .map(|ext| format!(".{}", ext.to_string_lossy()));
    let ext = ext.unwrap_or_default();

    let to = (1..)
        .map(|n| match n {
            1 => dir.join(name),
            n => dir.join(format!("{stem} ({n}){ext}")),
        })
        .find(|candidate| std::fs::symlink_metadata(candidate).is_err())
        .expect("an unbounded range always finds a free name");

    std::fs::rename(data.join(rel), &to)?;

    Ok(to)
}

/// The settings files there are, each copied once.
pub fn keep_settings(data: &Path) -> io::Result<()> {
    for name in SETTINGS {
        let from = data.join(name);
        if std::fs::symlink_metadata(&from).is_err() {
            continue;
        }

        keep(data, Path::new(name))?;
    }

    Ok(())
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
        io::copy(&mut input, &mut out)?;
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
    fn a_kept_file_lands_at_its_own_path_once() {
        let (_tmp, data) = data();
        std::fs::write(data.join("windows.json"), "first").unwrap();

        assert_eq!(
            keep(&data, Path::new("windows.json")).unwrap(),
            Kept::Copied
        );
        let kept = data.join("backup/v1/windows.json");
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
        let kept = std::fs::metadata(data.join("backup/v1/accounts.json")).unwrap();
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
        assert_eq!(first, data.join("backup/v1/workspaces/Lacework.json"));
        assert!(!workspaces.join("Lacework.json").exists());

        std::fs::write(workspaces.join("Lacework.json"), "second").unwrap();
        let second = take(&data, Path::new("workspaces/Lacework.json")).unwrap();
        assert_eq!(second, data.join("backup/v1/workspaces/Lacework (2).json"));
        assert_eq!(std::fs::read_to_string(first).unwrap(), "first");
        assert_eq!(std::fs::read_to_string(second).unwrap(), "second");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_at_a_backup_folder_is_never_followed() {
        for name in ["backup", "backup/v1"] {
            let (tmp, data) = data();
            let elsewhere = tmp.path().join("elsewhere");
            std::fs::create_dir_all(&elsewhere).unwrap();
            std::fs::create_dir_all(data.join("backup")).unwrap();
            std::fs::remove_dir(data.join(name)).ok();
            std::os::unix::fs::symlink(&elsewhere, data.join(name)).unwrap();
            std::fs::write(data.join("accounts.json"), "secret").unwrap();

            assert!(keep_settings(&data).is_err(), "{name}");
            assert!(take(&data, Path::new("accounts.json")).is_err(), "{name}");
            assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0, "{name}");
            assert_eq!(
                std::fs::read_to_string(data.join("accounts.json")).unwrap(),
                "secret"
            );
        }
    }

    #[test]
    fn a_file_at_a_backup_folder_stops_it() {
        for name in ["backup", "backup/v1"] {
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
        std::os::unix::fs::symlink(&target, data.join("backup/v1/settings.json")).unwrap();
        std::fs::write(data.join("settings.json"), "original").unwrap();

        assert_eq!(
            keep(&data, Path::new("settings.json")).unwrap(),
            Kept::Copied
        );

        let kept = data.join("backup/v1/settings.json");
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
}
