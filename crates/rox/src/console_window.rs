//! The console window: the app's log live, read from the in-memory ring the
//! backend also writes to stderr and the rolling file ([`rox_core::logging`]).
//! A window rather than a panel so it's reachable from any failure without
//! rearranging the workspace. The logger has no entity to observe, so a
//! light poll takes only the lines pushed since the last one.

use std::collections::VecDeque;
use std::time::{Duration, SystemTime};

use gpui::{
    AnyElement, App, Bounds, Context, Div, EntityId, FocusHandle, Global, KeyBinding,
    ListAlignment, ListOffset, ListState, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Rgba, ScrollWheelEvent, SharedString, Window, WindowHandle, actions, div, list, prelude::*, px,
    size,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::{Icon, Root, Sizable as _};
use log::Level;

use rox_core::logging;
use rox_core::settings::{LayoutSize, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel;
use rox_panel_kit::ui as settings_ui;

const POLL: Duration = Duration::from_millis(250);

const CONTEXT: &str = "Console";

/// Kept clear of the text so the thumb never sits over a message.
const LANE: Pixels = px(16.);

/// Rows laid out past the visible edge, so a scroll doesn't show them popping in.
const OVERDRAW: Pixels = px(200.);

/// What Export offers, in minutes back from now. `None` takes every line held.
const EXPORT_SPANS: [Option<u64>; 5] = [Some(1), Some(5), Some(15), Some(60), None];

actions!(console, [Copy, SelectAll]);

pub fn bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("secondary-c", Copy, Some(CONTEXT)),
        KeyBinding::new("secondary-a", SelectAll, Some(CONTEXT)),
    ]
}

struct OpenConsole(WindowHandle<Root>);

impl Global for OpenConsole {}

/// Deferred: the menu action runs inside the workspace's update, and reading
/// the front workspace for the tint mid-update would panic.
pub fn open(cx: &mut App) {
    cx.defer(open_now);
}

fn open_now(cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenConsole>() {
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
    let min = settings_ui::MIN_SIZE;
    let (width, height) = Settings::load()
        .windows
        .console
        .filter(|s| s.width >= f32::from(min.width) && s.height >= f32::from(min.height))
        .map(|s| (s.width, s.height))
        .unwrap_or((720., 480.));
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let handle = rox_panel_api::panel::open_child_window(
        cx,
        rox_i18n::t!("console-window-title"),
        bounds,
        Some(min),
        move |window, cx| cx.new(|cx| ConsoleWindow::new(player, window, cx)),
    );
    cx.set_global(OpenConsole(handle));
}

pub fn open_button() -> impl IntoElement {
    Button::new("open-console")
        .icon(Icon::default().path(icons::FILE_TEXT))
        .label(rox_i18n::t!("console-open-button"))
        .small()
        .ghost()
        .on_click(|_, _, cx| open(cx))
}

/// The shared failed-lookup state: the sanitized reason
/// ([`rox_net::providers::net_reason`]) over a button into the console.
pub fn notice(message: impl Into<SharedString>) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_MD)
        .child(
            div()
                .text_color(palette::text_faint())
                .child(message.into()),
        )
        .child(open_button())
}

struct ConsoleWindow {
    player: Option<EntityId>,
    /// Mirrors the logger's ring. `seen` is the logger's sequence after the
    /// newest line here, so line number `n` sits at `n - first()`.
    lines: VecDeque<logging::Line>,
    seen: u64,
    /// Line numbers the level toggles pass, oldest first: the list's items.
    shown: VecDeque<u64>,
    /// Anchor and head of a whole-line selection, as line numbers.
    selection: Option<(u64, u64)>,
    dragging: bool,
    /// The drag reached another line, so its release copies.
    dragged: bool,
    /// Pin to the newest line. Scrolling, selecting or grabbing the scrollbar turns it off.
    follow: bool,
    show_error: bool,
    show_warn: bool,
    show_info: bool,
    list: ListState,
    focus: FocusHandle,
}

