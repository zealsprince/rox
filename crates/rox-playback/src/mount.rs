//! Whether a path sits on a network mount, for the Auto read-ahead setting. Reads the system's
//! mount table rather than asking the path's filesystem: a statfs on a stalled network mount is
//! itself a round trip to the server. Paths are matched as given, never resolved, for the same
//! reason, so a symlink into a network mount reads as local. Anything unknown reads as local.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Local,
    Network,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mount {
    pub point: PathBuf,
    pub kind: Kind,
}

/// The mount a path is under: the longest mount point that's a prefix of it.
pub fn kind_of(mounts: &[Mount], path: &Path) -> Kind {
    mounts
        .iter()
        .filter(|m| path.starts_with(&m.point))
        .max_by_key(|m| m.point.components().count())
        .map_or(Kind::Local, |m| m.kind)
}

pub fn is_network(path: &Path) -> bool {
    platform::kind(path) == Kind::Network
}

/// Linux names a FUSE mount `fuse.<daemon>`. Only daemons that reach another machine count:
/// a FUSE mount over local disks (a pooling or encrypting layer) reads as local.
pub fn linux_kind(fstype: &str) -> Kind {
    const NETWORK: &[&str] = &[
        "nfs",
        "nfs4",
        "cifs",
        "smb3",
        "smbfs",
        "ncpfs",
        "afs",
        "ceph",
        "glusterfs",
        "9p",
        "davfs",
        "coda",
        "lustre",
        "beegfs",
        "gpfs",
        "orangefs",
    ];
    const NETWORK_FUSE: &[&str] = &[
        "sshfs",
        "rclone",
        "s3fs",
        "gcsfuse",
        "curlftpfs",
        "gvfsd-fuse",
        "smbnetfs",
        "davfs2",
        "goofys",
        "juicefs",
        "glusterfs",
        "ceph-fuse",
        "cephfs",
        "afpfs",
        "ftpfs",
        "wdfs",
    ];

    if NETWORK.contains(&fstype) {
        return Kind::Network;
    }

    match fstype.strip_prefix("fuse.") {
        Some(daemon) if NETWORK_FUSE.contains(&daemon) => Kind::Network,
        _ => Kind::Local,
    }
}

/// One line of `/proc/self/mountinfo`: the mount point is the fifth field, the filesystem type
/// the first after the lone `-`.
pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split(' ');
            let point = fields.nth(4)?;
            let fstype = fields.skip_while(|f| *f != "-").nth(1)?;

            Some(Mount {
                point: PathBuf::from(unescape_octal(point)),
                kind: linux_kind(fstype),
            })
        })
        .collect()
}

