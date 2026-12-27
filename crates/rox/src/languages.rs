//! Importing a language from a file, and taking one out again.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{AnyWindowHandle, App, PathPromptOptions, SharedString};

use rox_core::release;
use rox_core::settings::languages::{self, Added};
use rox_core::settings::{Settings, reset_language};
use rox_design::assets::icons;
use rox_i18n::import::{Refusal, Why};
use rox_panel_api::panel::Tone;
use rox_panel_api::toast::Toast;
use rox_panel_kit::PickAction;

use crate::startup::updates;

/// What the language picker offers under its list.
pub(crate) fn picker_actions() -> Vec<PickAction> {
    vec![
        PickAction {
            label: rox_i18n::t!("settings-language-import"),
            icon: icons::UPLOAD,
            run: Rc::new(|window, cx| pick(window.window_handle(), cx)),
        },
        PickAction {
            label: rox_i18n::t!("settings-language-get"),
            icon: icons::EXTERNAL_LINK,
            run: Rc::new(|_, cx| {
                // The release this rox came from, whose files match its texts.
                let page = release::release_page(&release::tag(updates::CURRENT));
                rox_core::desktop::open_url(cx, "language picker: get languages", &page);
            }),
        },
    ]
}

fn pick(origin: AnyWindowHandle, cx: &mut App) {
    let rx = rox_core::desktop::prompt_for_paths(
        cx,
        "language picker: import a language",
        PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        },
    );

    cx.spawn(async move |cx| {
        let Ok(Ok(Some(mut paths))) = rx.await else {
            return;
        };
        let Some(path) = paths.pop() else {
            return;
        };

        let file = file_name(&path);
        let read = cx
            .background_executor()
            .spawn(async move { languages::import(&path) })
            .await;

        cx.update(|cx| match read {
            Ok(added) => {
                speak(added.language.id, cx);
                added_toast(&added).post(origin, cx);
            }

            Err(refusal) => {
                log::warn!("languages: {}", refusal.describe(&file));
                Toast::new(Tone::Bad, refusal_text(&refusal))
                    .title(rox_i18n::t!(
                        "settings-workspace-import-failed",
                        file = file.as_str()
                    ))
                    .key("language-import")
                    .post(origin, cx);
            }
        })
        .ok();
    })
    .detach();
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| PathBuf::from(path).display().to_string())
}

/// Saved before it's shown: the open windows read the saved choice when the text changes.
fn speak(id: &str, cx: &mut App) {
    let language = id.to_string();
    Settings::update(move |s| s.language = Some(language));
    reset_language(Some(id), cx);
}

fn added_toast(added: &Added) -> Toast {
    let language = &added.language;
    let mut lines: Vec<String> = Vec::new();

    if language.strings < language.total {
        lines.push(
            rox_i18n::t!(
                "settings-language-added-part",
                done = language.strings as u64,
                total = language.total as u64
            )
            .to_string(),
        );
    }
    if let Some(first) = added.left_out.first() {
        let left_out = rox_i18n::t!(
            "settings-language-left-out",
            count = added.left_out.len() as u64
        );
        let first = rox_i18n::t!(
            "settings-language-left-out-first",
            line = first.line as u64,
            key = first.key.as_str(),
            reason = why_text(&first.why).to_string()
        );
        lines.push(left_out.to_string());
        lines.push(first.to_string());
    }

    let added_line = rox_i18n::t!("settings-language-added", name = language.name.as_str());
    let toast = match lines.is_empty() {
        true => Toast::new(Tone::Good, added_line),
        false => Toast::new(Tone::Good, lines.join("\n")).title(added_line),
    };

    // A translator has a line to go and look at, which takes longer than a toast stays.
    toast
        .pinned(!added.left_out.is_empty())
        .key("language-import")
}

