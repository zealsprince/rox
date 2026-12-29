use gpui::{
    App, Bounds, Context, Div, Global, MouseButton, Pixels, ScrollHandle, SharedString, Size,
    Subscription, WeakEntity, Window, WindowHandle, div, prelude::*, px, rems, size, svg,
};
use gpui_component::Root;
use gpui_component::scroll::{Scrollbar, ScrollbarShow};

use std::time::Duration;

use crate::startup::{updater, updates};
use rox_core::settings::{self, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, AppState};
use rox_panel_kit::plate;
use rox_panel_kit::ui::{SmallButton, small_button};
use rox_services::backdrop::WindowBackdrop;

const SITE: &str = "https://zealsprince.com";
const PROFILE: &str = "https://github.com/zealsprince";
const LICENSE_URL: &str = "https://www.gnu.org/licenses/";

const WINDOW_WIDTH: f32 = 960.;
const WINDOW_HEIGHT: f32 = 196.;

const MAJOR_NOTE_ROOM: f32 = 58.;

const FLOOD_WIDTH: f32 = 208.;

/// Room around the page's text, and between its blocks.
const PAGE_PAD: Pixels = px(24.);
const PAGE_GAP: Pixels = px(16.);
const LOGO_SIZE: f32 = 72.;
const WORDMARK_WIDTH: f32 = 96.;

fn window_size(major: bool) -> Size<Pixels> {
    let scale = palette::font_scale();
    let height = WINDOW_HEIGHT + if major { MAJOR_NOTE_ROOM } else { 0. };

    size(px(WINDOW_WIDTH * scale), px(height * scale))
}

/// The app font, its size and the language all change how many lines the page takes.
fn grow_to_page(scroll: &ScrollHandle, window: &mut Window) {
    let scroll = scroll.clone();

    // The overflow is known once this frame is laid out.
    window.on_next_frame(move |window, _| {
        let over = scroll.max_offset().height;
        if over < px(1.) {
            return;
        }

        let now = window.window_bounds().get_bounds().size;
        window.resize(size(now.width, now.height + over.ceil()));
    });
}

struct OpenAbout(WindowHandle<Root>);

impl Global for OpenAbout {}

struct AboutView(WeakEntity<AboutWindow>);

impl Global for AboutView {}

pub fn open(state: AppState, cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenAbout>() {
        let handle = open.0;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
    }
    let major = UpdateCheck::from_cache(&Settings::load()).is_major();
    let bounds = Bounds::centered(None, window_size(major), cx);
    let handle = rox_panel_api::panel::open_fixed_window(
        cx,
        || rox_i18n::t!("about-window-title"),
        bounds,
        move |_window, cx| {
            let about = cx.new(|cx| AboutWindow::new(state, cx));
            cx.set_global(AboutView(about.downgrade()));
            about
        },
    );
    cx.set_global(OpenAbout(handle));
}

/// Opens the window, or brings it up, and presses its Check for Updates.
pub fn open_and_check(state: AppState, cx: &mut App) {
    open(state, cx);

    let handle = cx.global::<OpenAbout>().0;
    let about = cx.global::<AboutView>().0.clone();
    handle
        .update(cx, |_, window, cx| {
            about
                .update(cx, |about, cx| about.check_for_updates(window, cx))
                .ok();
        })
        .ok();
}

enum UpdateCheck {
    Idle,
    Checking,
    UpToDate,
    Available(updates::Release),
    Failed,
}

impl UpdateCheck {
    fn from_cache(settings: &Settings) -> Self {
        match &settings.session.update_cache {
            Some(cache) => {
                let release = updates::Release::from_cache(cache);
                if release.offered(settings) {
                    UpdateCheck::Available(release)
                } else {
                    UpdateCheck::UpToDate
                }
            }
            None => UpdateCheck::Idle,
        }
    }

    fn is_major(&self) -> bool {
        matches!(self, UpdateCheck::Available(release) if release.is_major())
    }
}

struct AboutWindow {
    state: AppState,
    backdrop: WindowBackdrop,
    update_check: UpdateCheck,
    /// The confirm step before a next major, open in place of the page.
    confirming: bool,
    scroll: ScrollHandle,
    _backdrop_changed: Subscription,
}

