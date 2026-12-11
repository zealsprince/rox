//! The window a data folder rox 2 converted gets: what happened, the way back
//! to the copies rox 2 kept, and Quit. It opens before the instance claim and
//! the log, so nothing here may write in the folder or read through the
//! settings guard, which sets a file it can't parse aside.

use std::path::{Path, PathBuf};

use gpui::{App, Application, Bounds, Context, SharedString, Window, div, prelude::*, px, size};

use rox_core::settings::stamp::{self, Stamp};
use rox_design::assets::Assets;
use rox_design::palette;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The stamp's `written_by` and its major, when it parses as a version.
    writer: Option<(String, u64)>,

    /// Whether the folder has the copies rox 2 keeps of this version's files.
    backup: bool,
}

/// Where the next major keeps the files it converts, in a folder named for
/// the version that left them. It only adopts from this exact version.
const BACKUP: &str = "backup";

/// A folder is refused only when its stamp names a format newer than this
/// build's. No stamp or an unreadable one opens as it always has.
pub fn decide(stamp: Option<Stamp>, backup: bool) -> Option<Refusal> {
    let stamp = stamp.filter(|stamp| stamp.format > stamp::FORMAT)?;
    let writer = semver::Version::parse(&stamp.written_by)
        .ok()
        .map(|version| (stamp.written_by.clone(), version.major));

    Some(Refusal { writer, backup })
}

/// Reads only: the folder may not exist yet, and a refused one stays as it was.
pub fn check(folder: &Path) -> Option<Refusal> {
    decide(
        stamp::read(folder),
        folder.join(BACKUP).join(env!("CARGO_PKG_VERSION")).is_dir(),
    )
}

impl Refusal {
    fn title(&self) -> SharedString {
        match &self.writer {
            Some((_, major)) => {
                rox_i18n::t!("launch-refused-newer-title", major = major.to_string())
            }
            None => rox_i18n::t!("launch-refused-newer-title-unknown"),
        }
    }

    fn body(&self) -> SharedString {
        let current = env!("CARGO_PKG_VERSION");

        match (&self.writer, self.backup) {
            (Some((version, major)), true) => rox_i18n::t!(
                "launch-refused-newer-backup",
                version = version.clone(),
                major = major.to_string(),
                current = current
            ),
            (Some((version, _)), false) => rox_i18n::t!(
                "launch-refused-newer",
                version = version.clone(),
                current = current
            ),
            (None, true) => rox_i18n::t!("launch-refused-newer-unknown-backup", current = current),
            (None, false) => rox_i18n::t!("launch-refused-newer-unknown", current = current),
        }
    }

    fn lines(&self, folder: &Path) -> String {
        format!("{}\n{}\n{}", self.title(), self.body(), folder_line(folder))
    }
}

fn folder_line(folder: &Path) -> SharedString {
    rox_i18n::t!(
        "launch-refused-folder",
        folder = folder.display().to_string()
    )
}

/// Says why on stderr, shows the window, and exits.
pub fn show(refusal: Refusal, folder: PathBuf) -> ! {
    rox_i18n::set_locale(language_in(&folder).as_deref());
    eprintln!("{}", refusal.lines(&folder));

    let app = Application::new().with_assets(Assets);
    app.run(move |cx: &mut App| {
        cx.on_window_closed(|cx| cx.quit()).detach();
        open(refusal, folder, cx);
    });

    std::process::exit(1);
}

/// settings.json's language read as plain JSON. A file that won't parse gives
/// the source locale.
fn language_in(folder: &Path) -> Option<String> {
    let text = std::fs::read_to_string(folder.join("settings.json")).ok()?;
    let settings: serde_json::Value = serde_json::from_str(&text).ok()?;
    settings.get("language")?.as_str().map(str::to_owned)
}

const WIDTH: f32 = 560.;
const HEIGHT: f32 = 360.;

fn open(refusal: Refusal, folder: PathBuf, cx: &mut App) {
    // Root draws from gpui-component's theme global. Its init reads no file.
    gpui_component::init(cx);

    let bounds = Bounds::centered(None, size(px(WIDTH), px(HEIGHT)), cx);
    let title = refusal.title();
    rox_panel_api::panel::open_fixed_window(cx, title, bounds, move |_, cx| {
        cx.new(|_| RefusalView { refusal, folder })
    });
}

struct RefusalView {
    refusal: Refusal,
    folder: PathBuf,
}