/// The kernel writes a space, tab, newline or backslash in a mount point as `\` and three octal
/// digits.
fn unescape_octal(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        let octal = bytes
            .get(i + 1..i + 4)
            .filter(|d| bytes[i] == b'\\' && d.iter().all(|b| (b'0'..=b'7').contains(b)));

        match octal {
            Some(digits) => {
                let value = digits.iter().fold(0u32, |n, d| n * 8 + u32::from(d - b'0'));
                out.push(value as u8);
                i += 4;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }

    String::from_utf8_lossy(&out).into_owned()
}

/// macOS marks a mount on this machine's own disks `MNT_LOCAL`. The type names catch a network
/// mount that sets the flag anyway.
pub fn macos_kind(fstypename: &str, local_flag: bool) -> Kind {
    const NETWORK: &[&str] = &["smbfs", "nfs", "afpfs", "webdav", "cifs", "ftp"];

    match local_flag && !NETWORK.contains(&fstypename) {
        true => Kind::Local,
        false => Kind::Network,
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::fs::File;
    use std::io::{Read, Seek, SeekFrom};
    use std::os::fd::AsRawFd;
    use std::path::Path;
    use std::sync::Mutex;

    use super::{Kind, Mount, kind_of, parse_mountinfo};

    /// The table and the open file it came from. The kernel flags that file with a priority
    /// event when anything mounts or unmounts, so a lookup costs one poll until the table moves.
    struct Cache {
        file: File,
        mounts: Vec<Mount>,
    }

    static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

    impl Cache {
        fn open() -> Option<Cache> {
            let mut file = File::open("/proc/self/mountinfo").ok()?;
            let mounts = read(&mut file)?;

            Some(Cache { file, mounts })
        }

        fn moved(&self) -> bool {
            let mut poll = libc::pollfd {
                fd: self.file.as_raw_fd(),
                events: libc::POLLPRI,
                revents: 0,
            };

            // SAFETY: one pollfd, owned by this frame, with its count passed alongside.
            let ready = unsafe { libc::poll(&mut poll, 1, 0) };
            ready > 0 && poll.revents & (libc::POLLPRI | libc::POLLERR) != 0
        }
    }

    /// Reading the file to its end from the start is also what clears the kernel's event.
    fn read(file: &mut File) -> Option<Vec<Mount>> {
        let mut text = String::new();
        file.seek(SeekFrom::Start(0)).ok()?;
        file.read_to_string(&mut text).ok()?;

        Some(parse_mountinfo(&text))
    }

    pub fn kind(path: &Path) -> Kind {
        let Ok(mut cache) = CACHE.lock() else {
            return Kind::Local;
        };

        if cache.as_ref().is_some_and(Cache::moved) {
            let fresh = cache.as_mut().and_then(|c| read(&mut c.file));
            match fresh {
                Some(mounts) => cache.as_mut().unwrap().mounts = mounts,
                None => *cache = None,
            }
        }

        if cache.is_none() {
            *cache = Cache::open();
        }

        cache
            .as_ref()
            .map_or(Kind::Local, |c| kind_of(&c.mounts, path))
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::CStr;
    use std::path::{Path, PathBuf};

    use super::{Kind, Mount, kind_of, macos_kind};

    /// `MNT_NOWAIT` answers from what the kernel already holds, without asking any filesystem,
    /// so it stays cheap enough to call per open and always sees a mount made since.
    pub fn kind(path: &Path) -> Kind {
        let mut table: *mut libc::statfs = std::ptr::null_mut();

        // SAFETY: getmntinfo points `table` at its own buffer of `count` entries, valid until
        // the next call on this thread, and every read below stays inside it.
        let count = unsafe { libc::getmntinfo(&mut table, libc::MNT_NOWAIT) };
        if count <= 0 || table.is_null() {
            return Kind::Local;
        }

        // SAFETY: as above, `count` entries starting at `table`.
        let entries = unsafe { std::slice::from_raw_parts(table, count as usize) };
        let mounts: Vec<Mount> = entries
            .iter()
            .map(|entry| {
                // SAFETY: both fields are NUL-terminated C strings the kernel filled in.
                let point = unsafe { CStr::from_ptr(entry.f_mntonname.as_ptr()) };
                let fstype = unsafe { CStr::from_ptr(entry.f_fstypename.as_ptr()) };
                let local = entry.f_flags & libc::MNT_LOCAL as u32 != 0;

                Mount {
                    point: PathBuf::from(point.to_string_lossy().into_owned()),
                    kind: macos_kind(&fstype.to_string_lossy(), local),
                }
            })
            .collect();

        kind_of(&mounts, path)
    }
}

/// Unbuilt on the machine this was written on. Only `DRIVE_REMOTE` counts: what a FUSE layer
/// for Windows reports for its drives wasn't checked.
#[cfg(target_os = "windows")]
mod platform {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetVolumePathNameW};
    use windows::core::PCWSTR;

    use super::Kind;

    const DRIVE_REMOTE: u32 = 4;

    pub fn kind(path: &Path) -> Kind {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut root = [0u16; 1024];

        // SAFETY: `wide` is NUL-terminated and outlives the call; `root` is sized by its slice.
        if unsafe { GetVolumePathNameW(PCWSTR(wide.as_ptr()), &mut root) }.is_err() {
            return Kind::Local;
        }

        // SAFETY: GetVolumePathNameW left a NUL-terminated path in `root`.
        match unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } {
            DRIVE_REMOTE => Kind::Network,
            _ => Kind::Local,
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod platform {
    use std::path::Path;

    use super::Kind;

    pub fn kind(_path: &Path) -> Kind {
        Kind::Local
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUNTINFO: &str = "\
22 1 0:21 / / rw,relatime shared:1 - btrfs /dev/nvme0n1p2 rw,ssd
40 22 0:35 / /mnt/Media rw,relatime shared:20 - ext4 /dev/sda1 rw
41 22 0:36 / /mnt/Media/Remote rw,nosuid shared:21 - fuse.sshfs box:/srv/music rw,user_id=1000
42 22 0:37 / /mnt/nas rw shared:22 - nfs4 nas:/export rw,vers=4.2
43 22 0:38 / /mnt/My\\040Music rw shared:23 - cifs //nas/music rw
44 22 0:39 / /mnt/pool rw shared:24 - fuse.mergerfs pool rw
45 22 0:40 / /mnt/win rw shared:25 - fuseblk /dev/sdb1 rw
46 22 0:41 / /mnt/odd rw shared:26 opt:x - fuse.rclone remote: rw
";

    fn table() -> Vec<Mount> {
        parse_mountinfo(MOUNTINFO)
    }

    #[test]
    fn mountinfo_lines_parse_to_points_and_kinds() {
        let mounts = table();
        assert_eq!(mounts.len(), 8);
        assert_eq!(
            mounts[2],
            Mount {
                point: PathBuf::from("/mnt/Media/Remote"),
                kind: Kind::Network,
            }
        );
        assert_eq!(
            mounts[4].point,
            PathBuf::from("/mnt/My Music"),
            "octal escapes undone"
        );
        assert_eq!(
            mounts[7].kind,
            Kind::Network,
            "optional fields before the dash"
        );
    }

    #[test]
    fn a_path_takes_the_kind_of_its_deepest_mount() {
        let mounts = table();
        let kind = |p: &str| kind_of(&mounts, Path::new(p));

        assert_eq!(kind("/home/me/Music/a.flac"), Kind::Local);
        assert_eq!(kind("/mnt/Media/Albums/a.flac"), Kind::Local);
        assert_eq!(
            kind("/mnt/Media/Remote/a.flac"),
            Kind::Network,
            "nested under a local mount"
        );
        assert_eq!(
            kind("/mnt/Media/RemoteNot/a.flac"),
            Kind::Local,
            "whole components only"
        );
        assert_eq!(kind("/mnt/nas/a.flac"), Kind::Network);
        assert_eq!(kind("/mnt/My Music/a.flac"), Kind::Network);
        assert_eq!(
            kind("/mnt/pool/a.flac"),
            Kind::Local,
            "FUSE over local disks"
        );
        assert_eq!(kind("/mnt/win/a.flac"), Kind::Local);
        assert_eq!(
            kind_of(&[], Path::new("/a.flac")),
            Kind::Local,
            "no table reads local"
        );
    }

    #[test]
    fn linux_types_classify_and_the_unknown_reads_local() {
        for network in [
            "nfs",
            "nfs4",
            "cifs",
            "smb3",
            "9p",
            "fuse.sshfs",
            "fuse.rclone",
        ] {
            assert_eq!(linux_kind(network), Kind::Network, "{network}");
        }
        for local in [
            "ext4",
            "btrfs",
            "xfs",
            "tmpfs",
            "fuseblk",
            "fuse",
            "fuse.mergerfs",
            "zz",
        ] {
            assert_eq!(linux_kind(local), Kind::Local, "{local}");
        }
    }

    #[test]
    fn macos_trusts_the_local_flag_except_for_network_types() {
        assert_eq!(macos_kind("apfs", true), Kind::Local);
        assert_eq!(macos_kind("macfuse", false), Kind::Network);
        assert_eq!(macos_kind("smbfs", true), Kind::Network);
        assert_eq!(macos_kind("smbfs", false), Kind::Network);
        assert_eq!(macos_kind("unknownfs", true), Kind::Local);
    }

    #[test]
    fn a_garbled_line_is_skipped() {
        assert!(parse_mountinfo("not a mount line\n\n").is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_machine_reads_its_own_table() {
        let text = std::fs::read_to_string("/proc/self/mountinfo").unwrap();
        assert!(!parse_mountinfo(&text).is_empty());

        assert!(!is_network(Path::new("/")), "the root is a local disk here");
        assert!(!is_network(Path::new("/")), "and the cached lookup agrees");
    }
}
