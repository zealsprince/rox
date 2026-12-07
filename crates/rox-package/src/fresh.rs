//! A plain create follows a symlink planted at a staged name. Every staged write goes through here.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// `remove_file` takes a symlink itself, never its target; `create_new` refuses anything put back.
pub fn file(path: &Path) -> io::Result<File> {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    OpenOptions::new().write(true).create_new(true).open(path)
}

pub fn write(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    file(path)?.write_all(bytes.as_ref())
}

/// `write` for a file about to be renamed over another. Without the sync a crash can land the
/// rename before the bytes, leaving an empty file where the old one was.
pub fn write_synced(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let mut out = file(path)?;
    out.write_all(bytes.as_ref())?;
    out.sync_all()
}

pub fn copy(from: &Path, to: &Path) -> io::Result<u64> {
    copy_with(from, to, false)
}

/// `copy` for a file that will replace `from`, so it should look like it to everyone else. Owner,
/// group and extended attributes (ACLs, security labels and Finder tags live there) come along
/// where the system allows it. None of that fails the copy: a folder that can't hold them still
/// takes the file.
pub fn copy_replacing(from: &Path, to: &Path) -> io::Result<u64> {
    copy_with(from, to, true)
}

fn copy_with(from: &Path, to: &Path, replacing: bool) -> io::Result<u64> {
    let mut input = File::open(from)?;
    let meta = input.metadata()?;

    let mut out = file(to)?;
    let copied = io::copy(&mut input, &mut out)?;

    #[cfg(unix)]
    if replacing {
        carry(&input, &meta, &out, to);
    }
    #[cfg(not(unix))]
    let _ = replacing;

    // After the owner change, which can clear the set-id bits.
    out.set_permissions(meta.permissions())?;

    Ok(copied)
}

#[cfg(unix)]
fn carry(input: &File, meta: &std::fs::Metadata, out: &File, to: &Path) {
    use std::os::unix::fs::{MetadataExt, fchown};
    use xattr::FileExt;

    // Only root can give a file to someone else. Anyone can keep the group, if they're in it.
    if fchown(out, Some(meta.uid()), Some(meta.gid())).is_err() {
        let _ = fchown(out, None, Some(meta.gid()));
    }

    // A filesystem without extended attributes can't list any, and has none to lose.
    let Ok(names) = input.list_xattr() else {
        return;
    };
    for name in names {
        let carried = match input.get_xattr(&name) {
            Ok(Some(value)) => out.set_xattr(&name, &value),
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        };
        if let Err(e) = carried
            && first_refusal(meta.dev(), &name, e.kind())
        {
            log::warn!(
                "{}: couldn't carry {name:?} over: {e}. Other files on this filesystem that hit \
                 the same won't be logged again until rox restarts",
                to.display()
            );
        }
    }
}

/// A filesystem that turns one attribute down turns it down for every file, so a save across a
/// whole album would log the same line per track. Each filesystem, attribute and kind of failure
/// is logged once a session.
#[cfg(unix)]
fn first_refusal(dev: u64, name: &std::ffi::OsStr, kind: io::ErrorKind) -> bool {
    use std::sync::{Mutex, PoisonError};

    static SEEN: Mutex<Vec<(u64, std::ffi::OsString, io::ErrorKind)>> = Mutex::new(Vec::new());

    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if seen
        .iter()
        .any(|(d, n, k)| *d == dev && n == name && *k == kind)
    {
        return false;
    }

    seen.push((dev, name.to_os_string(), kind));
    true
}

