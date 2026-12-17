use std::path::{Path, PathBuf};

use rox_core::install;
use rox_core::settings::Settings;

const TEMPLATE: &str = include_str!("../../assets/app/rox.desktop");

const MIME_TYPES: &str = include_str!("../../assets/app/com.zealsprince.rox.xml");

const ENTRY_STEM: &str = install::APP_ID_RDNS;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Unavailable,
    NotOffered,
    Declined,
    Integrated { exec: PathBuf },
}

struct Layout {
    data_home: PathBuf,
    appimage: PathBuf,
}

impl Layout {
    fn applications(&self) -> PathBuf {
        self.data_home.join("applications")
    }

    fn entry(&self) -> PathBuf {
        self.applications().join(format!("{ENTRY_STEM}.desktop"))
    }

    fn icon(&self) -> PathBuf {
        self.data_home
            .join("icons/hicolor/scalable/apps")
            .join(format!("{ENTRY_STEM}.svg"))
    }

    fn mime(&self) -> PathBuf {
        self.data_home.join("mime")
    }

    fn mime_types(&self) -> PathBuf {
        self.mime()
            .join("packages")
            .join(format!("{ENTRY_STEM}.xml"))
    }
}

fn layout() -> Option<Layout> {
    let appimage = install::appimage()?;
    let data_home = dirs::data_dir()?;

    Some(Layout {
        data_home,
        appimage: appimage.to_path_buf(),
    })
}

pub fn status() -> Status {
    let Some(layout) = layout() else {
        return Status::Unavailable;
    };

    status_in(&layout, Settings::load().session.appimage_menu_declined)
}

pub fn install() -> Result<(), String> {
    let layout = layout().ok_or_else(|| "not running from an AppImage".to_string())?;
    install_in(&layout)
}

pub fn remove() -> Result<(), String> {
    let layout = layout().ok_or_else(|| "not running from an AppImage".to_string())?;
    remove_in(&layout)
}

pub fn heal() {
    let Some(layout) = layout() else {
        return;
    };

    match heal_in(&layout) {
        Ok(Some(was)) => log::info!(
            "desktop entry: rewritten for {} (was {was})",
            layout.appimage.display()
        ),
        Ok(None) => {}
        Err(reason) => log::warn!("desktop entry: {reason}"),
    }
}

fn status_in(layout: &Layout, declined: bool) -> Status {
    let installed = std::fs::read_to_string(layout.entry())
        .ok()
        .and_then(|text| installed_exec(&text));

    match installed {
        Some(exec) => Status::Integrated { exec },
        None if declined => Status::Declined,
        None => Status::NotOffered,
    }
}

fn install_in(layout: &Layout) -> Result<(), String> {
    let icon = rox_design::assets::Assets::get("app/rox-music.svg")
        .ok_or_else(|| "the logo is missing from the build".to_string())?;
    write_atomic(&layout.icon(), &icon.data)?;
    write_atomic(&layout.mime_types(), MIME_TYPES.as_bytes())?;
    write_atomic(&layout.entry(), entry_text(&layout.appimage).as_bytes())?;

    refresh_databases(layout);
    Ok(())
}

fn remove_in(layout: &Layout) -> Result<(), String> {
    remove_if_present(&layout.entry())?;
    remove_if_present(&layout.icon())?;
    remove_if_present(&layout.mime_types())?;

    refresh_databases(layout);
    Ok(())
}

fn heal_in(layout: &Layout) -> Result<Option<String>, String> {
    let Ok(text) = std::fs::read_to_string(layout.entry()) else {
        return Ok(None);
    };
    let Some(exec) = installed_exec(&text) else {
        return Ok(None);
    };

    let version = installed_version(&text);
    let stale = if exec != layout.appimage {
        Some(exec.display().to_string())
    } else if version != Some(env!("CARGO_PKG_VERSION")) {
        Some(format!("version {}", version.unwrap_or("unset")))
    } else {
        None
    };
    let Some(was) = stale else {
        return Ok(None);
    };

    install_in(layout)?;
    Ok(Some(was))
}

fn entry_text(appimage: &Path) -> String {
    let exec = exec_arg(appimage);
    let mut out = String::new();

    for line in TEMPLATE.lines() {
        if let Some(rest) = line.strip_prefix("Exec=rox") {
            out.push_str(&format!("Exec={exec}{rest}\n"));
        } else if line.starts_with("Icon=") {
            out.push_str(&format!("Icon={ENTRY_STEM}\n"));
        } else {
            out.push_str(line);
            out.push('\n');
        }

        if line == "Type=Application" {
            out.push_str(&format!("TryExec={}\n", appimage.display()));
            out.push_str(concat!(
                "X-AppImage-Version=",
                env!("CARGO_PKG_VERSION"),
                "\n"
            ));
        }
    }

    out
}

