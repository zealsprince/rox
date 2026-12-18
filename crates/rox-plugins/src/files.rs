//! Files rox hands a package from the folders its card names. On Windows the package's container
//! can't open them, since rox writes no permission on the user's folders, so rox opens each file
//! itself and hands over a read-only handle. Elsewhere the sandbox lets the package open them, so
//! the answer is the path. Either way a request is held to the same folders, so a package sees the
//! same refusals on every system.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{Value, json};

/// The wire name a host lists in `features` when it answers these.
pub const FEATURE: &str = "files";

pub const LIST_DEFAULT: usize = 200;
pub const LIST_MAX: usize = 1000;

/// Requests a package may have waiting at once; a slow network drive holds only these.
pub const IN_FLIGHT: usize = 4;

/// Handles handed over and not yet closed, on Windows.
pub const OPEN_MAX: usize = 64;

/// The one answer for a path outside the folders, a missing one, and anything that isn't a
/// plain file or folder: none of them tells the package what exists past its folders.
pub const REFUSED: &str = "not a file or folder rox hands over";

#[derive(Clone, Debug, PartialEq)]
pub struct Root {
    /// What the card calls it: `library`, `music`, `config:<key>`.
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, PartialEq)]
pub enum Ask {
    Roots,
    List {
        path: String,
        after: Option<String>,
        limit: usize,
    },
    Open {
        path: String,
    },
    Close {
        handle: u64,
    },
}

pub fn is_ask(method: &str) -> bool {
    method.starts_with("files.")
}

pub fn parse(method: &str, params: &Value) -> Result<Ask, String> {
    let text = |key: &str| -> Result<String, String> {
        params[key]
            .as_str()
            .filter(|text| !text.is_empty() && text.len() <= 4096)
            .map(str::to_string)
            .ok_or_else(|| format!("{method} needs \"{key}\", a path"))
    };

    match method {
        "files.roots" => Ok(Ask::Roots),

        "files.list" => {
            let limit = match &params["limit"] {
                Value::Null => LIST_DEFAULT,
                value => value
                    .as_u64()
                    .filter(|n| (1..=LIST_MAX as u64).contains(n))
                    .ok_or_else(|| format!("files.list takes a limit from 1 to {LIST_MAX}"))?
                    as usize,
            };
            let after = match &params["after"] {
                Value::Null => None,
                Value::String(name) => Some(name.clone()),
                _ => return Err("files.list takes \"after\" as a name".into()),
            };
            Ok(Ask::List {
                path: text("path")?,
                after,
                limit,
            })
        }

        "files.open" => Ok(Ask::Open {
            path: text("path")?,
        }),

        "files.close" => params["handle"]
            .as_u64()
            .map(|handle| Ask::Close { handle })
            .ok_or_else(|| "files.close needs \"handle\", a number".into()),

        _ => Err(format!("rox doesn't answer {method}")),
    }
}

struct Resolved {
    roots: Vec<Root>,
    /// A granted root as the card or the user spelled it, where that isn't its real path: a
    /// folder under `/tmp` on macOS, or one reached through a link.
    written: Vec<PathBuf>,
    data: Option<PathBuf>,
}

/// One package's folders, and what it holds of them.
pub struct Handover {
    named: Vec<Root>,
    home: Option<PathBuf>,
    /// rox's data folder, never handed over, wherever a root reaches.
    data: Option<PathBuf>,
    /// Resolved at the first request, on its thread: a folder on a slow drive holds up only that.
    resolved: OnceLock<Resolved>,
    in_flight: AtomicUsize,
    handed: Mutex<HashSet<u64>>,
}

impl Handover {
    /// The folders as the card names them, the user's home and rox's data folder. A
    /// `config:<key>` root's path is what the user wrote in that field.
    pub fn new(named: Vec<Root>, home: Option<PathBuf>, data: Option<PathBuf>) -> Handover {
        Handover {
            named,
            home,
            data,
            resolved: OnceLock::new(),
            in_flight: AtomicUsize::new(0),
            handed: Mutex::new(HashSet::new()),
        }
    }

