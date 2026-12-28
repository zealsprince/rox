//! The one place rox offers to download ffmpeg. It says what comes from where before anything
//! is fetched.

pub mod job;

use std::path::PathBuf;

use gpui::{
    App, Bounds, Context, Div, FocusHandle, Global, KeyBinding, PathPromptOptions, SharedString,
    Window, WindowHandle, actions, div, prelude::*, px, relative, size,
};
use gpui_component::Root;

use rox_core::fmt::fmt_bytes;
use rox_core::settings::Settings;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel;
use rox_panel_kit::ui::{footer_buttons, small_button, window_footer};
use rox_services::ffmpeg;
use rox_services::ffmpeg::download::{self, Build, Failed, Packager};

actions!(ffmpeg_setup, [Cancel]);

const CONTEXT: &str = "FfmpegSetup";

pub fn bindings() -> Vec<KeyBinding> {
    vec![KeyBinding::new("escape", Cancel, Some(CONTEXT))]
}

struct OpenSetup(WindowHandle<Root>);

impl Global for OpenSetup {}

pub fn open(cx: &mut App) {
    cx.defer(open_now);
}

fn open_now(cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenSetup>() {
        let handle = open.0;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
    }

    let player =
        rox_panel_api::windows::front_workspace(cx).map(|(_, state)| state.player.entity_id());
    let bounds = Bounds::centered(None, size(px(520.), px(300.)), cx);
    let handle = panel::open_child_window(
        cx,
        || rox_i18n::t!("ffmpeg-setup-title"),
        bounds,
        Some(size(px(400.), px(260.))),
        move |window, cx| {
            cx.new(|cx| {
                let focus = cx.focus_handle();
                window.focus(&focus);
                SetupWindow {
                    player,
                    focus,
                    picked: Picked::Nothing,
                }
            })
        },
    );
    cx.set_global(OpenSetup(handle));
}

enum Picked {
    Nothing,
    Testing,
    Refused(String),
}

struct SetupWindow {
    player: Option<gpui::EntityId>,
    focus: FocusHandle,
    picked: Picked,
}

impl SetupWindow {
    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "ffmpeg setup: choose a file",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            },
        );

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };

            this.update(cx, |this, cx| this.test(path, cx)).ok();
        })
        .detach();
    }

    /// Only a file that runs becomes the setting.
    fn test(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.picked = Picked::Testing;
        job::forget_failure(cx);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let binary = path.to_string_lossy().into_owned();
            let answer = cx
                .background_executor()
                .spawn({
                    let binary = binary.clone();
                    async move { ffmpeg::test_file(&binary) }
                })
                .await;

            this.update(cx, |this, cx| {
                this.picked = match answer {
                    Ok(_) => {
                        Settings::update(move |s| s.convert.ffmpeg = binary);
                        cx.refresh_windows();
                        Picked::Nothing
                    }
                    Err(reason) => Picked::Refused(reason),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn body(&self, build: Option<&'static Build>, cx: &App) -> Div {
        let about = div().child(rox_i18n::t!("ffmpeg-setup-about"));
        let body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .child(about.child(div().child(standing())));

        let body = match build {
            Some(build) => body.child(facts(build)),
            None => body.child(rox_i18n::t!("ffmpeg-setup-no-build")),
        };

        if let Some(running) = job::progress(cx) {
            let line = match running.stopping() {
                true => rox_i18n::t!("settings-common-stopping"),
                false => rox_i18n::t!(
                    "ffmpeg-setup-downloading",
                    done = fmt_bytes(running.done()),
                    total = fmt_bytes(build.map_or(0, |build| build.bytes))
                ),
            };
            return body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_XS)
                    .child(bar(running.fraction()))
                    .child(line),
            );
        }

        let refused = |line: SharedString| div().text_color(palette::tone_bad()).child(line);
        match &self.picked {
            Picked::Testing => body.child(rox_i18n::t!("ffmpeg-setup-testing")),

            Picked::Refused(reason) => body.child(
                refused(rox_i18n::t!("settings-integrations-ffmpeg-fail-title")).child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(reason.clone()),
                ),
            ),

            Picked::Nothing => match job::last_failure(cx) {
                Some(failed) => body.child(refused(failure_line(&failed))),
                None => body,
            },
        }
    }

    fn footer(&self, ready: bool, build: Option<&'static Build>, cx: &mut Context<Self>) -> Div {
        let running = job::progress(cx);
        let buttons = if let Some(running) = running {
            footer_buttons().child(small_button(
                rox_i18n::t!("settings-common-stop"),
                icons::STOP,
                running.stopping(),
                |_, _, cx| job::stop(cx),
            ))
        } else if ready {
            footer_buttons().child(small_button(
                rox_i18n::t!("settings-common-done"),
                icons::CHECK,
                false,
                |_, window, _| window.remove_window(),
            ))
        } else {
            let busy = matches!(self.picked, Picked::Testing);
            footer_buttons()
                .when_some(build, |buttons, build| {
                    buttons.child(small_button(
                        rox_i18n::t!("settings-common-download"),
                        icons::DOWNLOAD,
                        busy,
                        cx.listener(move |this, _, _, cx| {
                            this.picked = Picked::Nothing;
                            job::start(build, cx);
                            cx.notify();
                        }),
                    ))
                })
                .child(small_button(
                    rox_i18n::t!("ffmpeg-setup-choose"),
                    icons::FOLDER,
                    busy,
                    cx.listener(|this, _, window, cx| this.choose(window, cx)),
                ))
                .child(small_button(
                    rox_i18n::t!("settings-common-cancel"),
                    icons::CLOSE,
                    false,
                    |_, window, _| window.remove_window(),
                ))
        };

        window_footer().child(div()).child(buttons)
    }
}