impl Render for RefusalView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let quit = div()
            .id("quit")
            .px_4()
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .bg(palette::bg_control_hover_opaque())
            .text_color(palette::text_bright())
            .child(rox_i18n::t!("keymap-quit"))
            .on_click(|_, _, cx| cx.quit());

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_6()
            .bg(palette::bg_root_opaque())
            .text_color(palette::text())
            .child(
                div()
                    .text_lg()
                    .text_color(palette::text_bright())
                    .child(self.refusal.title()),
            )
            .child(div().child(self.refusal.body()))
            .child(
                div()
                    .text_sm()
                    .text_color(palette::text_muted())
                    .child(folder_line(&self.folder)),
            )
            // Not mt_auto: with an auto margin in the column, taffy 0.9 takes
            // the gaps out of the spare height but never places them. The row
            // takes the spare height and bottoms Quit.
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .items_end()
                    .justify_end()
                    .child(quit),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(format: u32, written_by: &str) -> Option<Stamp> {
        Some(Stamp {
            format,
            written_by: written_by.to_string(),
        })
    }

    #[test]
    fn a_folder_without_a_stamp_opens() {
        assert_eq!(decide(None, false), None);
        assert_eq!(decide(None, true), None);
    }

    #[test]
    fn a_format_0_stamp_from_any_version_opens() {
        for version in ["1.36.5", "1.36.4", "9.0.0", ""] {
            assert_eq!(decide(stamp(0, version), true), None, "{version:?}");
        }
    }

    #[test]
    fn a_format_1_stamp_is_refused_with_its_writer() {
        assert_eq!(
            decide(stamp(1, "2.0.0-rc.1"), true),
            Some(Refusal {
                writer: Some(("2.0.0-rc.1".into(), 2)),
                backup: true,
            })
        );
        assert_eq!(
            decide(stamp(1, "2.1.0"), false),
            Some(Refusal {
                writer: Some(("2.1.0".into(), 2)),
                backup: false,
            })
        );
    }

    #[test]
    fn a_writer_that_isnt_a_version_names_no_version() {
        for writer in ["", "rox 2", "2"] {
            let refusal = decide(stamp(1, writer), true).unwrap();
            assert_eq!(refusal.writer, None, "{writer:?}");
        }

        rox_i18n::pin_thread_locale("en-CA");
        let refusal = decide(stamp(1, "garbage"), true).unwrap();
        let text = format!("{}\n{}", refusal.title(), refusal.body());
        assert!(!text.contains("garbage"), "{text}");
        assert!(!text.contains("rox 2"), "{text}");
    }

    #[test]
    fn the_bodies_name_the_versions_and_the_backup() {
        rox_i18n::pin_thread_locale("en-CA");
        let current = env!("CARGO_PKG_VERSION");

        let with = decide(stamp(1, "2.0.0"), true).unwrap();
        let without = decide(stamp(1, "2.0.0"), false).unwrap();

        assert_eq!(with.title(), "This data is in rox 2's format");
        let with = with.body().to_string();
        let without = without.body().to_string();
        assert!(with.starts_with("rox 2.0.0 last opened"), "{with}");
        assert!(
            with.contains(&format!("rox {current} can't read")),
            "{with}"
        );
        assert!(with.contains("quit rox 2,"), "{with}");
        assert!(
            without.ends_with(concat!(
                "no backup/",
                env!("CARGO_PKG_VERSION"),
                " to go back to."
            )),
            "{without}"
        );
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rox-refusal-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_garbage_stamp_file_opens() {
        let folder = scratch("garbage");
        std::fs::write(folder.join(stamp::FILE), "{ not json").unwrap();

        assert_eq!(check(&folder), None);

        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_check_sees_the_backup_folder() {
        let folder = scratch("backup");
        std::fs::write(
            folder.join(stamp::FILE),
            r#"{"format": 1, "written_by": "2.0.0"}"#,
        )
        .unwrap();
        assert_eq!(check(&folder).map(|r| r.backup), Some(false));

        std::fs::create_dir_all(folder.join(BACKUP).join(env!("CARGO_PKG_VERSION"))).unwrap();
        assert_eq!(check(&folder).map(|r| r.backup), Some(true));

        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_missing_folder_opens_and_stays_missing() {
        let parent = scratch("missing");
        let folder = parent.join("absent");

        assert_eq!(check(&folder), None);
        assert!(!folder.exists());

        let _ = std::fs::remove_dir_all(&parent);
    }

    #[test]
    fn the_language_is_read_without_the_guard() {
        let folder = scratch("language");
        assert_eq!(language_in(&folder), None);

        std::fs::write(folder.join("settings.json"), "{ not json").unwrap();
        assert_eq!(language_in(&folder), None);
        assert_eq!(
            std::fs::read_to_string(folder.join("settings.json")).unwrap(),
            "{ not json"
        );

        std::fs::write(folder.join("settings.json"), r#"{"language":"de"}"#).unwrap();
        assert_eq!(language_in(&folder).as_deref(), Some("de"));

        let _ = std::fs::remove_dir_all(&folder);
    }
}