    /// Each root held to the grant rule a read ask is: never the home or above it, never near
    /// rox's data. One that doesn't hold is left out.
    pub fn roots(&self) -> &[Root] {
        &self.resolve().roots
    }

    fn resolve(&self) -> &Resolved {
        self.resolved.get_or_init(|| {
            let home = self.home.as_deref().and_then(canonical);
            let data = self.data.as_deref().and_then(canonical);

            let granted: Vec<(Root, PathBuf)> = self
                .named
                .iter()
                .filter_map(|root| {
                    let granted = match root.name.starts_with("config:") {
                        true => crate::sandbox::chosen_folder(
                            &root.path.to_string_lossy(),
                            home.as_deref(),
                            data.as_deref(),
                        )
                        .ok(),
                        false => {
                            crate::sandbox::grantable(&root.path, home.as_deref(), data.as_deref())
                        }
                    }?;
                    let resolved = Root {
                        name: root.name.clone(),
                        path: canonical(&granted)?,
                    };
                    Some((resolved, root.path.clone()))
                })
                .collect();

            let written = granted
                .iter()
                .filter(|(root, written)| segments(written) != segments(&root.path))
                .map(|(_, written)| written.clone())
                .collect();
            let roots = granted.into_iter().map(|(root, _)| root).collect();

            Resolved {
                roots,
                written,
                data,
            }
        })
    }

    /// Taken before the work goes to a thread of its own, and held until it answers.
    pub fn begin(self: &Arc<Self>) -> Option<Slot> {
        let taken = self.in_flight.fetch_add(1, Ordering::AcqRel);
        if taken >= IN_FLIGHT {
            self.in_flight.fetch_sub(1, Ordering::AcqRel);
            return None;
        }

        Some(Slot(Arc::clone(self)))
    }

    /// `pid` is the package's own process, which a handle is handed into on Windows.
    pub fn answer(&self, ask: &Ask, pid: u32) -> Result<Value, String> {
        match ask {
            Ask::Roots => Ok(json!({
                "folders": self.roots().iter().map(|root| json!({
                    "name": root.name,
                    "path": shown(&root.path),
                })).collect::<Vec<_>>(),
            })),

            Ask::List { path, after, limit } => self.list(path, after.as_deref(), *limit),

            Ask::Open { path } => self.open(path, pid),

            Ask::Close { handle } => self.close(*handle),
        }
    }

    /// The path as written, held to the roots before anything looks at the disk. A path that
    /// names another machine would otherwise have rox connect there, sending the path and
    /// perhaps the user's credentials.
    fn asked(&self, path: &str) -> Result<PathBuf, String> {
        let path = plain_request(path)?;
        let asked = segments(&path);
        // A package may ask in the spelling its setting holds, so that one counts too. What it
        // resolves to is held to the roots again before anything is read or answered.
        let resolved = self.resolve();
        let spellings = resolved
            .roots
            .iter()
            .map(|root| &root.path)
            .chain(&resolved.written);
        let under = spellings.into_iter().any(|root| {
            let root = segments(root);
            asked.len() >= root.len() && asked[..root.len()] == root[..]
        });

        match under {
            true => Ok(path),
            false => Err(REFUSED.into()),
        }
    }

    /// The resolved path, when it's inside a root and outside rox's data folder.
    fn inside(&self, path: &Path) -> Option<PathBuf> {
        let Resolved { roots, data, .. } = self.resolve();
        let resolved = canonical(path)?;
        let within = roots.iter().any(|root| resolved.starts_with(&root.path));
        let data = data
            .as_ref()
            .is_some_and(|never| resolved.starts_with(never));

        (within && !data).then_some(resolved)
    }

    fn list(&self, path: &str, after: Option<&str>, limit: usize) -> Result<Value, String> {
        let path = self.asked(path)?;
        let dir = self
            .inside(&path)
            .filter(|dir| dir.is_dir())
            .ok_or(REFUSED)?;
        let read = std::fs::read_dir(&dir).map_err(|_| REFUSED)?;

        let mut names: Vec<String> = read
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| after.is_none_or(|after| name.as_str() > after))
            .collect();
        names.sort();