pub(crate) fn refusal_text(refusal: &Refusal) -> SharedString {
    match refusal {
        Refusal::TooLarge { mib } => rox_i18n::t!("settings-language-too-large", mib = *mib),

        Refusal::NotText => rox_i18n::t!("settings-language-not-text"),

        Refusal::Character { line } => {
            rox_i18n::t!("settings-language-character", line = *line as u64)
        }

        Refusal::Syntax { line, reason } => rox_i18n::t!(
            "settings-language-syntax",
            line = *line as u64,
            reason = reason.as_str()
        ),

        Refusal::TooDeep { line } => rox_i18n::t!("settings-language-deep", line = *line as u64),

        Refusal::NoLanguage => rox_i18n::t!("settings-language-no-code"),

        Refusal::BadCode { code } => {
            rox_i18n::t!("settings-language-bad-code", code = code.as_str())
        }

        Refusal::Nothing => rox_i18n::t!("settings-language-nothing"),

        // The reason alone: what shows it names the file already.
        Refusal::Unreadable(reason) | Refusal::Unsaved(reason) => reason.clone().into(),
    }
}

fn why_text(why: &Why) -> SharedString {
    match why {
        Why::Variable(name) => {
            rox_i18n::t!("settings-language-why-variable", name = format!("${name}"))
        }

        Why::Reference(name) => {
            rox_i18n::t!("settings-language-why-reference", name = name.as_str())
        }

        Why::Loop => rox_i18n::t!("settings-language-why-loop"),

        Why::TooLong => rox_i18n::t!("settings-language-why-long"),

        Why::Function(name) => {
            rox_i18n::t!("settings-language-why-function", name = name.as_str())
        }

        Why::Character => rox_i18n::t!("settings-language-why-character"),

        Why::Number => rox_i18n::t!("settings-language-why-number"),

        Why::Twice => rox_i18n::t!("settings-language-why-twice"),
    }
}

/// Deletes a stored file. When its language was in use rox goes back to the system's, unless it
/// has that language built in and the file only stood in for it.
pub(crate) fn remove(file: &str, origin: AnyWindowHandle, cx: &mut App) {
    match languages::remove(file) {
        Ok(None) => cx.refresh_windows(),

        Ok(Some(id)) => {
            let built_in = rox_i18n::LOCALES.iter().any(|loc| loc.id == id);
            let mut chosen = Settings::load().language;

            if chosen.as_deref() == Some(id) && !built_in {
                chosen = None;
                Settings::update(|s| s.language = None);
            }
            reset_language(chosen.as_deref(), cx);
        }

        Err(e) => {
            log::warn!("languages: removing {file}: {e}");
            Toast::new(
                Tone::Bad,
                rox_i18n::t!(
                    "settings-language-remove-failed",
                    file = file,
                    reason = e.to_string()
                ),
            )
            .post(origin, cx);
        }
    }
}

/// One toast per stored file the start had to skip. They load before any window exists, so the
/// first window says it for all of them.
pub(crate) fn report_skipped(origin: AnyWindowHandle, cx: &mut App) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if SAID.swap(true, Ordering::Relaxed) {
        return;
    }

    for held in languages::stored() {
        if let Err(refusal) = &held.state {
            Toast::new(Tone::Bad, refusal_text(refusal))
                .title(rox_i18n::t!(
                    "settings-language-skipped",
                    file = held.file.as_str()
                ))
                .post(origin, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_reads_in_every_language() {
        let refusals = [
            Refusal::TooLarge { mib: 4 },
            Refusal::NotText,
            Refusal::Character { line: 7 },
            Refusal::Syntax {
                line: 7,
                reason: "Expected a value".into(),
            },
            Refusal::TooDeep { line: 7 },
            Refusal::NoLanguage,
            Refusal::BadCode { code: "??".into() },
            Refusal::Nothing,
        ];
        let whys = [
            Why::Variable("nope".into()),
            Why::Reference("nope".into()),
            Why::Loop,
            Why::TooLong,
            Why::Function("NUMBER".into()),
            Why::Character,
            Why::Number,
            Why::Twice,
        ];

        for loc in rox_i18n::LOCALES {
            rox_i18n::pin_thread_locale(loc.id);

            for text in refusals
                .iter()
                .map(refusal_text)
                .chain(whys.iter().map(why_text))
            {
                assert!(!text.contains("settings-language"), "{}: {text}", loc.id);
                assert!(!text.contains("{$"), "{}: {text}", loc.id);
            }
        }
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    }

    #[test]
    fn the_picker_offers_importing_and_where_to_get_one() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let labels: Vec<_> = picker_actions()
            .into_iter()
            .map(|action| action.label)
            .collect();
        assert_eq!(labels, ["Import a Language...", "Get Languages"]);
    }
}
