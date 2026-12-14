//! The window a refused data folder gets: what's wrong, where to get the rox that can open it,
//! and Quit. It opens before any settings load, so nothing here may read through the settings
//! guard, which sets a file it can't parse aside.

use std::path::{Path, PathBuf};

use gpui::{App, Application, Bounds, Context, SharedString, Window, div, prelude::*, px, size};

use rox_core::release::{self, LAST_V1};
use rox_design::assets::Assets;
use rox_design::palette;
use rox_panel_api::panel;

use crate::startup::adopt::{Older, Shape, TakeOverFailed};
use crate::startup::no_window;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Older(Older),
    Newer,
    Backup(String),

    /// The backup is made and rox 2's stamp couldn't be written, so nothing converted.
    Stamp(String),

    /// The socket took a launch twice without an answer, so the rox holding the folder is older
    /// than the reply. That's all it proves. Only the unix socket reports it.
    #[cfg_attr(not(unix), allow(dead_code))]
    OlderRunning,
}

impl Refusal {
    pub fn of(shape: &Shape) -> Option<Refusal> {
        match shape {
            Shape::Older(older) => Some(Refusal::Older(older.clone())),
            Shape::Newer(_) => Some(Refusal::Newer),
            _ => None,
        }
    }

    pub(super) fn title(&self) -> SharedString {
        match self {
            Refusal::Older(_) => rox_i18n::t!("launch-refused-older-title", version = LAST_V1),
            Refusal::Newer => rox_i18n::t!("launch-refused-newer-title"),
            Refusal::Backup(_) => rox_i18n::t!("launch-refused-backup-title"),
            Refusal::Stamp(_) => rox_i18n::t!("launch-refused-stamp-title"),
            Refusal::OlderRunning => rox_i18n::t!("launch-refused-running-title"),
        }
    }

    fn body(&self) -> SharedString {
        match self {
            Refusal::Older(Older::Stamped(found)) if !found.is_empty() => rox_i18n::t!(
                "launch-refused-older-stamped",
                version = LAST_V1,
                found = found.clone()
            ),
            // A stamp that names LAST_V1 or rox 2 got past the stamp check, so what's old is a file.
            Refusal::Older(Older::PreSplit | Older::Database(_)) => {
                rox_i18n::t!("launch-refused-older-files", version = LAST_V1)
            }
            Refusal::Older(_) => rox_i18n::t!("launch-refused-older", version = LAST_V1),
            Refusal::Newer => rox_i18n::t!("launch-refused-newer"),
            Refusal::Backup(reason) => rox_i18n::t!(
                "launch-refused-backup",
                version = LAST_V1,
                reason = reason.clone()
            ),
            Refusal::Stamp(reason) => rox_i18n::t!(
                "launch-refused-stamp",
                version = LAST_V1,
                reason = reason.clone()
            ),
            Refusal::OlderRunning => rox_i18n::t!("launch-refused-running"),
        }
    }

    /// The button's label and the page it opens. A failed takeover or a running rox has no rox to
    /// send anyone to.
    fn link(&self) -> Option<(SharedString, String)> {
        match self {
            Refusal::Older(_) => Some((
                rox_i18n::t!("launch-refused-get", version = LAST_V1),
                release::release_page(&release::tag(LAST_V1)),
            )),
            Refusal::Newer => Some((
                rox_i18n::t!("launch-refused-get-latest"),
                release::releases_page(),
            )),
            Refusal::Backup(_) | Refusal::Stamp(_) | Refusal::OlderRunning => None,
        }
    }

    pub(super) fn lines(&self, folder: &Path) -> String {
        let folder = rox_i18n::t!(
            "launch-refused-folder",
            folder = folder.display().to_string()
        );
        let mut out = format!("{}\n{}\n{folder}", self.title(), self.body());
        if let Some((_, url)) = self.link() {
            out.push('\n');
            out.push_str(&url);
        }
        out
    }
}

impl From<TakeOverFailed> for Refusal {
    fn from(failed: TakeOverFailed) -> Self {
        match failed {
            TakeOverFailed::Backup(e) => Refusal::Backup(e.to_string()),
            TakeOverFailed::Stamp(e) => Refusal::Stamp(e.to_string()),
        }
    }
}

/// Says why on stderr, shows the window when there's a display, and exits.
pub fn show(refusal: Refusal, folder: PathBuf) -> ! {
    rox_i18n::set_locale(language_in(&folder).as_deref());
    eprintln!("{}", refusal.lines(&folder));

    if let Some(missing) = no_window::check() {
        eprintln!("{}", missing.line());
        std::process::exit(1);
    }

    let app = no_window::start_platform(Application::new).with_assets(Assets);
    app.run(move |cx: &mut App| {
        cx.on_window_closed(|cx| cx.quit()).detach();
        open(refusal, folder, cx);
    });

    std::process::exit(1);
}

/// settings.json's language read as plain JSON. A file that won't parse gives the source locale.
pub(super) fn language_in(folder: &Path) -> Option<String> {
    let text = std::fs::read_to_string(folder.join("settings.json")).ok()?;
    let settings: serde_json::Value = serde_json::from_str(&text).ok()?;
    settings.get("language")?.as_str().map(str::to_owned)
}

pub(super) const WIDTH: f32 = 560.;
// Room for five lines of body. The takeover refusals run to five in most locales.
const HEIGHT: f32 = 320.;