/// Why there's no ffmpeg to use: none on this computer, or the one that's set doesn't run.
fn standing() -> SharedString {
    let set = Settings::load().convert.ffmpeg.trim().to_string();
    match set.is_empty() {
        true => rox_i18n::t!("ffmpeg-setup-missing"),
        false => rox_i18n::t!("ffmpeg-setup-set-path", path = set),
    }
}

fn failure_line(failed: &Failed) -> SharedString {
    match failed {
        Failed::WrongFile => rox_i18n::t!("ffmpeg-setup-wrong-file"),

        Failed::WontRun(_) => rox_i18n::t!("ffmpeg-setup-wont-run"),

        Failed::Other(reason) => rox_i18n::t!("ffmpeg-setup-failed", reason = reason.clone()),

        Failed::Cancelled => SharedString::default(),
    }
}

fn facts(build: &Build) -> Div {
    let host = build.packager.host();
    let from = match build.packager {
        Packager::Imageio => rox_i18n::t!("ffmpeg-setup-from-imageio", host = host),
        Packager::MartinRiedl => rox_i18n::t!("ffmpeg-setup-from-riedl", host = host),
    };

    let facts = [
        (
            rox_i18n::t!("ffmpeg-setup-label-download"),
            rox_i18n::t!(
                "ffmpeg-setup-download",
                version = build.version,
                size = fmt_bytes(build.bytes),
                disk = fmt_bytes(build.unpacked)
            ),
        ),
        (rox_i18n::t!("ffmpeg-setup-label-from"), from),
        (
            rox_i18n::t!("ffmpeg-setup-label-license"),
            rox_i18n::t!("ffmpeg-setup-license"),
        ),
        (
            rox_i18n::t!("ffmpeg-setup-label-folder"),
            download::dir().display().to_string().into(),
        ),
    ];

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .children(facts.into_iter().map(|(label, value)| {
            div()
                .flex()
                .flex_row()
                .gap(tokens::SPACE_SM)
                .child(
                    div()
                        .flex_none()
                        .w(px(100.))
                        .text_color(palette::text_muted())
                        .child(label),
                )
                .child(div().flex_1().min_w_0().child(value))
        }))
}

fn bar(fraction: f32) -> Div {
    div()
        .h(px(4.))
        .w_full()
        .rounded(px(2.))
        .bg(palette::bg_root())
        .child(
            div()
                .h_full()
                .rounded(px(2.))
                .w(relative(fraction.clamp(0.0, 1.0)))
                .bg(palette::accent()),
        )
}

impl Render for SetupWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.unwrap_or_else(|| cx.entity().entity_id());
        palette::note_focus(player, window.is_window_active(), cx);

        let build = Build::here();
        let ready = job::progress(cx).is_none() && ffmpeg::available();
        let body = match ready {
            true => div().child(rox_i18n::t!("ffmpeg-setup-ready")),
            false => self.body(build, cx),
        };
        let footer = self.footer(ready, build, cx);

        panel::window_body(player, || {
            div()
                .size_full()
                .track_focus(&self.focus)
                .key_context(CONTEXT)
                .on_action(|_: &Cancel, window, _| window.remove_window())
                .flex()
                .flex_col()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .child(
                    div()
                        .id("ffmpeg-setup")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .p(tokens::SPACE_MD)
                        .child(body),
                )
                .child(footer)
                .into_any_element()
        })
    }
}