/// The desktop entry spec reserves backslash, double quote, dollar and backtick inside a
/// quoted argument, and `%` everywhere as a field code.
fn exec_arg(path: &Path) -> String {
    let mut out = String::from("\"");

    for c in path.to_string_lossy().chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }

    out.push('"');
    out
}

fn installed_exec(text: &str) -> Option<PathBuf> {
    let value = text.lines().find_map(|line| line.strip_prefix("Exec="))?;

    let mut path = String::new();
    match value.strip_prefix('"') {
        Some(quoted) => {
            let mut chars = quoted.chars();
            loop {
                match chars.next()? {
                    '\\' => path.push(chars.next()?),
                    '"' => break,
                    c => path.push(c),
                }
            }
        }
        None => path.push_str(value.split(' ').next()?),
    }

    Some(PathBuf::from(path.replace("%%", "%")))
}

fn installed_version(text: &str) -> Option<&str> {
    text.lines()
        .find_map(|line| line.strip_prefix("X-AppImage-Version="))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path
        .parent()
        .ok_or_else(|| format!("{}: no parent folder", path.display()))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;

    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!("{name}.tmp"));
    rox_package::fresh::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;

    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("{}: {e}", path.display()));
    }
    Ok(())
}

fn remove_if_present(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn refresh_databases(layout: &Layout) {
    use std::process::{Command, Stdio};

    let run = |tool: &str, dir: PathBuf| {
        let _ = Command::new(tool)
            .arg(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    };

    run("update-desktop-database", layout.applications());
    run("update-mime-database", layout.mime());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tmp: &tempfile::TempDir, name: &str) -> Layout {
        let root = tmp
            .path()
            .join(format!("rox-desktop-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        Layout {
            data_home: root.join("share"),
            appimage: root.join("My Apps/rox.AppImage"),
        }
    }

    fn cleanup(layout: &Layout) {
        let _ = std::fs::remove_dir_all(layout.data_home.parent().unwrap());
    }

    #[test]
    fn install_writes_both_files_with_quoted_exec_lines() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = scratch(&tmp, "install");

        install_in(&layout).unwrap();

        let entry = std::fs::read_to_string(layout.entry()).unwrap();
        let escaped = layout.appimage.display().to_string().replace('\\', "\\\\");
        let exec = format!("\"{escaped}\"");
        assert!(entry.contains(&format!("Exec={exec} %U\n")), "{entry}");
        assert!(
            entry.contains(&format!("Exec={exec} --enqueue %U\n")),
            "{entry}"
        );
        assert!(entry.contains("Icon=com.zealsprince.rox\n"), "{entry}");
        assert!(
            entry.contains(&format!("TryExec={}\n", layout.appimage.display())),
            "{entry}"
        );
        assert!(
            entry.contains(concat!(
                "X-AppImage-Version=",
                env!("CARGO_PKG_VERSION"),
                "\n"
            )),
            "{entry}"
        );
        assert!(entry.contains("MimeType=audio/flac;"), "{entry}");
        assert!(entry.contains("[Desktop Action Enqueue]\n"), "{entry}");
        assert!(!entry.contains("Exec=rox"), "{entry}");

        let icon = std::fs::read(layout.icon()).unwrap();
        assert!(
            icon.starts_with(b"<") || icon.starts_with(b"\xef\xbb\xbf<"),
            "an svg"
        );

        cleanup(&layout);
    }

    #[test]
    fn status_round_trips_the_path_and_reads_the_flag() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = scratch(&tmp, "status");

        assert_eq!(status_in(&layout, false), Status::NotOffered);
        assert_eq!(status_in(&layout, true), Status::Declined);

        install_in(&layout).unwrap();
        let integrated = Status::Integrated {
            exec: layout.appimage.clone(),
        };
        assert_eq!(status_in(&layout, false), integrated);

        assert_eq!(status_in(&layout, true), integrated);

        cleanup(&layout);
    }

    #[test]
    fn heal_rewrites_after_the_file_moves() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = scratch(&tmp, "heal");
        install_in(&layout).unwrap();
        assert_eq!(heal_in(&layout).unwrap(), None, "current entry, no rewrite");

        let moved = Layout {
            data_home: layout.data_home.clone(),
            appimage: layout
                .data_home
                .parent()
                .unwrap()
                .join("Elsewhere/rox.AppImage"),
        };
        let was = heal_in(&moved).unwrap();
        assert_eq!(was.as_deref(), Some(layout.appimage.to_str().unwrap()));
        assert_eq!(
            status_in(&moved, false),
            Status::Integrated {
                exec: moved.appimage.clone()
            }
        );

        let entry = std::fs::read_to_string(moved.entry()).unwrap();
        let old = entry.replace(
            concat!("X-AppImage-Version=", env!("CARGO_PKG_VERSION")),
            "X-AppImage-Version=0.0.1",
        );
        std::fs::write(moved.entry(), old).unwrap();
        assert_eq!(heal_in(&moved).unwrap().as_deref(), Some("version 0.0.1"));
        assert_eq!(
            installed_version(&std::fs::read_to_string(moved.entry()).unwrap()),
            Some(env!("CARGO_PKG_VERSION"))
        );

        remove_in(&moved).unwrap();
        assert_eq!(heal_in(&moved).unwrap(), None);

        cleanup(&layout);
    }

    #[test]
    fn install_writes_the_mime_file() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = scratch(&tmp, "mime");

        install_in(&layout).unwrap();

        let types = std::fs::read_to_string(
            layout
                .data_home
                .join("mime/packages/com.zealsprince.rox.xml"),
        )
        .unwrap();
        for (mime, glob) in [
            ("application/x-rox-workspace", "*.roxw"),
            ("application/x-rox-plugin", "*.roxp"),
            ("application/x-rox-renderer", "*.roxr"),
            ("application/x-rox-object", "*.roxo"),
        ] {
            assert!(
                types.contains(&format!("<mime-type type=\"{mime}\">")),
                "{types}"
            );
            assert!(
                types.contains(&format!("<glob pattern=\"{glob}\"/>")),
                "{types}"
            );
        }

        let entry = std::fs::read_to_string(layout.entry()).unwrap();
        let claimed = entry
            .lines()
            .find_map(|line| line.strip_prefix("MimeType="))
            .unwrap();
        for mime in [
            "application/x-rox-workspace",
            "application/x-rox-plugin",
            "application/x-rox-renderer",
            "application/x-rox-object",
            "x-scheme-handler/rox",
        ] {
            assert!(claimed.split(';').any(|m| m == mime), "{claimed}");
        }

        cleanup(&layout);
    }

    #[test]
    fn remove_takes_it_back() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = scratch(&tmp, "mime-remove");
        install_in(&layout).unwrap();
        assert!(layout.mime_types().exists());

        remove_in(&layout).unwrap();
        assert!(!layout.mime_types().exists());
        assert!(
            !layout
                .mime_types()
                .with_file_name("com.zealsprince.rox.xml.tmp")
                .exists()
        );

        cleanup(&layout);
    }

    #[test]
    fn remove_leaves_nothing_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let layout = scratch(&tmp, "remove");
        install_in(&layout).unwrap();
        assert!(layout.entry().exists() && layout.icon().exists());

        remove_in(&layout).unwrap();
        assert!(!layout.entry().exists());
        assert!(!layout.icon().exists());
        assert!(
            !layout
                .entry()
                .with_file_name("com.zealsprince.rox.desktop.tmp")
                .exists()
        );
        assert_eq!(status_in(&layout, false), Status::NotOffered);

        remove_in(&layout).unwrap();

        cleanup(&layout);
    }

    #[test]
    fn exec_quoting_round_trips_reserved_characters() {
        let awkward = Path::new("/mnt/Zeal/100% \"mine\" $HOME/`rox`\\.AppImage");
        let text = entry_text(awkward);
        assert!(
            text.contains(r#"Exec="/mnt/Zeal/100%% \"mine\" \$HOME/\`rox\`\\.AppImage" %U"#),
            "{text}"
        );
        assert_eq!(installed_exec(&text).as_deref(), Some(awkward));

        assert_eq!(
            installed_exec("[Desktop Entry]\nExec=/opt/rox.AppImage %F\n").as_deref(),
            Some(Path::new("/opt/rox.AppImage"))
        );
        assert_eq!(installed_exec("[Desktop Entry]\nName=rox\n"), None);
        assert_eq!(installed_exec("Exec=\"/opt/rox"), None);
    }
}
