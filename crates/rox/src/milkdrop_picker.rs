//! The Milkdrop preset picker: the preset browser over whatever opened it,
//! the backdrop or a Milkdrop panel. A click puts the preset up on the host
//! at once, so the preview is the real thing. One window at a time: opening
//! for another host retargets it.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, Entity, EntityId, Global, Subscription, WeakEntity, Window, WindowHandle,
    div, prelude::*, size,
};
use gpui_component::{Root, Sizable as _};

use rox_core::settings::{self as core_settings, MilkdropPickerWindowState, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel;
use rox_panel_api::preset_browser::{
    BrowserEvent, PresetBrowser, PresetHost, Scan, add_preset_folder, misses_texture, note_lines,
    open_presets_folder, open_textures_folder, preset_label, skipped_archive, skipped_line,
};
use rox_panel_kit::ui as settings_ui;

struct OpenPicker {
    handle: WindowHandle<Root>,
    view: WeakEntity<PickerWindow>,
}

impl Global for OpenPicker {}

/// The widest the empty state's text runs, so it reads as a paragraph in a
/// picker dragged wide.
const EMPTY_W: gpui::Pixels = gpui::px(420.);

/// The picker's window while it's open.
pub(crate) fn window(cx: &App) -> Option<gpui::AnyWindowHandle> {
    cx.try_global::<OpenPicker>()
        .filter(|open| open.view.upgrade().is_some())
        .map(|open| open.handle.into())
}

/// Deferred: a panel's menu action runs inside the workspace's update, and
/// reading the front workspace for the tint mid-update would panic.
pub fn open(host: Box<dyn PresetHost>, cx: &mut App) {
    cx.defer(move |cx| open_now(host, cx));
}

fn open_now(host: Box<dyn PresetHost>, cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenPicker>()
        && let Some(view) = open.view.upgrade()
    {
        let handle = open.handle;
        view.update(cx, |this, cx| this.retarget(host, cx));
        handle
            .update(cx, |_, window, _| window.activate_window())
            .ok();
        return;
    }
    open_fresh_with(host, cx);
}

fn open_fresh_with(host: Box<dyn PresetHost>, cx: &mut App) {
    let player =
        rox_panel_api::windows::front_workspace(cx).map(|(_, state)| state.player.entity_id());
    let min = settings_ui::MIN_SIZE;
    let saved = Settings::load().windows.milkdrop_picker;
    let (width, height) = saved
        .filter(|s| s.width >= f32::from(min.width) && s.height >= f32::from(min.height))
        .map(|s| (s.width, s.height))
        .unwrap_or((560., 640.));
    let switches = saved.unwrap_or_default();
    let bounds = Bounds::centered(None, size(gpui::px(width), gpui::px(height)), cx);
    let built: Rc<RefCell<Option<WeakEntity<PickerWindow>>>> = Rc::new(RefCell::new(None));
    let handle = rox_panel_api::panel::open_child_window(
        cx,
        || rox_i18n::t!("milkdrop-picker-title"),
        bounds,
        Some(min),
        {
            let built = built.clone();
            move |window, cx| {
                let view = cx.new(|cx| PickerWindow::new(host, player, switches, window, cx));
                *built.borrow_mut() = Some(view.downgrade());
                view
            }
        },
    );
    let view = built.borrow_mut().take();
    if let Some(view) = view {
        cx.set_global(OpenPicker { handle, view });
    }
}

struct PickerWindow {
    host: Box<dyn PresetHost>,
    browser: Entity<PresetBrowser>,
    /// None themes to the base palette.
    player: Option<EntityId>,
    /// The lists edit and the host's scan the presets were last handed in
    /// at, so it happens on change.
    seen: Option<(u64, u64)>,
    /// Where the host's walk stood at the last render.
    scan: Scan,
    /// The folders the last walk was asked for over. An edit to them from any
    /// window asks for another.
    roots: Vec<PathBuf>,
    /// The host is asked for another walk on the next render.
    stale: bool,
    /// The host went away; the next render closes the window.
    orphaned: bool,
    _browser_events: Subscription,
    _activation: Subscription,
    _host_events: Vec<Subscription>,
}

impl PickerWindow {
    fn new(
        host: Box<dyn PresetHost>,
        player: Option<EntityId>,
        switches: MilkdropPickerWindowState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // The OS close button never runs remove_window, so the size persists here.
        // The switches write as they flip, so this edits the entry in place.
        window.on_window_should_close(cx, |window, _| {
            let frame = window.window_bounds().get_bounds();
            Settings::update(move |s| {
                let saved = s
                    .windows
                    .milkdrop_picker
                    .get_or_insert_with(MilkdropPickerWindowState::default);
                saved.width = frame.size.width.into();
                saved.height = frame.size.height.into();
            });
            true
        });
        let browser = cx.new(|cx| {
            let mut browser = PresetBrowser::new(None, window, cx);
            browser.set_thumbs(rox_panels::milkdrop::thumbnails(), cx);
            browser.set_favorites_only(switches.favorites_only, cx);
            browser.set_nested(switches.nested, cx);
            browser
        });
        let _browser_events =
            cx.subscribe(&browser, |this, _, event: &BrowserEvent, cx| match event {
                BrowserEvent::Pick(path) => {
                    this.host.pick(path.clone(), cx);
                    cx.notify();
                }
                BrowserEvent::Switched {
                    favorites_only,
                    nested,
                } => {
                    let (favorites_only, nested) = (*favorites_only, *nested);
                    Settings::update(move |s| {
                        let saved = s
                            .windows
                            .milkdrop_picker
                            .get_or_insert_with(MilkdropPickerWindowState::default);
                        saved.favorites_only = favorites_only;
                        saved.nested = nested;
                    });
                }
            });
        // Presets get dropped into the folder from a file manager while this
        // window sits open, so coming back to it is when to look again.
        let _activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.stale = true;
                cx.notify();
            }
        });
        let _host_events = Self::watch(&*host, cx);
        PickerWindow {
            host,
            browser,
            player,
            seen: None,
            scan: Scan::default(),
            roots: core_settings::milkdrop_scan_roots(),
            stale: true,
            orphaned: false,
            _browser_events,
            _activation,
            _host_events,
        }
    }

    fn watch(host: &dyn PresetHost, cx: &mut Context<Self>) -> Vec<Subscription> {
        let wake = cx.entity().downgrade();
        let gone = cx.entity().downgrade();
        host.watch(
            Rc::new(move |cx: &mut App| {
                wake.update(cx, |_, cx| cx.notify()).ok();
            }),
            Rc::new(move |cx: &mut App| {
                gone.update(cx, |this, cx| {
                    this.orphaned = true;
                    cx.notify();
                })
                .ok();
            }),
            cx,
        )
    }

    /// The browser keeps its filter and folds across a retarget.
    fn retarget(&mut self, host: Box<dyn PresetHost>, cx: &mut Context<Self>) {
        self._host_events = Self::watch(&*host, cx);
        self.host = host;
        self.seen = None;
        self.stale = true;
        self.orphaned = false;
        cx.notify();
    }

    fn follow_host(&mut self, cx: &mut Context<Self>) {
        let roots = core_settings::milkdrop_scan_roots();
        if self.roots != roots {
            self.roots = roots;
            self.stale = true;
        }
        if self.stale {
            self.stale = false;
            self.host.rescan(cx);
        }

        // The walk comes back on a later frame and moves the generation.
        self.scan = self.host.scan(cx);
        let seen = (core_settings::milkdrop_gen(), self.scan.generation);
        if self.seen != Some(seen) {
            self.seen = Some(seen);
            let presets = self.host.presets(cx);
            self.browser
                .update(cx, |browser, cx| browser.set_presets(&presets, cx));
        }
        let current = self.host.current(cx);
        self.browser
            .update(cx, |browser, cx| browser.set_current(current, cx));
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let current = self.host.current(cx);
        let has_current = current.is_some();
        let nothing_listed = self.browser.read(cx).total() == 0;
        let showing = current
            .as_deref()
            .map(preset_label)
            .map(gpui::SharedString::from)
            .unwrap_or_else(|| rox_i18n::t!("milkdrop-no-preset"));
        let reveal = current.clone();
        // What the preset that's up runs without, said once it has loaded.
        let notes = current
            .as_deref()
            .map(rox_panels::milkdrop::notes)
            .unwrap_or_default();
        let noted = note_lines(&notes);
        let starred = current
            .as_deref()
            .is_some_and(core_settings::is_milkdrop_favorite);
        let star = current.clone();
        let favorite = div()
            .id("milkdrop-picker-favorite")
            .flex_none()
            .when(has_current, |star| star.cursor_pointer())
            .child(
                gpui_component::Icon::default()
                    .path(if starred {
                        icons::STAR_FILLED
                    } else {
                        icons::STAR
                    })
                    .small()
                    .text_color(if starred {
                        palette::accent()
                    } else if has_current {
                        palette::text_muted()
                    } else {
                        palette::text_faint()
                    }),
            )
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |_, _, _, cx| {
                    if let Some(path) = star.as_deref() {
                        let on = !core_settings::is_milkdrop_favorite(path);
                        core_settings::set_milkdrop_favorite(path, on);
                        cx.notify();
                    }
                }),
            );
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_b_1()
            .border_color(palette::border())
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!(
                        "milkdrop-picker-host",
                        host = self.host.title(cx).to_string()
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(favorite)
                    .child(div().flex_1().min_w_0().truncate().child(showing))
                    .child(settings_ui::small_button(
                        rox_i18n::t!("milkdrop-random"),
                        icons::SHUFFLE,
                        nothing_listed,
                        cx.listener(|this, _, _, cx| {
                            this.host.random(cx);
                            cx.notify();
                        }),
                    ))
                    .child(settings_ui::small_button(
                        rox_i18n::t!("milkdrop-reveal-short"),
                        icons::EXTERNAL_LINK,
                        !has_current,
                        move |_, _, cx| {
                            if let Some(path) = reveal.as_deref() {
                                rox_core::desktop::reveal_path(
                                    cx,
                                    "milkdrop picker: reveal preset",
                                    path,
                                );
                            }
                        },
                    )),
            )
            .when(!noted.is_empty(), |header| {
                header.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(tokens::SPACE_SM)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .children(noted),
                        )
                        // The one note a file in a folder fixes.
                        .when(misses_texture(&notes), |row| {
                            row.child(settings_ui::small_button(
                                rox_i18n::t!("milkdrop-open-textures"),
                                icons::FOLDER,
                                false,
                                |_, _, cx| open_textures_folder(cx),
                            ))
                        }),
                )
            })
    }

    /// What the last walk passed over, and what to do about an archive.
    fn skipped(&self) -> Vec<gpui::SharedString> {
        let mut lines: Vec<gpui::SharedString> =
            skipped_line(&self.scan.skipped).into_iter().collect();
        if skipped_archive(&self.scan.skipped) {
            lines.push(rox_i18n::t!("milkdrop-skipped-archive"));
        }
        lines
    }

    /// The two ways presets get in: the folder rox always looks in, and a
    /// folder of the user's own. The whole list, with its counts and Remove,
    /// is one place only: Manage Folders opens Settings on it.
    fn folder_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .gap(tokens::SPACE_XS)
            .child(settings_ui::small_button(
                rox_i18n::t!("milkdrop-manage-folders"),
                icons::SETTINGS,
                false,
                |_, window, cx| {
                    rox_panel_api::panel_settings::open_app_search(
                        "settings-page-appearance",
                        rox_i18n::t!("milkdrop-roots"),
                        window,
                        cx,
                    );
                },
            ))
            .child(settings_ui::small_button(
                rox_i18n::t!("milkdrop-open-folder"),
                icons::FOLDER,
                false,
                |_, _, cx| open_presets_folder(cx),
            ))
            .child(settings_ui::small_button(
                rox_i18n::t!("milkdrop-add-root"),
                icons::FOLDER_PLUS,
                false,
                cx.listener(|_, _, window, cx| add_preset_folder(window, cx)),
            ))
    }

    fn empty(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_MD);

        // Until the first walk is back, an empty list isn't an answer.
        if self.scan.pending {
            return body.child(
                div()
                    .text_color(palette::text_faint())
                    .child(rox_i18n::t!("milkdrop-scanning")),
            );
        }

        let note = |line: gpui::SharedString| {
            div()
                .max_w(EMPTY_W)
                .text_center()
                .text_xs()
                .text_color(palette::text_muted())
                .child(line)
        };
        body.child(div().child(rox_i18n::t!("milkdrop-empty")))
            .child(note(rox_i18n::t!("milkdrop-empty-picker")))
            .child(note(rox_i18n::t!("milkdrop-packs-hint")))
            .children(self.skipped().into_iter().map(note))
            .child(self.folder_buttons(cx))
    }

    /// Under the list: what the walk left out of it, and the way to more.
    /// The note gets the window's width to itself, since beside the buttons
    /// German runs to five lines.
    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_t_1()
            .border_color(palette::border())
            .children(self.skipped().into_iter().map(|line| {
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(line)
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .child(self.folder_buttons(cx)),
            )
    }
}

impl Render for PickerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.orphaned {
            window.remove_window();
            return div().into_any_element();
        }
        self.follow_host(cx);
        let player = self.player.unwrap_or_else(|| cx.entity().entity_id());
        palette::note_focus(player, window.is_window_active(), cx);
        let empty = self.browser.read(cx).total() == 0;
        // Build inside the closure: anything built before it reads the untinted palette.
        panel::window_body(player, || {
            let header = self.header(cx);
            let body = if empty {
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.empty(cx))
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_h_0()
                    .p(tokens::SPACE_MD)
                    .child(self.browser.clone())
                    .into_any_element()
            };
            let footer = (!empty).then(|| self.footer(cx));
            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .child(header)
                .child(body)
                .children(footer)
                .into_any_element()
        })
        .into_any_element()
    }
}
