//! A playlist file expands to its tracks as an open, never an import: nothing lands in the library.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn audio_files_in_dir(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && crate::scanner::is_audio(p))
            .collect(),
        Err(_) => return Vec::new(),
    };
    files.sort();
    files
}

/// Where Windows would look for a path, read from its text alone.
#[derive(Debug, PartialEq, Eq)]
enum Place {
    Local,
    /// `server\share`, in lower case.
    Share(String),
    /// A device path, which can name a server in ways the text doesn't show.
    Device,
}

fn place(path: &str) -> Place {
    let path = path.replace('/', r"\").to_lowercase();

    if let Some(rest) = path.strip_prefix(r"\\?\") {
        return match rest.strip_prefix(r"unc\") {
            Some(rest) => share(rest),
            None if rest.as_bytes().get(1..3) == Some(br":\") => Place::Local,
            None => Place::Device,
        };
    }
    if path.starts_with(r"\\.\") || path.starts_with(r"\??\") {
        return Place::Device;
    }

    match path.strip_prefix(r"\\") {
        Some(rest) => share(rest),
        None => Place::Local,
    }
}

fn share(rest: &str) -> Place {
    let mut parts = rest.split('\\');

    match (parts.next(), parts.next()) {
        (Some(server), Some(share)) if !server.is_empty() && !share.is_empty() => {
            Place::Share(format!(r"{server}\{share}"))
        }
        _ => Place::Device,
    }
}

/// Says which folders hold the library. A function, since most launches never need the answer.
static LIBRARY: OnceLock<fn() -> Vec<PathBuf>> = OnceLock::new();

pub fn set_library(folders: fn() -> Vec<PathBuf>) {
    let _ = LIBRARY.set(folders);
}

/// Windows signs in to any server a path names, even to ask whether the file is there. So a
/// playlist only reaches the share it was opened from and those that hold the library.
fn within_reach(entry: &str, playlist: &str, library: impl Fn() -> Vec<PathBuf>) -> bool {
    match place(entry) {
        Place::Local => true,
        Place::Device => false,
        on_share => {
            on_share == place(playlist)
                || library()
                    .iter()
                    .any(|folder| on_share == place(&folder.to_string_lossy()))
        }
    }
}

fn audio_files_in_playlist(path: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };

    // Only Windows reads a path as a server's name.
    let library = || LIBRARY.get().map(|folders| folders()).unwrap_or_default();
    playlist_tracks(
        path,
        &text,
        cfg!(windows).then_some(&library),
        Path::is_file,
    )
}

/// `library` holds entries to [`within_reach`]. None lets them all through.
fn playlist_tracks(
    path: &Path,
    text: &str,
    library: Option<&dyn Fn() -> Vec<PathBuf>>,
    on_disk: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let playlist = path.to_string_lossy();
    let is_file = |file: &Path| {
        if library.is_some_and(|library| !within_reach(&file.to_string_lossy(), &playlist, library))
        {
            log::warn!("{playlist}: skipping an entry on another network share");
            return false;
        }

        on_disk(file)
    };

    let base = path.parent().unwrap_or_else(|| Path::new(""));
    let mut out: Vec<PathBuf> = Vec::new();
    for entry in crate::playlist_file::parse(text) {
        let resolve = |name: &str| {
            let name = Path::new(name);
            if name.is_absolute() {
                name.to_path_buf()
            } else {
                base.join(name)
            }
        };
        let mut full = resolve(&entry);
        if !is_file(&full) {
            let Some(image) = entry
                .rsplit_once('#')
                .filter(|(_, sub)| sub.parse::<u16>().is_ok_and(|sub| sub > 0))
                .map(|(image, _)| resolve(image))
            else {
                continue;
            };

            if out.last() == Some(&image) {
                continue;
            }
            full = image;
        }
        if is_file(&full) && crate::scanner::is_audio(&full) {
            out.push(full);
        }
    }
    out
}

pub fn resolve_audio_paths<I, P>(paths: I) -> Vec<PathBuf>
where
    I: IntoIterator<Item = P>,
    P: Into<PathBuf>,
{
    let mut out = Vec::new();
    for path in paths {
        let path = path.into();
        if path.is_dir() {
            out.extend(audio_files_in_dir(&path));
        } else if path.is_file() && crate::playlist_file::is_playlist_file(&path) {
            out.extend(audio_files_in_playlist(&path));
        } else if path.is_file() && crate::scanner::is_audio(&path) {
            out.push(path);
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchMode {
    Play,
    Enqueue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Document {
    Workspace(PathBuf),
    Package(PathBuf),
    Object(PathBuf),
    Link(String),
}

const LINK_PREFIX: &str = "rox://";

fn is_link(text: &str) -> bool {
    text.get(..LINK_PREFIX.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(LINK_PREFIX))
}

fn named(path: &Path) -> Option<Document> {
    if let Some(text) = path.to_str()
        && is_link(text)
    {
        return Some(Document::Link(text.to_owned()));
    }

    if rox_package::kind::Kind::of_path(path).is_some() {
        return Some(Document::Package(path.to_path_buf()));
    }

    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let kind = match ext.as_str() {
        "roxw" => Document::Workspace,
        "roxo" => Document::Object,
        _ => return None,
    };
    Some(kind(path.to_path_buf()))
}

pub fn split_documents<I, P>(paths: I) -> (Vec<Document>, Vec<PathBuf>)
where
    I: IntoIterator<Item = P>,
    P: Into<PathBuf>,
{
    let mut documents = Vec::new();
    let mut rest = Vec::new();
    for path in paths {
        let path = path.into();
        match named(&path) {
            Some(link @ Document::Link(_)) => documents.push(link),
            Some(document) if path.is_file() => documents.push(document),
            Some(_) => {}
            None => rest.push(path),
        }
    }
    (documents, rest)
}

pub fn is_document_arg(arg: &std::ffi::OsStr) -> bool {
    named(&from_file_url(arg.to_owned())).is_some()
}

pub struct LaunchArgs {
    pub mode: LaunchMode,
    pub files: Vec<PathBuf>,
    pub documents: Vec<Document>,
}

pub fn from_args() -> LaunchArgs {
    from_arg_list(std::env::args_os().skip(1))
}

fn from_arg_list(args: impl IntoIterator<Item = std::ffi::OsString>) -> LaunchArgs {
    let mut mode = LaunchMode::Play;
    let mut paths = Vec::new();
    let mut flags = true;
    for arg in args {
        if flags && (arg == "--enqueue" || arg == "-e") {
            mode = LaunchMode::Enqueue;
            continue;
        }
        // Windows hands a link over as "%1", so a crafted one can carry more arguments after it:
        // nothing from there on is read as a flag.
        if arg.to_str().is_some_and(is_link) {
            flags = false;
        }
        paths.push(from_file_url(arg));
    }

    let (documents, rest) = split_documents(paths);
    LaunchArgs {
        mode,
        files: resolve_audio_paths(rest),
        documents,
    }
}

pub fn from_file_url(arg: std::ffi::OsString) -> PathBuf {
    let decoded = arg
        .to_str()
        .filter(|text| text.len() > 7 && text[..7].eq_ignore_ascii_case("file://"))
        .and_then(|text| url::Url::parse(text).ok())
        .and_then(|url| url.to_file_path().ok());

    decoded.unwrap_or_else(|| PathBuf::from(arg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_url_becomes_its_path() {
        let url = |text: &str| from_file_url(text.into());

        #[cfg(unix)]
        {
            assert_eq!(
                url("file:///m/Bad%20&%20%C3%9Cber/one%20two.flac"),
                PathBuf::from("/m/Bad & \u{dc}ber/one two.flac")
            );
            assert_eq!(url("FILE:///m/one.flac"), PathBuf::from("/m/one.flac"));
        }
        #[cfg(windows)]
        assert_eq!(
            url("file:///C:/Music/one%20two.flac"),
            PathBuf::from(r"C:\Music\one two.flac")
        );

        assert_eq!(url("/m/one.flac"), PathBuf::from("/m/one.flac"));
        assert_eq!(url("rox://install/x"), PathBuf::from("rox://install/x"));
        assert_eq!(url("file://"), PathBuf::from("file://"));
    }

    fn scratch(tmp: &tempfile::TempDir, name: &str, names: &[&str]) -> PathBuf {
        let dir = tmp.path().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in names {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        dir
    }

    #[test]
    fn documents_split_off_before_the_audio_filter() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(
            &tmp,
            "rox-open-files-split",
            &[
                "one.flac",
                "Look.roxw",
                "two.flac",
                "tones.roxp",
                "bars.roxr",
            ],
        );

        let args = from_arg_list(
            [
                "one.flac",
                "Look.roxw",
                "two.flac",
                "tones.roxp",
                "bars.roxr",
            ]
            .map(|name| dir.join(name).into()),
        );

        assert_eq!(
            args.documents,
            [
                Document::Workspace(dir.join("Look.roxw")),
                Document::Package(dir.join("tones.roxp")),
                Document::Package(dir.join("bars.roxr")),
            ]
        );
        assert_eq!(args.files, [dir.join("one.flac"), dir.join("two.flac")]);
        assert_eq!(args.mode, LaunchMode::Play);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_extension_matches_in_any_case() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(
            &tmp,
            "rox-open-files-case",
            &["A.ROXW", "b.RoxP", "c.roxO", "d.ROXR"],
        );

        let (documents, rest) =
            split_documents(["A.ROXW", "b.RoxP", "c.roxO", "d.ROXR"].map(|n| dir.join(n)));

        assert_eq!(
            documents,
            [
                Document::Workspace(dir.join("A.ROXW")),
                Document::Package(dir.join("b.RoxP")),
                Document::Object(dir.join("c.roxO")),
                Document::Package(dir.join("d.ROXR")),
            ]
        );
        assert!(rest.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_document_is_dropped() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "rox-open-files-missing", &[]);

        let (documents, rest) = split_documents([dir.join("Gone.roxw")]);

        assert!(documents.is_empty());
        assert!(rest.is_empty(), "nor is it left for the audio side");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_document_url_becomes_its_path() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "rox-open-files-url", &["My Look.roxw"]);
        let url = url::Url::from_file_path(dir.join("My Look.roxw")).unwrap();

        let args = from_arg_list([url.as_str().into()]);

        assert_eq!(
            args.documents,
            [Document::Workspace(dir.join("My Look.roxw"))]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_link_is_kept_as_written() {
        let (documents, rest) = split_documents(["rox://install/Some%20Id", "ROX://install/x"]);

        assert_eq!(
            documents,
            [
                Document::Link("rox://install/Some%20Id".into()),
                Document::Link("ROX://install/x".into()),
            ]
        );
        assert!(rest.is_empty());
        assert!(is_document_arg("rox://install/x".as_ref()));
    }

    #[test]
    fn nothing_after_a_link_is_a_flag() {
        let args = from_arg_list(["rox://install/x".into(), "--enqueue".into()]);
        assert_eq!(args.mode, LaunchMode::Play);
        assert_eq!(args.documents, [Document::Link("rox://install/x".into())]);

        let args = from_arg_list(["-e".into(), "rox://install/x".into()]);
        assert_eq!(
            args.mode,
            LaunchMode::Enqueue,
            "a flag before it still counts"
        );
    }

    #[test]
    fn an_object_is_a_document() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "rox-open-files-object", &["Lamp.roxo"]);

        let (documents, _) = split_documents([dir.join("Lamp.roxo")]);

        assert_eq!(documents, [Document::Object(dir.join("Lamp.roxo"))]);
        assert!(is_document_arg(dir.join("Lamp.roxo").as_os_str()));
        assert!(!is_document_arg("one.flac".as_ref()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_dropped_folder_skips_os_junk() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-open-files-junk");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in [
            "one.flac",
            "._one.flac",
            "two.flac",
            "._two.flac",
            ".DS_Store",
        ] {
            std::fs::write(dir.join(name), b"").unwrap();
        }

        assert_eq!(
            resolve_audio_paths([&dir]),
            [dir.join("one.flac"), dir.join("two.flac")],
            "only the real tracks, in sorted order"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_path_names_its_server_in_every_spelling() {
        let nas = || Place::Share(r"nas\music".into());
        for path in [
            r"\\nas\music\a.mp3",
            r"\\NAS\Music\a.mp3",
            "//nas/music/a.mp3",
            r"\/nas\music/a.mp3",
            r"\\?\UNC\nas\music\a.mp3",
            r"\\?\unc\nas\music\a.mp3",
            "//?/UNC/nas/music/a.mp3",
            r"\\nas\music\lists\..\a.mp3",
        ] {
            assert_eq!(place(path), nas(), "{path}");
        }

        for path in [
            r"\\.\UNC\nas\music\a.mp3",
            r"\\.\pipe\x",
            r"\??\UNC\nas\music\a.mp3",
            r"\\?\GLOBALROOT\Device\Mup\nas\music\a.mp3",
            r"\\\nas\music\a.mp3",
            r"\\nas",
        ] {
            assert_eq!(place(path), Place::Device, "{path}");
        }

        for path in [
            r"C:\Music\a.mp3",
            r"\\?\C:\Music\a.mp3",
            r"\Music\a.mp3",
            r"..\a.mp3",
            "a.mp3",
            "/m/a.mp3",
        ] {
            assert_eq!(place(path), Place::Local, "{path}");
        }
    }

    #[test]
    fn a_playlist_reaches_only_its_own_share() {
        let within_reach = |entry: &str, list: &str| within_reach(entry, list, Vec::new);
        let list = r"\\nas\music\lists\set.m3u";
        assert!(within_reach(r"\\NAS\Music\a.mp3", list));
        assert!(within_reach(r"\\?\UNC\nas\music\a.mp3", list));
        assert!(within_reach(r"C:\Music\a.mp3", list));
        assert!(!within_reach(r"\\nas\private\a.mp3", list));
        assert!(!within_reach(r"\\nas.example\music\a.mp3", list));
        assert!(!within_reach(r"\\nas@80\music\a.mp3", list));
        assert!(!within_reach(r"\\.\UNC\nas\music\a.mp3", list));

        let local = r"C:\Users\me\set.m3u";
        assert!(within_reach(r"D:\Music\a.mp3", local));
        assert!(!within_reach(r"\\nas\music\a.mp3", local));
        assert!(!within_reach(r"\\.\C:\a.mp3", r"\\.\C:\set.m3u"));
    }

    #[test]
    fn an_entry_on_another_share_is_never_looked_for() {
        let asked = std::cell::RefCell::new(Vec::new());
        let expand = |list: &str, text: &str| {
            asked.borrow_mut().clear();
            let library = || vec![PathBuf::from("//Media/Albums/Live")];
            playlist_tracks(Path::new(list), text, Some(&library), |file| {
                asked.borrow_mut().push(file.to_string_lossy().into_owned());
                true
            })
        };

        // Forward slashes, so the entries are absolute on every system.
        let text = "//attacker.example/share/t.mp3\n\
                    //attacker.example/share/disc.flac#2\n\
                    //nas/music/a.mp3\n\
                    //media/albums/c.mp3\n\
                    //media/private/d.mp3\n\
                    b.mp3\n";
        let on_nas = expand("//nas/music/set.m3u", text);
        assert_eq!(
            on_nas,
            [
                PathBuf::from("//nas/music/a.mp3"),
                PathBuf::from("//media/albums/c.mp3"),
                Path::new("//nas/music").join("b.mp3"),
            ]
        );
        assert!(
            !asked
                .borrow()
                .iter()
                .any(|path| path.contains("attacker") || path.contains("private")),
            "{:?}",
            asked.borrow()
        );

        let pls = "[playlist]\nFile1=//attacker.example/share/t.mp3\n";
        assert!(expand("/m/set.pls", pls).is_empty());
        assert!(asked.borrow().is_empty());
    }

    #[test]
    #[cfg(windows)]
    fn a_file_url_with_a_host_is_a_share() {
        let xspf = "<playlist><trackList><track><location>\
                    file://attacker.example/share/t.mp3\
                    </location></track></trackList></playlist>";
        let tracks = playlist_tracks(Path::new(r"C:\m\set.xspf"), xspf, Some(&Vec::new), |file| {
            panic!("looked for {}", file.display())
        });
        assert!(tracks.is_empty());
    }

    #[test]
    fn a_playlist_expands_to_its_tracks() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-open-files-playlist");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["one.flac", "two.flac"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let absolute = dir.join("two.flac");
        let pls = dir.join("set.pls");
        std::fs::write(
            &pls,
            format!(
                "[playlist]\n\
                 File1=one.flac\n\
                 File2={}\n\
                 File3={}\n\
                 NumberOfEntries=3\nVersion=2\n",
                absolute.display(),
                dir.join("gone.flac").display(),
            ),
        )
        .unwrap();

        assert_eq!(
            resolve_audio_paths([&pls]),
            [dir.join("one.flac"), absolute],
            "playlist order, relative against the file's folder, misses dropped"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