/// `create_dir_all` would accept a link to a folder and the writes would land in its target.
pub fn dir(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path)?,
        Ok(_) => std::fs::remove_file(path)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    std::fs::create_dir(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[cfg(unix)]
    #[test]
    fn an_attribute_refusal_is_logged_once_per_filesystem_and_kind() {
        let name = std::ffi::OsStr::new("user.rox-test-once");

        assert!(first_refusal(1, name, io::ErrorKind::Unsupported));
        assert!(!first_refusal(1, name, io::ErrorKind::Unsupported));
        assert!(first_refusal(1, name, io::ErrorKind::PermissionDenied));
        assert!(first_refusal(2, name, io::ErrorKind::Unsupported));
        assert!(first_refusal(
            1,
            std::ffi::OsStr::new("user.rox-test-other"),
            io::ErrorKind::Unsupported
        ));
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!("rox-fresh-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();

            Scratch(dir)
        }

        fn path(&self, rel: &str) -> PathBuf {
            self.0.join(rel)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_new_name_gets_the_bytes() {
        let scratch = Scratch::new("new");
        let tmp = scratch.path("a.tmp");

        write(&tmp, b"fresh").unwrap();
        assert_eq!(std::fs::read(&tmp).unwrap(), b"fresh");
    }

    #[test]
    fn a_stale_file_at_the_name_is_replaced() {
        let scratch = Scratch::new("stale");
        let tmp = scratch.path("a.tmp");
        std::fs::write(&tmp, b"left over from a crash, and longer").unwrap();

        write(&tmp, b"fresh").unwrap();
        assert_eq!(std::fs::read(&tmp).unwrap(), b"fresh");
    }

    #[cfg(unix)]
    #[test]
    fn a_planted_symlink_is_replaced_not_followed() {
        let scratch = Scratch::new("link");
        let target = scratch.path("target");
        std::fs::write(&target, b"not yours").unwrap();
        let tmp = scratch.path("a.tmp");
        std::os::unix::fs::symlink(&target, &tmp).unwrap();

        write(&tmp, b"fresh").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"not yours");
        assert!(!tmp.symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&tmp).unwrap(), b"fresh");
    }

    #[cfg(unix)]
    #[test]
    fn a_copy_through_a_planted_symlink_leaves_its_target_alone() {
        let scratch = Scratch::new("copy");
        let source = scratch.path("source");
        std::fs::write(&source, b"copied").unwrap();
        let target = scratch.path("target");
        std::fs::write(&target, b"not yours").unwrap();
        let tmp = scratch.path("a.tmp");
        std::os::unix::fs::symlink(&target, &tmp).unwrap();

        assert_eq!(copy(&source, &tmp).unwrap(), 6);
        assert_eq!(std::fs::read(&target).unwrap(), b"not yours");
        assert_eq!(std::fs::read(&tmp).unwrap(), b"copied");
    }

    #[test]
    fn a_folder_at_a_file_name_is_refused() {
        let scratch = Scratch::new("folder");
        let tmp = scratch.path("a.tmp");
        std::fs::create_dir(&tmp).unwrap();

        assert!(file(&tmp).is_err());
        assert!(tmp.is_dir(), "and it's left where it was");
    }

    #[cfg(unix)]
    #[test]
    fn a_planted_folder_link_is_replaced_by_a_real_folder() {
        let scratch = Scratch::new("dirlink");
        let target = scratch.path("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("keep"), b"not yours").unwrap();
        let staging = scratch.path("a.files");
        std::os::unix::fs::symlink(&target, &staging).unwrap();

        dir(&staging).unwrap();
        let meta = staging.symlink_metadata().unwrap();
        assert!(meta.is_dir() && !meta.file_type().is_symlink());
        assert_eq!(std::fs::read(target.join("keep")).unwrap(), b"not yours");
        assert_eq!(std::fs::read_dir(&staging).unwrap().count(), 0);
    }

    #[test]
    fn a_stale_folder_is_emptied_and_a_stale_file_replaced() {
        let scratch = Scratch::new("staledir");
        let staging = scratch.path("a.files");
        std::fs::create_dir(&staging).unwrap();
        std::fs::write(staging.join("old"), b"old").unwrap();

        dir(&staging).unwrap();
        assert_eq!(std::fs::read_dir(&staging).unwrap().count(), 0);

        let plain = scratch.path("b.files");
        std::fs::write(&plain, b"a file where a folder goes").unwrap();
        dir(&plain).unwrap();
        assert!(plain.is_dir());
    }
}