        let mut entries = Vec::new();
        let mut next = None;
        for name in names {
            if entries.len() == limit {
                next = entries
                    .last()
                    .and_then(|entry: &Value| entry["name"].as_str().map(str::to_string));
                break;
            }

            // A link that leads out of the folders is left out, as if it weren't there.
            let Some(at) = self.inside(&dir.join(&name)) else {
                continue;
            };
            let Ok(meta) = std::fs::metadata(&at) else {
                continue;
            };
            let entry = match (meta.is_file(), meta.is_dir()) {
                (true, _) => json!({ "name": name, "kind": "file", "size": meta.len() }),
                (_, true) => json!({ "name": name, "kind": "folder" }),
                _ => continue,
            };
            entries.push(entry);
        }

        Ok(json!({ "path": shown(&dir), "entries": entries, "next": next }))
    }

    #[cfg(not(windows))]
    fn open(&self, path: &str, _pid: u32) -> Result<Value, String> {
        let path = self.asked(path)?;
        let file = self.inside(&path).ok_or(REFUSED)?;

        let opened = std::fs::File::open(&file).map_err(|_| REFUSED)?;
        let meta = opened.metadata().map_err(|_| REFUSED)?;
        if !meta.is_file() {
            return Err(REFUSED.into());
        }

        Ok(json!({ "how": "path", "path": shown(&file), "size": meta.len() }))
    }

    /// The handle is checked, not the string: what was opened is resolved again from the handle
    /// and held to the folders.
    #[cfg(windows)]
    fn open(&self, path: &str, pid: u32) -> Result<Value, String> {
        let path = self.asked(path)?;
        if self.handed.lock().map(|h| h.len()).unwrap_or(0) >= OPEN_MAX {
            return Err(format!(
                "{OPEN_MAX} files are open: close one with files.close first"
            ));
        }

        let opened = windows::open(&path).ok_or(REFUSED)?;
        let resolved = opened.path().ok_or(REFUSED)?;
        if self.inside(&resolved).as_deref() != Some(resolved.as_path()) {
            return Err(REFUSED.into());
        }

        let handle = opened.hand_to(pid)?;
        if let Ok(mut handed) = self.handed.lock() {
            handed.insert(handle);
        }

        Ok(json!({
            "how": "handle",
            "handle": handle,
            "path": shown(&resolved),
            "size": opened.size(),
        }))
    }

    /// The package closes the handle itself and says so. rox never closes a value in the
    /// package's process: by then it could name another handle of the package's own.
    fn close(&self, handle: u64) -> Result<Value, String> {
        if let Ok(mut handed) = self.handed.lock() {
            handed.remove(&handle);
        }

        Ok(Value::Null)
    }
}

pub struct Slot(Arc<Handover>);

impl Slot {
    pub fn handover(&self) -> &Handover {
        &self.0
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.in_flight.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Absolute, with no `.` or `..` in it, and nothing Windows reads as a device or a stream:
/// `\\.\`, `NUL`, or a colon past the drive's. `\\?\C:\` and `\\?\UNC\` name the same paths
/// as `C:\` and `\\`, as `canonicalize` hands them back.
fn plain_request(path: &str) -> Result<PathBuf, String> {
    let path = match path.strip_prefix(r"\\?\") {
        Some(rest) if cfg!(windows) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => rest.to_string(),
        },
        _ => path.to_string(),
    };

    let at = Path::new(&path);
    if !at.is_absolute() || path.contains('\0') {
        return Err(REFUSED.into());
    }

    if cfg!(windows) {
        let drive = path.as_bytes().get(1..3) == Some(b":\\");
        let share =
            path.starts_with(r"\\") && !path.starts_with(r"\\.\") && !path.starts_with(r"\\?\");
        let stream = path.get(2..).is_some_and(|rest| rest.contains(':'));
        if !(drive || share) || stream {
            return Err(REFUSED.into());
        }
    }

    // Windows drops a trailing dot or space from a name, so `a.` and `a ` are `a`, and `...`
    // has been read as `..`.
    let parts = path
        .split(SEPARATORS)
        .skip(if cfg!(windows) { 1 } else { 0 });
    let count = path.split(SEPARATORS).count();
    for (at, part) in parts.enumerate() {
        let last = at + 2 == count;
        let unc_head = cfg!(windows) && at == 0 && path.starts_with(r"\\");
        let bad = part == "."
            || part == ".."
            || (cfg!(windows)
                && ((part.is_empty() && !last && !unc_head)
                    || part.ends_with('.')
                    || part.ends_with(' ')
                    || device(part)));
        if bad {
            return Err(REFUSED.into());
        }
    }

    Ok(PathBuf::from(path))
}

const SEPARATORS: &[char] = if cfg!(windows) { &['\\', '/'] } else { &['/'] };

/// A name Windows opens as a device in any folder, with or without an extension.
fn device(part: &str) -> bool {
    let stem = part
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|n| {
            (n.len() == 1 && n.chars().all(|c| c.is_ascii_digit())) || matches!(n, "¹" | "²" | "³")
        })
    };

    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || numbered("COM")
        || numbered("LPT")
}

