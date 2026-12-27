//! The user's own ffmpeg: which binary it is, whether it runs, and how it's started. rox ships no
//! codec of its own for the formats that go through here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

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

pub fn binary() -> String {
    let setting = Settings::load().convert.ffmpeg;
    resolve(&setting, &rox_core::settings::data_dir(), |program| {
        rox_plugins::manifest::find_program(program, None)
    })
}

fn resolve(setting: &str, data_dir: &Path, find: impl FnOnce(&str) -> Option<PathBuf>) -> String {
    let custom = setting.trim();
    if !custom.is_empty() {
        return custom.to_string();
    }

    let dropped = data_dir.join("ffmpeg");
    if dropped.is_file() {
        return dropped.to_string_lossy().into_owned();
    }

    match find("ffmpeg") {
        Some(found) => found.to_string_lossy().into_owned(),
        None => "ffmpeg".to_string(),
    }
}

static PROBED: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();

pub fn available() -> bool {
    let binary = binary();
    let probed = PROBED.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(&known) = probed.lock().unwrap().get(&binary) {
        return known;
    }
    let found = probe(&binary);
    probed.lock().unwrap().insert(binary, found);
    found
}

pub fn probe(binary: &str) -> bool {
    version(binary).is_ok()
}

fn version(binary: &str) -> Result<String, String> {
    let mut ask = command(binary);
    ask.stdout(Stdio::piped());
    match ask.arg("-version").output() {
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
    let binary = binary();
    let answer = version(&binary);
    PROBED
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap()
        .insert(binary, answer.is_ok());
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

    #[test]
    fn a_set_path_wins_whatever_the_data_folder_holds() {
        let scratch = Scratch::new("set-path");
        std::fs::write(scratch.0.join("ffmpeg"), b"").unwrap();

        assert_eq!(
            resolve("  /opt/ffmpeg/bin/ffmpeg ", &scratch.0, unused),
            "/opt/ffmpeg/bin/ffmpeg"
        );
    }

    #[test]
    fn an_empty_setting_falls_to_path_when_the_data_folder_is_bare() {
        let scratch = Scratch::new("bare-folder");

        assert_eq!(resolve("", &scratch.0, none), "ffmpeg");
        assert_eq!(resolve("   ", &scratch.0, none), "ffmpeg");
    }

    #[test]
    fn a_build_in_the_data_folder_beats_path() {
        let scratch = Scratch::new("dropped-build");
        let dropped = scratch.0.join("ffmpeg");
        std::fs::write(&dropped, b"").unwrap();

        assert_eq!(resolve("", &scratch.0, unused), dropped.to_string_lossy());
    }

    #[test]
    fn a_folder_named_ffmpeg_is_not_a_binary() {
        let scratch = Scratch::new("folder-not-binary");
        std::fs::create_dir(scratch.0.join("ffmpeg")).unwrap();

        assert_eq!(resolve("", &scratch.0, none), "ffmpeg");
    }

    #[test]
    fn a_lookup_hit_is_used_by_its_full_path() {
        let scratch = Scratch::new("lookup-hit");
        let found = |program: &str| Some(Path::new("/opt/homebrew/bin").join(program));

        assert_eq!(
            resolve("", &scratch.0, found),
            Path::new("/opt/homebrew/bin")
                .join("ffmpeg")
                .to_string_lossy()
        );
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