impl AboutWindow {
    fn new(state: AppState, cx: &mut Context<Self>) -> Self {
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());

        if matches!(updater::status(), updater::Status::Downloading(_)) {
            Self::poll_update(cx);
        }
        AboutWindow {
            state,
            backdrop: WindowBackdrop::default(),
            update_check: UpdateCheck::from_cache(&Settings::load()),
            confirming: false,
            scroll: ScrollHandle::new(),
            _backdrop_changed,
        }
    }

    fn check_for_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.update_check, UpdateCheck::Checking) {
            return;
        }
        self.update_check = UpdateCheck::Checking;
        self.confirming = false;
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { updates::fetch_latest() })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.update_check = match result {
                    Ok(release) => {
                        let entry = updates::cache(&release);
                        Settings::update(move |s| s.session.update_cache = Some(entry));

                        updates::refresh_available(&Settings::load());
                        cx.refresh_windows();
                        if release.is_new() {
                            UpdateCheck::Available(release)
                        } else {
                            UpdateCheck::UpToDate
                        }
                    }
                    Err(e) => {
                        log::warn!("update check: {e}");
                        UpdateCheck::Failed
                    }
                };

                if this.update_check.is_major() {
                    window.resize(window_size(true));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn download(release: &updates::Release, cx: &mut Context<Self>) {
        if let Some(job) = updater::begin(release) {
            cx.background_executor()
                .spawn(async move { job() })
                .detach();
        }
        Self::poll_update(cx);
        cx.notify();
    }

    /// The only caller of the updater's confirmed start.
    fn download_major(&mut self, release: &updates::Release, cx: &mut Context<Self>) {
        self.confirming = false;
        if let Some(job) = updater::begin_confirmed(release) {
            cx.background_executor()
                .spawn(async move { job() })
                .detach();
        }
        Self::poll_update(cx);
        cx.notify();
    }

    fn notes_button(release: &updates::Release, cx: &mut Context<Self>) -> SmallButton {
        let url = release.url.clone();

        small_button(
            rox_i18n::t!("about-release-notes"),
            icons::EXTERNAL_LINK,
            false,
            cx.listener(move |_, _, _, cx| {
                rox_core::desktop::open_url(cx, "about: open release", &url)
            }),
        )
    }

    /// The notes of the release on offer, which stay up while it downloads and once it's ready.
    fn offered_notes(&self, cx: &mut Context<Self>) -> Option<SmallButton> {
        match &self.update_check {
            UpdateCheck::Available(release) => Some(Self::notes_button(release, cx)),
            _ => None,
        }
    }

    fn release_buttons(release: &updates::Release, cx: &mut Context<Self>) -> Vec<SmallButton> {
        let notes = Self::notes_button(release, cx);

        match release.offer() {
            // Nothing this build can install, so no link that reads as one.
            updates::Offer::Notice => vec![notes],

            _ if !updater::can_update() => {
                let url = release.url.clone();
                vec![small_button(
                    rox_i18n::t!("about-get-it"),
                    icons::EXTERNAL_LINK,
                    false,
                    cx.listener(move |_, _, _, cx| {
                        rox_core::desktop::open_url(cx, "about: open release", &url)
                    }),
                )]
            }

            updates::Offer::Bridge => vec![
                notes,
                small_button(
                    rox_i18n::t!("about-major-update", version = release.version.clone()),
                    icons::CHEVRON_RIGHT,
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.confirming = true;
                        cx.notify();
                    }),
                ),
            ],

            updates::Offer::Update => {
                let release = release.clone();
                vec![
                    notes,
                    small_button(
                        rox_i18n::t!("about-download"),
                        icons::DOWNLOAD,
                        false,
                        cx.listener(move |_, _, _, cx| Self::download(&release, cx)),
                    ),
                ]
            }
        }
    }

    fn major_step(release: &updates::Release, cx: &mut Context<Self>) -> Div {
        let version = release.version.clone();
        let major = current_major().to_string();
        let confirmed = release.clone();

        let buttons = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(small_button(
                rox_i18n::t!("about-back"),
                icons::CHEVRON_LEFT,
                false,
                cx.listener(|this, _, _, cx| {
                    this.confirming = false;
                    cx.notify();
                }),
            ))
            .child(small_button(
                rox_i18n::t!("about-major-confirm"),
                icons::DOWNLOAD,
                false,
                cx.listener(move |this, _, _, cx| this.download_major(&confirmed, cx)),
            ));

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(tokens::SPACE_MD)
            .child(
                plate::heading(
                    rox_i18n::t!("about-major-update", version = version.clone()),
                    Some(&version),
                )
                .text_size(rems(1.5)),
            )
            .child(line(rox_i18n::t!(
                "about-major-converts",
                version = version,
                major = major
            )))
            .child(line(rox_i18n::t!(
                "about-major-backup",
                current = updates::CURRENT
            )))
            .when(release.is_prerelease(), |d| {
                d.child(line(rox_i18n::t!("about-major-candidate")))
            })
            .child(buttons)
    }

    fn check_button(&self, cx: &mut Context<Self>) -> SmallButton {
        small_button(
            rox_i18n::t!("about-check-for-updates"),
            icons::REFRESH_CW,
            false,
            cx.listener(|this, _, window, cx| this.check_for_updates(window, cx)),
        )
    }

    fn poll_update(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let live = this.update(cx, |_, cx| {
                    cx.notify();
                    matches!(updater::status(), updater::Status::Downloading(_))
                });
                if !matches!(live, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }
}