/// A path's names for comparing as text: `\\?\` forms written plainly, and on Windows
/// case folded, since its file systems match names that way.
fn segments(path: &Path) -> Vec<String> {
    let text = path.to_string_lossy();
    let text = match text.strip_prefix(r"\\?\") {
        Some(rest) if cfg!(windows) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => rest.to_string(),
        },
        _ => text.to_string(),
    };
    let text = match cfg!(windows) {
        true => text.replace('/', "\\").to_lowercase(),
        false => text,
    };

    let mut parts: Vec<String> = text.split(SEPARATORS).map(str::to_string).collect();
    while parts.len() > 1 && parts.last().is_some_and(String::is_empty) {
        parts.pop();
    }
    parts
}

fn canonical(path: &Path) -> Option<PathBuf> {
    let resolved = path.canonicalize().ok()?;

    #[cfg(windows)]
    let resolved = crate::sandbox::windows::plain(&resolved);

    Some(resolved)
}

fn shown(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(windows)]
mod windows {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::Foundation::{
        CloseHandle, DuplicateHandle, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TYPE_DISK, GetFileInformationByHandle, GetFileType,
        GetFinalPathNameByHandleW, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_DUP_HANDLE,
    };

    /// FILE_GENERIC_READ: no write, no delete, no change to its permissions.
    const READ: u32 = 0x0012_0089;

    pub struct Opened {
        handle: OwnedHandle,
        size: u64,
    }

    /// A plain file on a disk, or nothing.
    pub fn open(path: &Path) -> Option<Opened> {
        let name = crate::sandbox::windows::wide(path);

        // SAFETY: the name is NUL-terminated; the handle is owned below and the info struct is
        // written by the call.
        unsafe {
            let handle = CreateFileW(
                name.as_ptr(),
                READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return None;
            }
            let handle = OwnedHandle::from_raw_handle(handle.cast());
            let raw = handle.as_raw_handle() as HANDLE;

            if GetFileType(raw) != FILE_TYPE_DISK {
                return None;
            }

            let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            if GetFileInformationByHandle(raw, &mut info) == 0
                || info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0
            {
                return None;
            }

            Some(Opened {
                handle,
                size: (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow),
            })
        }
    }

    impl Opened {
        /// Where the handle really is, links and short names resolved.
        pub fn path(&self) -> Option<PathBuf> {
            let mut buf = vec![0u16; 1024];

            // SAFETY: the buffer and its length go together; the handle is open.
            let len = unsafe {
                GetFinalPathNameByHandleW(
                    self.handle.as_raw_handle() as HANDLE,
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                    0,
                )
            } as usize;
            if len == 0 || len >= buf.len() {
                return None;
            }

            let text = String::from_utf16(&buf[..len]).ok()?;
            Some(crate::sandbox::windows::plain(Path::new(&text)))
        }

        pub fn size(&self) -> u64 {
            self.size
        }

