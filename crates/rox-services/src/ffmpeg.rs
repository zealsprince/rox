//! The user's own ffmpeg: which binary it is, whether it runs, and how it's started. rox ships no
//! codec of its own for the formats that go through here, and downloads one only when asked to.

pub mod download;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use rox_core::settings::Settings;

const STDERR_TAIL: usize = 400;

/// Without it every conversion pops a console window in front of the app.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn command(binary: &str) -> Command {
    let mut command = Command::new(binary);
    command
        // ffmpeg reads stdin for its keys, which would eat what's typed at the app's terminal.
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

const FILE: &str = if cfg!(windows) {
    "ffmpeg.exe"
} else {
    "ffmpeg"
};

pub fn binary() -> String {
    // Loading the settings makes the data folder, and tests must leave that alone.
    let setting = match cfg!(test) {
        true => String::new(),
        false => Settings::load().convert.ffmpeg,
    };

    resolve(
        &setting,
        &rox_core::settings::data_dir_unmade(),
        |program| rox_plugins::manifest::find_program(program, None),
        works,
    )
}

/// A path set by hand is the answer even when it doesn't run, so nobody converts with another
/// ffmpeg than the one they named. Of the rest, the first that runs is taken, and the download
/// comes last.
fn resolve(
    setting: &str,
    data_dir: &Path,
    find: impl Fn(&str) -> Option<PathBuf>,
    runs: impl Fn(&Path) -> bool,
) -> String {
    let custom = setting.trim();
    if !custom.is_empty() {
        let found = is_bare(Path::new(custom)).then(|| find(custom)).flatten();
        return match found {
            Some(found) => found.to_string_lossy().into_owned(),
            None => custom.to_string(),
        };
    }

    let dropped = std::iter::once_with(|| Some(data_dir.join(FILE)));
    let found = std::iter::once_with(|| find("ffmpeg"));
    let usual = usual_folders().into_iter().map(|dir| Some(dir.join(FILE)));
    let ours = std::iter::once_with(|| Some(download::path_in(data_dir)));

    let mut first = None;
    for path in dropped.chain(found).chain(usual).chain(ours).flatten() {
        if !path.is_file() {
            continue;
        }
        if runs(&path) {
            return path.to_string_lossy().into_owned();
        }
        first.get_or_insert(path);
    }

    match first {
        Some(broken) => broken.to_string_lossy().into_owned(),
        None => "ffmpeg".to_string(),
    }
}

/// A name with no folder, which the system would look up by its own rules.
fn is_bare(path: &Path) -> bool {
    path.components().count() == 1 && !path.has_root()
}

/// Where installers put ffmpeg. A running rox keeps the PATH it started with, so an install made
/// since is only found here. Folders any account on the machine could create stay off the list,
/// `C:\ffmpeg` among them, since what's in them gets run.
fn usual_folders() -> Vec<PathBuf> {
    if cfg!(windows) {
        let under = |name: &str, rest: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|base| base.is_absolute())
                .map(|base| base.join(rest))
        };

        return [
            under("LOCALAPPDATA", r"Microsoft\WinGet\Links"),
            under("ProgramFiles", r"WinGet\Links"),
            under("USERPROFILE", r"scoop\shims"),
        ]
        .into_iter()
        .flatten()
        .collect();
    }

    let folders: &[&str] = match cfg!(target_os = "macos") {
        true => &["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"],
        false => &["/usr/local/bin", "/usr/bin"],
    };
    folders.iter().map(PathBuf::from).collect()
}

/// A file's size and when it last changed, so a replaced binary is asked again.
pub type Stamp = (u64, Option<SystemTime>);

pub fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok().or_else(|| {
        // Windows runs `C:\tools\ffmpeg` as `ffmpeg.exe`.
        let bare = cfg!(windows) && path.extension().is_none();
        bare.then(|| std::fs::metadata(path.with_extension("exe")).ok())
            .flatten()
    })?;

    meta.is_file().then(|| (meta.len(), meta.modified().ok()))
}

type Probes = HashMap<PathBuf, (Stamp, bool)>;