impl ConsoleWindow {
    fn new(player: Option<EntityId>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // The OS close button never runs remove_window, so the size persists here.
        window.on_window_should_close(cx, |window, _| {
            let frame = window.window_bounds().get_bounds();
            Settings::update(move |s| {
                s.windows.console = Some(LayoutSize {
                    width: frame.size.width.into(),
                    height: frame.size.height.into(),
                });
            });
            true
        });

        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                let alive = view.update(cx, |this, cx| {
                    if logging::seq() != this.seen {
                        let (seq, fresh) = logging::since(this.seen);
                        this.take(seq, fresh);
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        let focus = cx.focus_handle();
        window.focus(&focus);

        let mut this = ConsoleWindow {
            player,
            lines: VecDeque::new(),
            seen: 0,
            shown: VecDeque::new(),
            selection: None,
            dragging: false,
            dragged: false,
            follow: true,
            show_error: true,
            show_warn: true,
            show_info: true,
            // Measuring every row once up front keeps the scrollbar honest.
            list: ListState::new(0, ListAlignment::Top, OVERDRAW).measure_all(),
            focus,
        };
        let (seq, fresh) = logging::since(0);
        this.take(seq, fresh);
        this
    }

    fn first(&self) -> u64 {
        self.seen - self.lines.len() as u64
    }

    fn line(&self, n: u64) -> &logging::Line {
        &self.lines[(n - self.first()) as usize]
    }

    /// Debug and trace pass: the backend caps at info, and no toggle shows for them.
    fn shows(&self, level: Level) -> bool {
        match level {
            Level::Error => self.show_error,
            Level::Warn => self.show_warn,
            Level::Info => self.show_info,
            Level::Debug | Level::Trace => true,
        }
    }

    /// Appends what the poll brought and drops what the ring let go. The list
    /// is spliced at both ends, so a reader scrolled back keeps their place.
    fn take(&mut self, seq: u64, fresh: Vec<logging::Line>) {
        let start = seq - fresh.len() as u64;

        // A gap means lines left the ring before we saw them, so nothing
        // held here is still in it.
        if start != self.seen {
            self.lines.clear();
            self.shown.clear();
            self.selection = None;
            self.list.reset(0);
        }

        let at = self.shown.len();
        for (n, line) in (start..).zip(fresh) {
            if self.shows(line.level) {
                self.shown.push_back(n);
            }
            self.lines.push_back(line);
        }
        self.list.splice(at..at, self.shown.len() - at);
        self.seen = seq;

        let excess = self.lines.len().saturating_sub(logging::RING_CAP);
        self.lines.drain(..excess);
        let first = self.first();
        let gone = self.shown.iter().take_while(|&&n| n < first).count();
        self.shown.drain(..gone);
        self.list.splice(0..gone, 0);

        if self.selected().is_some_and(|(low, _)| low < first) {
            self.selection = None;
        }
    }

    /// Rebuilds the list after a level toggle, keeping the top line in view
    /// when it's still shown.
    fn refilter(&mut self, cx: &mut Context<Self>) {
        let top = self
            .shown
            .get(self.list.logical_scroll_top().item_ix)
            .copied();

        let shown = (self.first()..self.seen)
            .filter(|&n| self.shows(self.line(n).level))
            .collect();
        self.shown = shown;
        self.list.reset(self.shown.len());

        if let Some(top) = top {
            self.list.scroll_to(ListOffset {
                item_ix: self.shown.partition_point(|&n| n < top),
                offset_in_item: px(0.),
            });
        }
        cx.notify();
    }

    /// The selection as an inclusive low..high range of line numbers.
    fn selected(&self) -> Option<(u64, u64)> {
        self.selection.map(|(a, b)| (a.min(b), a.max(b)))
    }

    /// The selected lines the toggles pass, or every shown line when nothing is selected.
    fn picked(&self) -> impl Iterator<Item = &logging::Line> {
        let (low, high) = self.selected().unwrap_or((0, u64::MAX));
        self.shown
            .iter()
            .filter(move |&&n| (low..=high).contains(&n))
            .map(|&n| self.line(n))
    }

    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        rox_panel_api::toast::copy(as_text(self.picked()), window, cx);
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        if let (Some(&first), Some(&last)) = (self.shown.front(), self.shown.back()) {
            self.selection = Some((first, last));
            cx.notify();
        }
    }

    /// Writes the shown lines from the last `minutes` in `rox.log`'s format.
    fn export(&mut self, minutes: Option<u64>, cx: &mut Context<Self>) {
        let cutoff =
            minutes.and_then(|m| SystemTime::now().checked_sub(Duration::from_secs(m * 60)));
        let text = as_text(
            self.shown
                .iter()
                .map(|&n| self.line(n))
                .filter(|line| cutoff.is_none_or(|cutoff| line.at >= cutoff)),
        );

        let home = dirs::home_dir().unwrap_or_default();
        let file = chrono::Local::now()
            .format("rox-%Y%m%d-%H%M%S.log")
            .to_string();
        let rx = cx.prompt_for_new_path(&home, Some(file.as_str()));
        cx.spawn(async move |_, _| {
            let Ok(Ok(Some(path))) = rx.await else {
                return;
            };
            if let Err(e) = std::fs::write(&path, text) {
                log::warn!("console: exporting to {}: {e}", path.display());
            }
        })
        .detach();
    }

    /// Shift extends from the anchor and copies the range at once. Selecting
    /// drops Follow, so the line under the pointer stays put.
    fn press(
        &mut self,
        n: u64,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus);
        self.follow = false;

        if let Some((anchor, _)) = self.selection
            && event.modifiers.shift
        {
            self.selection = Some((anchor, n));
            self.copy(window, cx);
            cx.notify();
            return;
        }

        self.selection = Some((n, n));
        self.dragging = true;
        self.dragged = false;
        cx.notify();
    }

    /// A plain click only selects, so a stray click never overwrites the clipboard.
    fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.dragging) && self.dragged {
            self.copy(window, cx);
        }
    }

    fn drag(&mut self, n: u64, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if !self.dragging {
            return;
        }

        // A release outside the window never reaches the mouse-up handlers.
        if event.pressed_button != Some(MouseButton::Left) {
            self.dragging = false;
            return;
        }

        if let Some((anchor, head)) = self.selection
            && head != n
        {
            self.selection = Some((anchor, n));
            self.dragged = true;
            cx.notify();
        }
    }

    fn toggle(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        set: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        div()
            .id(id)
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(tokens::SPACE_XS)
            .text_xs()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| set(this, cx)),
            )
            .child(settings_ui::checkbox(on))
            .child(div().text_color(palette::text_muted()).child(label))
    }

    fn export_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        Button::new("console-export")
            .icon(Icon::default().path(icons::DOWNLOAD))
            .label(rox_i18n::t!("console-export"))
            .small()
            .ghost()
            .dropdown_menu(move |mut menu, _, _| {
                for minutes in EXPORT_SPANS {
                    let label = match minutes {
                        Some(m) => rox_i18n::t!("console-export-minutes", minutes = m),
                        None => rox_i18n::t!("console-export-all"),
                    };
                    let this = weak.clone();
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                        if let Some(this) = this.upgrade() {
                            this.update(cx, |this, cx| this.export(minutes, cx));
                        }
                    }));
                }
                menu
            })
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let count = self.shown.len();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .flex_none()
            .border_b_1()
            .border_color(palette::border())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("console-line-count", count = count as u64)),
            )
            .child(self.toggle(
                "console-error",
                rox_i18n::t_static("console-filter-error"),
                self.show_error,
                |this, cx| {
                    this.show_error = !this.show_error;
                    this.refilter(cx);
                },
                cx,
            ))
            .child(self.toggle(
                "console-warn",
                rox_i18n::t_static("console-filter-warn"),
                self.show_warn,
                |this, cx| {
                    this.show_warn = !this.show_warn;
                    this.refilter(cx);
                },
                cx,
            ))
            .child(self.toggle(
                "console-info",
                rox_i18n::t_static("console-filter-info"),
                self.show_info,
                |this, cx| {
                    this.show_info = !this.show_info;
                    this.refilter(cx);
                },
                cx,
            ))
            .child(self.toggle(
                "console-follow",
                rox_i18n::t_static("console-follow"),
                self.follow,
                |this, cx| {
                    this.follow = !this.follow;
                    cx.notify();
                },
                cx,
            ))
            .child(settings_ui::small_button(
                rox_i18n::t!("console-copy"),
                icons::COPY,
                false,
                cx.listener(|this, _, window, cx| this.copy(window, cx)),
            ))
            .child(self.export_button(cx))
            .child(settings_ui::small_button(
                rox_i18n::t!("console-reveal"),
                icons::FILE_TEXT,
                false,
                cx.listener(|_, _, _, cx| {
                    cx.reveal_path(&logging::log_path());
                }),
            ))
            .child(settings_ui::small_button(
                rox_i18n::t!("console-clear"),
                icons::TRASH,
                false,
                cx.listener(|this, _, _, cx| {
                    // The ring empties without moving the sequence, so `seen` stays.
                    logging::clear();
                    this.lines.clear();
                    this.shown.clear();
                    this.selection = None;
                    this.list.reset(0);
                    cx.notify();
                }),
            ))
    }

    fn row(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(&n) = self.shown.get(ix) else {
            return div().into_any_element();
        };
        let line = self.line(n);
        let selected = self
            .selected()
            .is_some_and(|(low, high)| (low..=high).contains(&n));

        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(tokens::SPACE_SM)
            .pl(tokens::SPACE_MD)
            .pr(tokens::SPACE_MD + LANE)
            .w_full()
            .py(px(1.))
            .text_xs()
            .cursor_text()
            .when(selected, |d| d.bg(palette::alpha(palette::accent(), 0x26)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // The body's own mouse down clears the selection.
                    cx.stop_propagation();
                    this.press(n, event, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                this.drag(n, event, cx);
            }))
            .child(
                div()
                    .flex_none()
                    .text_color(palette::text_faint())
                    .child(SharedString::from(line.time.clone())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(level_color(line.level))
                    .child(SharedString::from(line.message.clone())),
            )
            .into_any_element()
    }

    fn body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.shown.is_empty() {
            let empty = if self.lines.is_empty() {
                rox_i18n::t!("console-empty-none")
            } else {
                rox_i18n::t!("console-empty-filtered")
            };
            return div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .child(div().text_color(palette::text_faint()).child(empty))
                .into_any_element();
        }

        // Past the last item, the layout walks back up to fill the view from
        // the newest line. It runs every frame while Follow is on, so both
        // gestures below drop Follow before the view moves.
        if self.follow {
            self.list.scroll_to(ListOffset {
                item_ix: self.shown.len(),
                offset_in_item: px(0.),
            });
        }

        let stop_drag = |this: &mut Self,
                         _: &gpui::MouseUpEvent,
                         window: &mut Window,
                         cx: &mut Context<Self>| {
            this.release(window, cx);
        };

        // Fills what the toolbar leaves. size_full here is a whole window tall and
        // pushes the tail of the log off the bottom.
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .relative()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    if this.selection.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(stop_drag))
            .on_mouse_up_out(MouseButton::Left, cx.listener(stop_drag))
            // The list scrolls first in this dispatch, then the pin drops, or
            // the notch is yanked back.
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                if !this.follow || event.delta.pixel_delta(window.line_height()).y == px(0.) {
                    return;
                }
                this.follow = false;
                cx.notify();
            }))
            .child(
                list(
                    self.list.clone(),
                    cx.processor(|this, ix: usize, _, cx| this.row(ix, cx)),
                )
                .size_full()
                .py(tokens::SPACE_MD),
            )
            .child(
                // Only a grab on the bar's lane drops Follow. Capture phase, because the bar
                // stops propagation on its own mouse down.
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(LANE)
                    .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        if event.button != MouseButton::Left || !this.follow {
                            return;
                        }
                        this.follow = false;
                        cx.notify();
                    }))
                    .child(Scrollbar::vertical(&self.list)),
            )
            .into_any_element()
    }
}

impl Render for ConsoleWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.unwrap_or_else(|| cx.entity().entity_id());
        palette::note_focus(player, window.is_window_active(), cx);
        let toolbar = self.toolbar(cx);
        let body = self.body(cx);
        let focus = self.focus.clone();
        panel::window_body(player, || {
            div()
                .size_full()
                .flex()
                .flex_col()
                .track_focus(&focus)
                .key_context(CONTEXT)
                .on_action(cx.listener(|this, _: &Copy, window, cx| this.copy(window, cx)))
                .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .child(toolbar)
                .child(body)
                .into_any_element()
        })
    }
}

fn as_text<'a>(lines: impl Iterator<Item = &'a logging::Line>) -> String {
    let mut out = String::new();
    for line in lines {
        out.push_str(&line.text());
        out.push('\n');
    }
    out
}

fn level_color(level: Level) -> Rgba {
    match level {
        Level::Error => palette::tone_bad(),
        Level::Warn => palette::tone_warn(),
        Level::Info => palette::text(),
        Level::Debug | Level::Trace => palette::text_muted(),
    }
}
