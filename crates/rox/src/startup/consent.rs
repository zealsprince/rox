//! The question a folder 1.36.5 left gets before rox 2 converts it. Like the refusal window, it
//! opens before the log, the settings and the library, so nothing in the folder changes until
//! Convert. Convert backs up and stamps, then runs rox again with the same arguments (in place on
//! unix): that launch finds a folder that's rox 2's and converts it on the normal path, so the
//! stamp is the only record of the answer.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    App, Application, Bounds, Context, SharedString, Window, div, prelude::*, px, size, svg,
};

use rox_core::logging;
use rox_core::release::LAST_V1;
use rox_core::settings::languages;
use rox_design::assets::{Assets, icons};
use rox_design::{palette, tokens};
use rox_library::open_files::LaunchArgs;
use rox_panel_api::panel;
use rox_panel_kit::ui::dialog_button;

use crate::startup::adopt::{self, Shape};
use crate::startup::refusal::{self, Refusal};
use crate::startup::{no_window, single_instance, updater, updates};

/// Only 1.36.5's folder converts. Every other shape opens as it is or is refused.
pub fn asks(shape: &Shape) -> bool {
    *shape == Shape::LastV1
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Question {
    candidate: bool,
}

impl Question {
    fn for_build(version: &str) -> Question {
        Question {
            candidate: updates::is_prerelease(version),
        }
    }

    fn title(&self) -> SharedString {
        rox_i18n::t!("launch-consent-title")
    }

    fn lead(&self) -> SharedString {
        rox_i18n::t!("launch-consent", version = LAST_V1)
    }

    /// What Convert does, in the order it does it.
    fn steps(&self) -> [(&'static str, SharedString); 2] {
        [
            (
                icons::COPY,
                rox_i18n::t!("launch-consent-copies", version = LAST_V1),
            ),
            (icons::REFRESH_CW, rox_i18n::t!("launch-consent-changes")),
        ]
    }

    fn candidate(&self) -> Option<SharedString> {
        self.candidate
            .then(|| rox_i18n::t!("about-major-candidate"))
    }

    fn body(&self) -> Vec<SharedString> {
        let steps = self.steps().map(|(_, text)| text);

        std::iter::once(self.lead())
            .chain(steps)
            .chain(self.candidate())
            .collect()
    }

    /// What a launch with no display prints in place of the window.
    fn without_window(&self, folder: &Path) -> String {
        let folder = rox_i18n::t!(
            "launch-refused-folder",
            folder = folder.display().to_string()
        );

        let mut lines = vec![self.title()];
        lines.extend(self.body());
        lines.push(folder);
        lines.push(rox_i18n::t!("launch-consent-no-window"));
        lines.join("\n")
    }
}

/// Asks, and exits. Convert ends in a fresh launch on the stamped folder, Quit leaves the folder
/// as 1.36.5 left it.
pub fn ask(launch: &LaunchArgs, folder: PathBuf) -> ! {
    languages::load_from(&folder.join(languages::DIR));
    rox_i18n::set_locale(refusal::language_in(&folder).as_deref());
    let question = Question::for_build(updates::CURRENT);

    // Before the claim, which leaves its socket behind on an exit that skips the app's quit.
    if no_window::check().is_some() {
        eprintln!("{}", question.without_window(&folder));
        std::process::exit(1);
    }

    // A launch handed to a running rox never asks: that rox is asking already, or holds the
    // folder as rox 2's.
    let Some(instance) = single_instance::claim(launch) else {
        std::process::exit(0);
    };

    let failed = Rc::new(Cell::new(false));
    let app = no_window::start_platform(Application::new).with_assets(Assets);
    app.run({
        let failed = failed.clone();
        move |cx: &mut App| {
            cx.on_window_closed(|cx| cx.quit()).detach();

            // A second launch gets this window raised, never a wait on a rox that can't answer.
            single_instance::serve_asking(instance, raise, cx);
            open(question, folder, failed, cx);
        }
    });

    std::process::exit(i32::from(failed.get()));
}

fn raise(cx: &mut App) {
    if let Some(window) = cx.windows().first() {
        window
            .update(cx, |_, window, _| window.activate_window())
            .ok();
    }
}

/// Room for the longest locale's text and a release candidate's extra line.
const HEIGHT: f32 = 372.;

fn open(question: Question, folder: PathBuf, failed: Rc<Cell<bool>>, cx: &mut App) {
    refusal::prepare(cx);

    let bounds = Bounds::centered(None, size(px(refusal::WIDTH), px(HEIGHT)), cx);
    let title = || SharedString::new_static(refusal::WINDOW_TITLE);

    let opened = panel::try_open_fixed_window(cx, title, bounds, move |_, cx| {
        cx.new(|_| ConsentView {
            question,
            folder,
            converting: false,
            refused: None,
            failed,
        })
    });
    if let Err(e) = opened {
        eprintln!("{}", no_window::window_failed(&format!("{e:#}")));
        cx.quit();
    }
}

struct ConsentView {
    question: Question,
    folder: PathBuf,
    converting: bool,
    refused: Option<Refusal>,
    failed: Rc<Cell<bool>>,
}

impl ConsentView {
    fn convert(&mut self, cx: &mut Context<Self>) {
        if self.converting {
            return;
        }
        self.converting = true;

        match adopt::take_over(&self.folder) {
            Ok(()) => {
                // Logged here: the launch that follows finds a folder that's already rox 2's.
                logging::init();
                log::info!("data folder: adopted what rox {LAST_V1} left");
                log::logger().flush();

                restart(cx);
            }

            Err(e) => {
                let refusal = Refusal::from(e);
                eprintln!("{}", refusal.lines(&self.folder));

                self.refused = Some(refusal);
                self.failed.set(true);
                cx.notify();
            }
        }
    }
}

/// Every argument goes along: a `--portable` dropped here would send the next launch to another
/// folder. The exec closes the claim's socket, and the new launch binds over the file it leaves.
#[cfg(unix)]
fn restart(cx: &mut App) {
    use std::os::unix::process::CommandExt as _;

    match std::env::current_exe() {
        Ok(exe) => {
            let err = std::process::Command::new(exe)
                .args(std::env::args_os().skip(1))
                .exec();
            log::error!("data folder: restarting after the takeover failed: {err}");
        }

        Err(e) => log::error!("data folder: can't locate the running executable: {e}"),
    }

    // Waits for this process to exit, so the claim is free when the next one starts.
    updater::relaunch(cx);
}

/// Waits for this process to exit, so the claim is free when the next one starts.
#[cfg(not(unix))]
fn restart(cx: &mut App) {
    updater::relaunch(cx);
}

impl Render for ConsentView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(refusal) = &self.refused {
            return refusal::page(refusal, &self.folder);
        }

        let steps = self.question.steps().map(|(icon, text)| {
            div()
                .flex()
                .items_start()
                .gap(tokens::SPACE_SM)
                .child(
                    svg()
                        .path(icon)
                        .size(px(14.))
                        .mt(px(3.))
                        .flex_none()
                        .text_color(palette::accent()),
                )
                .child(div().flex_1().min_w_0().child(text))
        });

        let body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .child(refusal::paragraph(self.question.lead()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_SM)
                    .p(tokens::SPACE_MD)
                    .rounded(tokens::RADIUS)
                    .border_1()
                    .border_color(palette::border())
                    .bg(palette::bg_panel())
                    .children(steps),
            )
            .children(self.question.candidate().map(refusal::paragraph));

        let buttons = [
            dialog_button(rox_i18n::t!("launch-refused-quit"), false, |_, _, cx| {
                cx.quit()
            }),
            dialog_button(
                rox_i18n::t!("launch-consent-convert"),
                true,
                cx.listener(|this, _, _, cx| this.convert(cx)),
            ),
        ];

        refusal::layout(
            self.question.title(),
            body.into_any_element(),
            &self.folder,
            buttons.map(IntoElement::into_any_element),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::startup::adopt::{Newer, Older};

    #[test]
    fn only_the_folder_1_36_5_left_asks() {
        assert!(asks(&Shape::LastV1));

        for shape in [
            Shape::Fresh,
            Shape::Adopted,
            Shape::Older(Older::Unstamped),
            Shape::Older(Older::Stamped("1.36.4".into())),
            Shape::Older(Older::PreSplit),
            Shape::Older(Older::Database(30)),
            Shape::Newer(Newer::Database(40)),
            Shape::Newer(Newer::Format(2)),
        ] {
            assert!(!asks(&shape), "{shape:?}");
        }
    }

    #[test]
    fn a_release_candidate_says_so() {
        rox_i18n::pin_thread_locale("en-CA");

        let release = Question::for_build("2.0.0").body();
        let candidate = Question::for_build("2.0.0-rc.3").body();

        assert_eq!(release.len(), 3);
        assert_eq!(candidate.len(), 4);
        assert_eq!(candidate[..3], release[..]);
        assert_eq!(candidate[3].as_ref(), "This is a release candidate.");
    }

    #[test]
    fn the_backup_comes_before_the_conversion() {
        rox_i18n::pin_thread_locale("en-CA");

        let body = Question::for_build("2.0.0").body();

        assert!(
            body[0].starts_with(&format!("v{LAST_V1} last used")),
            "{body:?}"
        );
        assert!(body[1].contains(&format!("backup/{LAST_V1}")), "{body:?}");
    }

    #[test]
    fn without_a_window_it_prints_the_question_and_changes_nothing() {
        rox_i18n::pin_thread_locale("en-CA");

        let text = Question::for_build("2.0.0").without_window(Path::new("/d/rox"));
        let lines: Vec<&str> = text.lines().collect();

        assert_eq!(lines[0], "Convert this data for rox v2?");
        assert_eq!(lines[4], "Data folder: /d/rox");
        assert_eq!(
            lines[5],
            "rox needs a window to ask this. Nothing was changed."
        );
        assert_eq!(lines.len(), 6);

        let candidate = Question::for_build("2.0.0-rc.1").without_window(Path::new("/d/rox"));
        assert_eq!(
            candidate.lines().nth(4),
            Some("This is a release candidate.")
        );
    }
}