static PROBED: LazyLock<Mutex<Probes>> = LazyLock::new(Mutex::default);

fn works(path: &Path) -> bool {
    works_with(&PROBED, path, |path| probe(&path.to_string_lossy()))
}

/// No file means no, without starting anything: a render asks this.
fn works_with(probed: &Mutex<Probes>, path: &Path, run: impl FnOnce(&Path) -> bool) -> bool {
    let lock = || probed.lock().unwrap_or_else(PoisonError::into_inner);

    if is_bare(path) {
        return false;
    }
    let Some(now) = stamp(path) else {
        return false;
    };
    if let Some(&(then, answer)) = lock().get(path)
        && then == now
    {
        return answer;
    }

    let answer = run(path);
    lock().insert(path.to_path_buf(), (now, answer));
    answer
}

pub fn available() -> bool {
    works(Path::new(&binary()))
}

pub fn probe(binary: &str) -> bool {
    version(binary).is_ok()
}

fn version(binary: &str) -> Result<String, String> {
    let mut ask = command(binary);
    ask.stdout(Stdio::piped()).arg("-version");

    let mut answer = ask.output();
    // Linux won't start a file while any process still has it open for writing, and a program
    // started from another thread can hold one just written for a moment.
    for _ in 0..5 {
        if !matches!(&answer, Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy) {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        answer = ask.output();
    }

    match answer {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let line = stdout
                .lines()
                .next()
                .unwrap_or("")
                .split(" Copyright")
                .next()
                .unwrap_or("")
                .trim();
            if line.is_empty() {
                Ok(
                    rox_i18n::t!("convert-version-answered", binary = binary.to_owned())
                        .to_string(),
                )
            } else {
                Ok(line.to_string())
            }
        }
        Ok(out) => Err(tail(&String::from_utf8_lossy(&out.stderr))),
        Err(e) => Err(e.to_string()),
    }
}

pub fn test() -> Result<String, String> {
    test_file(&binary())
}

/// Asks `binary` whether it runs, past any answer kept from before.
pub fn test_file(binary: &str) -> Result<String, String> {
    let answer = version(binary);

    let path = Path::new(binary);
    if let Some(now) = stamp(path) {
        PROBED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(path.to_path_buf(), (now, answer.is_ok()));
    }

    answer
}