fn open(refusal: Refusal, folder: PathBuf, cx: &mut App) {
    // Root draws from gpui-component's theme global. Its init reads no file.
    gpui_component::init(cx);
    crate::workspace_fonts::register_shipped(cx);

    let bounds = Bounds::centered(None, size(px(WIDTH), px(HEIGHT)), cx);
    let title = {
        let refusal = refusal.clone();
        move || refusal.title()
    };

    // The framed helper, so a compositor that draws no titlebar still gets rox's own. What it
    // reads unseeded is a running copy's first value, never a settings file.
    let opened = panel::try_open_fixed_window(cx, title, bounds, move |_, cx| {
        cx.new(|_| RefusalView { refusal, folder })
    });
    if let Err(e) = opened {
        eprintln!("{}", no_window::window_failed(&format!("{e:#}")));
        cx.quit();
    }
}

struct RefusalView {
    refusal: Refusal,
    folder: PathBuf,
}

impl Render for RefusalView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        page(&self.refusal, &self.folder)
    }
}

/// Also what the consent window turns into when its takeover fails.
pub(super) fn page(refusal: &Refusal, folder: &Path) -> gpui::Div {
    // Not mt_auto: with an auto margin in the column, taffy 0.9 takes the gaps out of the spare
    // height but never places them. The row takes the spare height and bottoms its buttons.
    let mut buttons = div()
        .flex()
        .flex_row()
        .flex_1()
        .items_end()
        .justify_end()
        .gap_2();
    if let Some((label, url)) = refusal.link() {
        buttons = buttons.child(button("get", label, true).on_click(move |_, _, cx| {
            rox_core::desktop::open_url(cx, "refused data folder: release page", &url);
        }));
    }
    buttons = buttons.child(
        button("quit", rox_i18n::t!("launch-refused-quit"), false).on_click(|_, _, cx| cx.quit()),
    );

    column(refusal.title(), &[refusal.body()], folder).child(buttons)
}

/// Title, body paragraphs and the muted folder line, for a row of buttons to follow.
pub(super) fn column(title: SharedString, body: &[SharedString], folder: &Path) -> gpui::Div {
    let folder = rox_i18n::t!(
        "launch-refused-folder",
        folder = folder.display().to_string()
    );

    div()
        .size_full()
        .flex()
        .flex_col()
        .gap_3()
        .p_6()
        .bg(palette::bg_root_opaque())
        .text_color(palette::text())
        .child(div().text_lg().child(title))
        .children(body.iter().map(|text| div().child(text.clone())))
        .child(
            div()
                .text_sm()
                .text_color(palette::text_muted())
                .child(folder),
        )
}

pub(super) fn button(
    id: &'static str,
    label: SharedString,
    primary: bool,
) -> gpui::Stateful<gpui::Div> {
    let (fill, ink) = if primary {
        (palette::accent(), palette::text_on(palette::accent()))
    } else {
        (palette::bg_control_hover_opaque(), palette::text())
    };

    div()
        .id(id)
        .px_4()
        .py_2()
        .rounded_md()
        .cursor_pointer()
        .bg(fill)
        .text_color(ink)
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_older_and_newer_folders_are_refused() {
        assert_eq!(Refusal::of(&Shape::Fresh), None);
        assert_eq!(Refusal::of(&Shape::LastV1), None);
        assert_eq!(Refusal::of(&Shape::Adopted), None);
        assert_eq!(
            Refusal::of(&Shape::Older(Older::Database(30))),
            Some(Refusal::Older(Older::Database(30)))
        );
        assert_eq!(
            Refusal::of(&Shape::Older(Older::Unstamped)),
            Some(Refusal::Older(Older::Unstamped))
        );
        assert_eq!(
            Refusal::of(&Shape::Newer(crate::startup::adopt::Newer::Database(40))),
            Some(Refusal::Newer)
        );
    }

    #[test]
    fn the_older_refusal_links_the_last_v1_release() {
        let (_, url) = Refusal::Older(Older::Unstamped).link().unwrap();
        assert!(url.ends_with(&format!("/releases/tag/v{LAST_V1}")), "{url}");
        assert!(Refusal::Backup("full".into()).link().is_none());
        assert!(Refusal::Stamp("read-only".into()).link().is_none());
        assert!(Refusal::OlderRunning.link().is_none());
    }

    #[test]
    fn the_older_body_says_what_the_stamp_names() {
        rox_i18n::pin_thread_locale("en-CA");

        let body = |older| Refusal::Older(older).body().to_string();
        let unstamped = body(Older::Unstamped);
        let stamped = body(Older::Stamped("1.36.4".into()));
        let files = body(Older::Database(30));

        assert!(stamped.contains("v1.36.4"), "{stamped}");
        assert!(!unstamped.contains("1.36.4"), "{unstamped}");
        assert_eq!(body(Older::Stamped(String::new())), unstamped);
        assert_eq!(body(Older::PreSplit), files);
        for text in [&unstamped, &stamped, &files] {
            assert!(text.contains(&format!("v{LAST_V1}")), "{text}");
            assert!(text.ends_with("None of your data was changed."), "{text}");
        }
    }

    #[test]
    fn the_language_is_read_without_the_guard() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path();
        assert_eq!(language_in(folder), None);

        std::fs::write(folder.join("settings.json"), "{ not json").unwrap();
        assert_eq!(language_in(folder), None);
        assert_eq!(
            std::fs::read_to_string(folder.join("settings.json")).unwrap(),
            "{ not json",
            "a broken file stays where it is"
        );

        std::fs::write(folder.join("settings.json"), r#"{"language":"de"}"#).unwrap();
        assert_eq!(language_in(folder).as_deref(), Some("de"));
    }
}