        /// Read-only and not inheritable, so it goes no further than the package's process.
        pub fn hand_to(&self, pid: u32) -> Result<u64, String> {
            // SAFETY: the process handle is closed below; the copy lands in the package.
            unsafe {
                let target = OpenProcess(PROCESS_DUP_HANDLE, 0, pid);
                if target.is_null() {
                    return Err(format!(
                        "couldn't hand it over: {}",
                        std::io::Error::last_os_error()
                    ));
                }

                let mut copy: HANDLE = std::ptr::null_mut();
                let done = DuplicateHandle(
                    GetCurrentProcess(),
                    self.handle.as_raw_handle() as HANDLE,
                    target,
                    &mut copy,
                    READ,
                    0,
                    0,
                );
                let error = std::io::Error::last_os_error();
                CloseHandle(target);

                if done == 0 {
                    return Err(format!("couldn't hand it over: {error}"));
                }
                Ok(copy as usize as u64)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scene {
        _dir: tempfile::TempDir,
        root: PathBuf,
        handover: Arc<Handover>,
    }

    fn scene() -> Scene {
        let dir = tempfile::tempdir().unwrap();
        let root = canonical(dir.path()).unwrap();
        let music = root.join("music");
        std::fs::create_dir_all(music.join("album")).unwrap();
        std::fs::write(music.join("album/one.lrc"), "[00:01]one").unwrap();
        std::fs::write(music.join("b.lrc"), "b").unwrap();
        std::fs::write(music.join("a.lrc"), "a").unwrap();
        std::fs::create_dir_all(root.join("beside")).unwrap();
        std::fs::write(root.join("beside/secret.txt"), "no").unwrap();
        std::fs::create_dir_all(root.join("rox-data")).unwrap();
        std::fs::write(root.join("rox-data/accounts.json"), "{}").unwrap();

        let handover = Arc::new(Handover::new(
            vec![Root {
                name: "music".into(),
                path: music,
            }],
            None,
            Some(root.join("rox-data")),
        ));

        Scene {
            _dir: dir,
            root,
            handover,
        }
    }

    fn list(scene: &Scene, rel: &str, after: Option<&str>, limit: usize) -> Result<Value, String> {
        let ask = Ask::List {
            path: scene.root.join(rel).to_string_lossy().into_owned(),
            after: after.map(str::to_string),
            limit,
        };
        scene.handover.answer(&ask, 0)
    }

    #[test]
    fn a_list_pages_by_name() {
        let scene = scene();

        let first = list(&scene, "music", None, 2).unwrap();
        let names: Vec<&str> = first["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["a.lrc", "album"]);
        assert_eq!(first["next"], "album");

        let rest = list(&scene, "music", Some("album"), 10).unwrap();
        let names: Vec<&str> = rest["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["b.lrc"]);
        assert_eq!(rest["next"], Value::Null);
    }

    #[test]
    fn outside_the_folders_and_missing_read_the_same() {
        let scene = scene();
        let open = |rel: &str| {
            let ask = Ask::Open {
                path: scene.root.join(rel).to_string_lossy().into_owned(),
            };
            scene.handover.answer(&ask, std::process::id())
        };

        assert!(open("music/album/one.lrc").is_ok());
        for rel in [
            "beside/secret.txt",
            "beside/missing.txt",
            "music/missing.lrc",
            "music/../beside/secret.txt",
            "music/album/../a.lrc",
            "music/./a.lrc",
            "rox-data/accounts.json",
            "music/album",
        ] {
            assert_eq!(open(rel), Err(REFUSED.to_string()), "{rel}");
        }
        assert_eq!(list(&scene, "beside", None, 10), Err(REFUSED.to_string()));
        assert_eq!(
            scene.handover.answer(
                &Ask::Open {
                    path: "music/a.lrc".into()
                },
                0
            ),
            Err(REFUSED.to_string()),
            "a relative path"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_root_reached_through_a_link_is_asked_in_either_spelling() {
        let scene = scene();
        let real = scene.handover.roots()[0].path.clone();
        let link = real.parent().unwrap().join("spelled");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let handover = Handover::new(
            vec![Root {
                name: "config:folder".into(),
                path: link.clone(),
            }],
            None,
            None,
        );

        for spelling in [&real, &link] {
            let asked = Ask::List {
                path: shown(spelling),
                after: None,
                limit: LIST_DEFAULT,
            };
            let answer = handover.answer(&asked, 0).unwrap();
            assert_eq!(answer["path"], shown(&real), "the real path is answered");
        }

        // A sibling whose name only starts like the link's isn't under it.
        let near = Ask::List {
            path: format!("{}-other", shown(&link)),
            after: None,
            limit: LIST_DEFAULT,
        };
        assert_eq!(handover.answer(&near, 0), Err(REFUSED.into()));

        // A doubled separator reads as one under either spelling, and a step is refused.
        for spelling in [&real, &link] {
            let asked = Ask::List {
                path: format!("{}//album", shown(spelling)),
                after: None,
                limit: LIST_DEFAULT,
            };
            let answer = handover.answer(&asked, 0).unwrap();
            assert_eq!(answer["path"], shown(&real.join("album")));
        }
        for odd in ["/../beside", "/./album", "/album/.."] {
            for spelling in [&real, &link] {
                let asked = Ask::List {
                    path: format!("{}{odd}", shown(spelling)),
                    after: None,
                    limit: LIST_DEFAULT,
                };
                assert_eq!(
                    handover.answer(&asked, 0),
                    Err(REFUSED.into()),
                    "{odd} under {spelling:?}"
                );
            }
        }

        // Pointed elsewhere after the first request, the link's spelling still matches as text
        // and what it resolves to has left the folder.
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(scene.root.join("beside"), &link).unwrap();
        for path in [shown(&link), shown(&link.join("secret.txt"))] {
            let list = Ask::List {
                path: path.clone(),
                after: None,
                limit: LIST_DEFAULT,
            };
            assert_eq!(handover.answer(&list, 0), Err(REFUSED.into()), "{path}");
            assert_eq!(
                handover.answer(&Ask::Open { path: path.clone() }, 0),
                Err(REFUSED.into()),
                "{path}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_root_is_asked_through_its_junction_its_drive_letter_and_its_share() {
        let scene = scene();
        let real = scene.handover.roots()[0].path.clone();
        let parent = real.parent().unwrap();
        let junction = parent.join("spelled");
        let run = |program: &str, args: &[&std::ffi::OsStr]| {
            let done = std::process::Command::new(program).args(args).output();
            assert!(done.as_ref().is_ok_and(|d| d.status.success()), "{done:?}");
        };
        run(
            "cmd",
            &[
                "/c".as_ref(),
                "mklink".as_ref(),
                "/J".as_ref(),
                junction.as_os_str(),
                real.as_os_str(),
            ],
        );

        let list = |path: String| Ask::List {
            path,
            after: None,
            limit: LIST_DEFAULT,
        };
        let granted = |path: &Path| {
            Handover::new(
                vec![Root {
                    name: "config:folder".into(),
                    path: path.to_path_buf(),
                }],
                None,
                None,
            )
        };

        let handover = granted(&junction);
        for spelling in [&real, &junction] {
            let answer = handover.answer(&list(shown(spelling)), 0).unwrap();
            assert_eq!(answer["path"], shown(&real));
        }

        // The share this computer offers of the same folder is a spelling nobody granted.
        let share = shown(&real).replacen(':', "$", 1);
        for path in [
            format!(r"\\localhost\{share}"),
            format!(r"\\127.0.0.1\{share}"),
            format!("{}-other", shown(&junction)),
            format!(r"{}\..\beside", shown(&junction)),
        ] {
            assert_eq!(
                handover.answer(&list(path.clone()), 0),
                Err(REFUSED.into()),
                "{path}"
            );
        }

        // Pointed elsewhere after the first request, what it resolves to has left the folder.
        std::fs::remove_dir(&junction).unwrap();
        run(
            "cmd",
            &[
                "/c".as_ref(),
                "mklink".as_ref(),
                "/J".as_ref(),
                junction.as_os_str(),
                scene.root.join("beside").as_os_str(),
            ],
        );
        assert_eq!(
            handover.answer(&list(shown(&junction)), 0),
            Err(REFUSED.into())
        );
        std::fs::remove_dir(&junction).unwrap();

        let letter = ('P'..='Y')
            .map(|c| format!("{c}:"))
            .find(|c| !Path::new(&format!(r"{c}\")).exists())
            .unwrap();
        run("subst", &[letter.as_ref(), real.as_os_str()]);
        let drive = PathBuf::from(format!(r"{letter}\"));
        let answer = granted(&drive).answer(&list(shown(&drive)), 0);
        run("subst", &[letter.as_ref(), "/D".as_ref()]);
        assert_eq!(answer.unwrap()["path"], shown(&real));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_folders_is_refused_and_unlisted() {
        let scene = scene();
        std::os::unix::fs::symlink(
            scene.root.join("beside/secret.txt"),
            scene.root.join("music/leak.lrc"),
        )
        .unwrap();

        let ask = Ask::Open {
            path: scene
                .root
                .join("music/leak.lrc")
                .to_string_lossy()
                .into_owned(),
        };
        assert_eq!(scene.handover.answer(&ask, 0), Err(REFUSED.to_string()));

        let listed = list(&scene, "music", None, 10).unwrap();
        assert!(!listed.to_string().contains("leak"), "{listed}");
    }

    /// rox never connects to a machine a package names: the path is held to the folders as text
    /// before anything opens it.
    #[cfg(windows)]
    #[test]
    fn a_share_outside_the_folders_is_refused_without_a_look() {
        let scene = scene();
        let far = std::env::var("ROX_FILES_FAR").unwrap_or(r"\\192.0.2.1\x\y.lrc".into());

        let started = std::time::Instant::now();
        for ask in [
            Ask::Open { path: far.clone() },
            Ask::List {
                path: far.clone(),
                after: None,
                limit: 10,
            },
        ] {
            assert_eq!(
                scene.handover.answer(&ask, std::process::id()),
                Err(REFUSED.to_string())
            );
        }

        let took = started.elapsed();
        assert!(
            took < std::time::Duration::from_secs(1),
            "it went looking: {took:?}"
        );
    }

    /// A library on a share still reads. Run by hand with ROX_FILES_SHARE naming a share that
    /// holds `music\a.lrc`.
    #[cfg(windows)]
    #[test]
    fn a_library_on_a_share_still_reads() {
        let Ok(share) = std::env::var("ROX_FILES_SHARE") else {
            return;
        };
        let music = PathBuf::from(&share).join("music");
        let handover = Arc::new(Handover::new(
            vec![Root {
                name: "library".into(),
                path: music.clone(),
            }],
            None,
            None,
        ));

        let file = music.join("a.lrc").to_string_lossy().into_owned();
        let opened = handover.answer(&Ask::Open { path: file }, std::process::id());
        assert!(opened.is_ok(), "{opened:?}");

        let listed = handover.answer(
            &Ask::List {
                path: music.to_string_lossy().into_owned(),
                after: None,
                limit: 10,
            },
            0,
        );
        assert!(listed.unwrap().to_string().contains("a.lrc"));

        let beside = format!(r"{share}\elsewhere.lrc");
        assert_eq!(
            handover.answer(&Ask::Open { path: beside }, 0),
            Err(REFUSED.to_string())
        );
    }

    #[test]
    fn requests_parse_and_are_capped() {
        let ask = parse("files.list", &json!({ "path": "/m", "limit": 5 })).unwrap();
        assert_eq!(
            ask,
            Ask::List {
                path: "/m".into(),
                after: None,
                limit: 5
            }
        );
        assert!(parse("files.list", &json!({ "path": "/m", "limit": 5000 })).is_err());
        assert!(parse("files.open", &json!({})).is_err());
        assert!(parse("files.delete", &json!({ "path": "/m" })).is_err());

        let scene = scene();
        let held: Vec<_> = (0..IN_FLIGHT).map(|_| scene.handover.begin()).collect();
        assert!(held.iter().all(Option::is_some));
        assert!(scene.handover.begin().is_none(), "one over the cap");
        drop(held);
        assert!(scene.handover.begin().is_some());
    }
}