/// The end of what ffmpeg said, on one line.
pub fn tail(stderr: &str) -> String {
    let text = stderr.trim();
    if text.is_empty() {
        return rox_i18n::t!("convert-ffmpeg-silent-failure").to_string();
    }
    let start = text.len().saturating_sub(STDERR_TAIL);
    let cut = text
        .char_indices()
        .map(|(i, _)| i)
        .find(|i| *i >= start)
        .unwrap_or(0);
    text[cut..].replace('\n', "; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("rox-ffmpeg-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn none(_: &str) -> Option<PathBuf> {
        None
    }

    fn unused(_: &str) -> Option<PathBuf> {
        panic!("looked for ffmpeg past an earlier answer");
    }

    fn yes(_: &Path) -> bool {
        true
    }

    /// Nothing outside `dir` runs, so an ffmpeg installed on this machine can't answer.
    fn only_in(dir: &Path) -> impl Fn(&Path) -> bool {
        let dir = dir.to_path_buf();
        move |path| path.starts_with(&dir)
    }

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }

    #[test]
    fn a_set_path_wins_whatever_the_data_folder_holds() {
        let scratch = Scratch::new("set-path");
        touch(&scratch.0.join(FILE));

        for runs in [true, false] {
            assert_eq!(
                resolve("  /opt/ffmpeg/bin/ffmpeg ", &scratch.0, unused, |_| runs),
                "/opt/ffmpeg/bin/ffmpeg"
            );
        }
    }

    #[test]
    fn a_set_name_is_looked_up() {
        let scratch = Scratch::new("set-name");
        let found = |program: &str| Some(Path::new("/opt/tools").join(program));

        assert_eq!(
            resolve("ffmpeg7", &scratch.0, found, yes),
            Path::new("/opt/tools").join("ffmpeg7").to_string_lossy()
        );
        assert_eq!(resolve("ffmpeg7", &scratch.0, none, yes), "ffmpeg7");
    }

    #[test]
    fn a_build_in_the_data_folder_beats_path() {
        let scratch = Scratch::new("dropped-build");
        let dropped = scratch.0.join(FILE);
        touch(&dropped);
        touch(&download::path_in(&scratch.0));

        assert_eq!(
            resolve("", &scratch.0, unused, yes),
            dropped.to_string_lossy()
        );
    }

    #[test]
    fn a_folder_named_ffmpeg_is_not_a_binary() {
        let scratch = Scratch::new("folder-not-binary");
        std::fs::create_dir(scratch.0.join(FILE)).unwrap();

        let answer = resolve("", &scratch.0, none, only_in(&scratch.0));
        assert!(!Path::new(&answer).starts_with(&scratch.0), "{answer}");
    }

    #[test]
    fn an_installed_ffmpeg_beats_the_download() {
        let scratch = Scratch::new("installed");
        let installed = scratch.0.join("bin").join(FILE);
        touch(&installed);
        touch(&download::path_in(&scratch.0));

        assert_eq!(
            resolve("", &scratch.0, |_| Some(installed.clone()), yes),
            installed.to_string_lossy()
        );
    }

    #[test]
    fn an_installed_ffmpeg_that_will_not_run_leaves_it_to_the_download() {
        let scratch = Scratch::new("installed-broken");
        let installed = scratch.0.join("bin").join(FILE);
        let ours = download::path_in(&scratch.0);
        touch(&installed);
        touch(&ours);

        assert_eq!(
            resolve(
                "",
                &scratch.0,
                |_| Some(installed.clone()),
                |path| path == ours
            ),
            ours.to_string_lossy()
        );
        assert_eq!(
            resolve("", &scratch.0, |_| Some(installed.clone()), |_| false),
            installed.to_string_lossy(),
            "with none that runs, Test reports on the first"
        );
    }

    #[test]
    fn a_probe_is_kept_until_the_file_changes() {
        let scratch = Scratch::new("probe-cache");
        let path = scratch.0.join(FILE);
        let probed = Mutex::new(Probes::default());
        let ask = |answer: bool| works_with(&probed, &path, |_| answer);

        assert!(!ask(true), "no file, so nothing to run");

        std::fs::write(&path, b"broken").unwrap();
        assert!(!ask(false));
        assert!(!ask(true), "the same file isn't asked twice");

        std::fs::write(&path, b"replaced, and longer").unwrap();
        assert!(ask(true));
        assert!(ask(false));

        std::fs::remove_file(&path).unwrap();
        assert!(!ask(true), "deleted");
    }

    #[test]
    fn a_file_of_the_same_size_written_later_is_asked_again() {
        let scratch = Scratch::new("probe-mtime");
        let path = scratch.0.join(FILE);
        let probed = Mutex::new(Probes::default());
        touch(&path);
        assert!(!works_with(&probed, &path, |_| false));

        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(works_with(&probed, &path, |_| true));
    }

    #[test]
    fn a_bare_name_is_never_started_from_the_current_folder() {
        assert!(is_bare(Path::new("ffmpeg")));
        assert!(!is_bare(Path::new("./ffmpeg")));
        assert!(!is_bare(Path::new("/usr/bin/ffmpeg")));

        let probed = Mutex::new(Probes::default());
        assert!(!works_with(&probed, Path::new("ffmpeg"), |_| panic!("ran")));
    }

    #[test]
    fn a_missing_binary_probes_false() {
        assert!(!probe("rox-ffmpeg-that-does-not-exist"));
    }

    #[test]
    fn the_stderr_tail_is_one_readable_line() {
        assert_eq!(
            tail("\nUnknown encoder 'libopus'\n"),
            "Unknown encoder 'libopus'"
        );
        assert_eq!(tail("a\nb"), "a; b");
        assert!(!tail("   ").is_empty());
        let long = "x".repeat(STDERR_TAIL * 2);
        assert_eq!(tail(&long).len(), STDERR_TAIL);
    }
}