fn current_major() -> u64 {
    semver::Version::parse(updates::CURRENT).map_or(0, |version| version.major)
}

fn line(text: impl Into<SharedString>) -> Div {
    div().text_color(palette::text_muted()).child(text.into())
}

fn link(text: impl Into<SharedString>, url: &'static str) -> Div {
    link_to(text, move |cx| {
        rox_core::desktop::open_url(cx, "about: open link", url)
    })
}

pub(super) fn link_to(text: impl Into<SharedString>, open: impl Fn(&mut App) + 'static) -> Div {
    div()
        .text_color(palette::accent())
        .underline()
        .cursor_pointer()
        .hover(|d| d.text_color(palette::accent_hover()))
        .on_mouse_down(MouseButton::Left, move |_, _, cx: &mut App| open(cx))
        .child(text.into())
}

fn link_end(text: impl Into<SharedString>, url: &'static str) -> Div {
    div().flex().flex_row().child(link(text, url)).child(".")
}

fn prose() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_x(px(4.))
        .text_color(palette::text_muted())
}

impl Render for AboutWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);
        grow_to_page(&self.scroll, window);

        panel::window_body(player, || {
            let (note, buttons): (Option<SharedString>, Vec<SmallButton>) = match updater::status()
            {
                updater::Status::Applied { version } => (
                    Some(rox_i18n::t!("about-version-ready", version = version)),
                    self.offered_notes(cx)
                        .into_iter()
                        .chain([small_button(
                            rox_i18n::t!("about-restart-now"),
                            icons::POWER,
                            false,
                            cx.listener(|_, _, _, cx| updater::relaunch(cx)),
                        )])
                        .collect(),
                ),
                updater::Status::Downloading(progress) => (
                    match &self.update_check {
                        UpdateCheck::Available(release) => Some(rox_i18n::t!(
                            "about-version-available",
                            version = release.version.clone()
                        )),
                        _ => None,
                    },
                    self.offered_notes(cx)
                        .into_iter()
                        .chain([small_button(
                            rox_i18n::t!(
                                "about-downloading",
                                percent = (progress.fraction() * 100.).round() as u64
                            ),
                            icons::DOWNLOAD,
                            true,
                            |_, _, _| {},
                        )])
                        .collect(),
                ),
                updater::Status::Failed { error } => (
                    Some(rox_i18n::t!("about-update-failed", error = error)),
                    match &self.update_check {
                        UpdateCheck::Available(release) => Self::release_buttons(release, cx),
                        _ => vec![self.check_button(cx)],
                    },
                ),
                updater::Status::Idle => match &self.update_check {
                    UpdateCheck::Idle => (None, vec![self.check_button(cx)]),
                    UpdateCheck::Checking => (
                        None,
                        vec![small_button(
                            rox_i18n::t!("about-checking"),
                            icons::REFRESH_CW,
                            true,
                            |_, _, _| {},
                        )],
                    ),
                    UpdateCheck::UpToDate => (
                        Some(rox_i18n::t!("about-up-to-date")),
                        vec![self.check_button(cx)],
                    ),
                    UpdateCheck::Failed => (
                        Some(rox_i18n::t!("about-check-failed")),
                        vec![self.check_button(cx)],
                    ),
                    UpdateCheck::Available(release) => (
                        Some(rox_i18n::t!(
                            "about-version-available",
                            version = release.version.clone()
                        )),
                        Self::release_buttons(release, cx),
                    ),
                },
            };

            let update_control = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .when_some(note, |d, note| d.child(line(note)))
                .children(buttons);

            let major_note = match &self.update_check {
                UpdateCheck::Available(release) if release.offer() == updates::Offer::Notice => {
                    Some(line(rox_i18n::t!(
                        "about-major-elsewhere",
                        version = release.version.clone(),
                        major = current_major().to_string()
                    )))
                }

                // A packaged install never reaches the confirm step, so the page says what it would.
                UpdateCheck::Available(release)
                    if release.offer() == updates::Offer::Bridge && !updater::can_update() =>
                {
                    Some(line(rox_i18n::t!(
                        "about-major-converts",
                        version = release.version.clone(),
                        major = current_major().to_string()
                    )))
                }

                _ => None,
            };

            // Only while nothing runs: a started download shows on the page.
            let step = match (&self.update_check, updater::status()) {
                (
                    UpdateCheck::Available(release),
                    updater::Status::Idle | updater::Status::Failed { .. },
                ) if self.confirming && release.offer() == updates::Offer::Bridge => {
                    Some(Self::major_step(release, cx))
                }
                _ => None,
            };

            let identity = div()
                .flex()
                .flex_col()
                .flex_none()
                .min_w_0()
                .gap(PAGE_GAP)
                .child(
                    plate::mono_label().child(
                        prose()
                            .child(rox_i18n::t!("about-copyright"))
                            .child(link("Andrew Lake", SITE))
                            .child(link("(@zealsprince)", PROFILE)),
                    ),
                )
                .child(
                    prose()
                        .child(rox_i18n::t!("about-license-lead"))
                        .child(link_end("GitHub", rox_core::release::REPO))
                        .child(link_to(rox_i18n::t!("about-third-party"), {
                            let state = self.state.clone();
                            move |cx| super::licenses_window::open(state.clone(), cx)
                        })),
                )
                .child(
                    prose()
                        .child(rox_i18n::t!("about-notice-lead"))
                        .child(link_end("gnu.org/licenses", LICENSE_URL)),
                )
                .children(major_note)
                .child(update_control);

            let scale = palette::font_scale();
            let flood = plate::flood()
                .flex_none()
                .w(px(FLOOD_WIDTH * scale))
                .h_full()
                .flex()
                .flex_col()
                .justify_between()
                .p(tokens::SPACE_MD)
                .child(
                    svg()
                        .path(icons::LOGO)
                        .size(px(LOGO_SIZE * scale))
                        .flex_none()
                        .text_color(palette::text_on_accent()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(tokens::SPACE_SM)
                        .child(plate::wordmark(px(WORDMARK_WIDTH * scale)))
                        .child(
                            plate::mono_label()
                                .text_color(palette::text_on_accent())
                                .child(updates::CURRENT),
                        ),
                );

            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .font_family(settings::app_font())
                .children(self.backdrop.layer(&self.state.now_art, window, cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_row()
                        .bg(palette::bg_elevated())
                        .child(flood)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .h_full()
                                .relative()
                                .child(
                                    div()
                                        .id("about-page")
                                        .size_full()
                                        .overflow_y_scroll()
                                        .track_scroll(&self.scroll)
                                        .p(PAGE_PAD)
                                        // Centred while it fits. Text that runs past the
                                        // window starts at the top, where a scroll reaches.
                                        .child(
                                            div()
                                                .min_h_full()
                                                .flex()
                                                .flex_col()
                                                .child(div().flex_1())
                                                .child(step.unwrap_or(identity))
                                                .child(div().flex_1()),
                                        ),
                                )
                                .child(
                                    div().absolute().inset_0().child(
                                        Scrollbar::vertical(&self.scroll)
                                            .scrollbar_show(ScrollbarShow::Always),
                                    ),
                                ),
                        ),
                )
                .into_any_element()
        })
    }
}
