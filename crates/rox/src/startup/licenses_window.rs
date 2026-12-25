//! The Licenses window: what rox includes, and the full license text of the selected part.

use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, Focusable as _, Global, KeyDownEvent, Pixels,
    ScrollStrategy, SharedString, Stateful, Subscription, UniformListScrollHandle, Window,
    WindowHandle, div, point, prelude::*, px, relative, size, uniform_list,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::Scrollbar;
use gpui_component::{Root, Sizable as _};

use super::about_window::link_to;
use super::licenses::{self, Part};
use rox_core::settings;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, AppState};
use rox_panel_kit::PlaceholderKey as _;
use rox_services::backdrop::WindowBackdrop;

const DEFAULT_SIZE: (f32, f32) = (920., 640.);

const MIN_SIZE: gpui::Size<Pixels> = gpui::Size {
    width: px(640.),
    height: px(420.),
};

const ROW_H: f32 = 42.;

/// The list's share of the window, held between the two widths.
const LIST_SHARE: f32 = 0.38;
const LIST_MIN: f32 = 240.;
const LIST_MAX: f32 = 380.;

/// Kept clear on the right of the text for its scrollbar.
const LANE: f32 = 16.;

const TAB: usize = 8;

struct OpenLicenses(WindowHandle<Root>);

impl Global for OpenLicenses {}

pub fn open(state: AppState, cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenLicenses>() {
        let handle = open.0;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
    }

    let (width, height) = DEFAULT_SIZE;
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let handle = panel::open_child_window(
        cx,
        || rox_i18n::t!("licenses-window-title"),
        bounds,
        Some(MIN_SIZE),
        move |window, cx| cx.new(|cx| LicensesWindow::new(state, window, cx)),
    );
    cx.set_global(OpenLicenses(handle));
}

/// What the wrapped lines were made for. Any change wraps them again.
#[derive(Clone, PartialEq)]
struct Wrap {
    part: usize,
    width: Pixels,
    font: SharedString,
    size: Pixels,
}

struct LicensesWindow {
    state: AppState,
    backdrop: WindowBackdrop,
    parts: Vec<Part>,
    /// The parts the search leaves, as places in `parts`.
    shown: Vec<usize>,
    selected: usize,
    /// The selected part's text, wrapped to the pane so every row is one line high.
    lines: Vec<SharedString>,
    wrapped: Option<Wrap>,
    find: Entity<InputState>,
    list: UniformListScrollHandle,
    page: UniformListScrollHandle,
    focus: FocusHandle,
    _find_events: Subscription,
    _backdrop_changed: Subscription,
}

impl LicensesWindow {
    fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let find =
            cx.new(|cx| InputState::new(window, cx).placeholder_key("licenses-search", window, cx));
        window.focus(&find.focus_handle(cx));

        let _find_events = cx.subscribe(&find, |this: &mut Self, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.refilter(cx);
            }
        });
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());

        let parts = licenses::parts();

        LicensesWindow {
            state,
            backdrop: WindowBackdrop::default(),
            shown: (0..parts.len()).collect(),
            parts,
            selected: 0,
            lines: Vec::new(),
            wrapped: None,
            find,
            list: UniformListScrollHandle::new(),
            page: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
            _find_events,
            _backdrop_changed,
        }
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.find.read(cx).value().trim().to_lowercase();
        self.shown = (0..self.parts.len())
            .filter(|&ix| self.parts[ix].matches(&query))
            .collect();

        if !self.shown.contains(&self.selected)
            && let Some(&first) = self.shown.first()
        {
            self.select(first, cx);
        }

        let row = self.shown.iter().position(|&ix| ix == self.selected);
        self.list
            .scroll_to_item(row.unwrap_or(0), ScrollStrategy::Center);
        cx.notify();
    }

    fn select(&mut self, part: usize, cx: &mut Context<Self>) {
        if self.selected == part {
            return;
        }

        self.selected = part;
        self.page.scroll_to_item_strict(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let at = self.shown.iter().position(|&ix| ix == self.selected);
        let to = match (at, down) {
            (None, _) => 0,
            (Some(at), true) => at + 1,
            (Some(at), false) => at.saturating_sub(1),
        };

        if let Some(&part) = self.shown.get(to) {
            self.list.scroll_to_item(to, ScrollStrategy::Top);
            self.select(part, cx);
        }
    }

    fn turn_page(&self, down: bool, cx: &mut Context<Self>) {
        let scroll = self.page.0.borrow().base_handle.clone();
        let step = scroll.bounds().size.height * 0.9;
        let by = if down { -step } else { step };

        let offset = scroll.offset();
        let y = (offset.y + by).clamp(-scroll.max_offset().height, px(0.));
        scroll.set_offset(point(offset.x, y));
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            _ if event.keystroke.modifiers.modified() => {}
            "up" => self.step(false, cx),
            "down" => self.step(true, cx),
            "pageup" => self.turn_page(false, cx),
            "pagedown" => self.turn_page(true, cx),
            _ => {}
        }

        rox_panel_api::windows::close_on_escape(event, &self.focus, window, cx);
    }

    fn wrap(&mut self, width: Pixels, window: &mut Window) {
        let to = Wrap {
            part: self.selected,
            width,
            font: settings::app_font(),
            size: window.rem_size() * 0.75,
        };
        if self.wrapped.as_ref() == Some(&to) {
            return;
        }

        self.lines = self
            .parts
            .get(self.selected)
            .map(|part| wrapped(part, &to, window))
            .unwrap_or_default();
        self.wrapped = Some(to);
    }

    fn row(&self, ix: usize, part: &Part, cx: &mut Context<Self>) -> Stateful<Div> {
        let selected = ix == self.selected;

        div()
            .id(("license-row", ix))
            .w_full()
            .h(palette::scaled_px(ROW_H))
            .flex()
            .flex_col()
            .justify_center()
            .line_height(relative(1.4))
            .px(tokens::SPACE_MD)
            .cursor_pointer()
            .map(|row| match selected {
                true => row.bg(palette::alpha(palette::accent(), 0x22)),
                false => row.hover(|row| row.bg(palette::bg_control_hover())),
            })
            .on_click(cx.listener(move |this, _, _, cx| this.select(ix, cx)))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(tokens::SPACE_SM)
                    .child(div().min_w_0().truncate().child(part.name))
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(palette::text_faint())
                            .child(part.version),
                    ),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(license(part)),
            )
    }

    fn list(&self, width: Pixels, cx: &mut Context<Self>) -> Div {
        let column = div()
            .relative()
            .flex_none()
            .w(width)
            .h_full()
            .border_r_1()
            .border_color(palette::border());

        if self.shown.is_empty() {
            return column.child(
                div()
                    .p(tokens::SPACE_MD)
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("licenses-none-match")),
            );
        }

        column
            .child(
                uniform_list(
                    "license-rows",
                    self.shown.len(),
                    cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                        range
                            .filter_map(|row| {
                                let ix = *this.shown.get(row)?;
                                Some(this.row(ix, this.parts.get(ix)?, cx))
                            })
                            .collect()
                    }),
                )
                .track_scroll(self.list.clone())
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.list)),
            )
    }

    fn detail(&self, part: &Part, line_height: Pixels) -> Div {
        let fact = |label: SharedString, url: &'static str| {
            div()
                .flex()
                .gap(tokens::SPACE_SM)
                .child(
                    div()
                        .flex_none()
                        .text_color(palette::text_muted())
                        .child(label),
                )
                .child(
                    link_to(url, move |cx| {
                        rox_core::desktop::open_url(cx, "licenses: open link", url)
                    })
                    .min_w_0()
                    .truncate(),
                )
        };

        let head = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .p(tokens::SPACE_MD)
            .border_b_1()
            .border_color(palette::border())
            .child(
                div()
                    .text_base()
                    .child(format!("{} {}", part.name, part.version)),
            )
            .child(div().text_color(palette::text_muted()).child(license(part)))
            .child(
                div()
                    .text_xs()
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_XS)
                    .child(fact(rox_i18n::t!("licenses-source"), part.source))
                    .when(!part.repository.is_empty(), |d| {
                        d.child(fact(rox_i18n::t!("licenses-repository"), part.repository))
                    }),
            );

        let lines = self.lines.clone();
        let text = uniform_list("license-text", lines.len(), move |range, _, _| {
            range
                .map(|ix| {
                    div()
                        .h(line_height)
                        .line_height(line_height)
                        .px(tokens::SPACE_MD)
                        .whitespace_nowrap()
                        .child(lines[ix].clone())
                })
                .collect::<Vec<_>>()
        })
        .track_scroll(self.page.clone())
        .size_full();

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .py(tokens::SPACE_SM)
                    .text_xs()
                    .child(text)
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .child(Scrollbar::vertical(&self.page)),
                    ),
            )
    }
}

fn license(part: &Part) -> SharedString {
    match part.license {
        licenses::UNNAMED => rox_i18n::t!("licenses-unnamed"),
        named => named.into(),
    }
}

/// What the part's entry says, then each license text, as lines no wider than the pane.
fn wrapped(part: &Part, to: &Wrap, window: &mut Window) -> Vec<SharedString> {
    let mut wrapper = window
        .text_system()
        .line_wrapper(gpui::font(to.font.clone()), to.size);
    let mut out = Vec::new();

    let said: Vec<&str> = [part.changed, part.note]
        .into_iter()
        .filter(|line| !line.is_empty())
        .collect();
    let said = said.join("\n\n");

    let blocks = std::iter::once(said.as_str())
        .chain(part.texts.iter().copied())
        .filter(|text| !text.is_empty());
    for (ix, text) in blocks.enumerate() {
        if ix > 0 {
            out.extend(["", "* * *", ""].map(SharedString::from));
        }

        for line in text.lines() {
            let line = untabbed(line);
            let fragments = [gpui::LineFragment::text(&line)];
            let (mut from, mut indent) = (0, 0);

            for boundary in wrapper.wrap_line(&fragments, to.width) {
                out.push(indented(&line[from..boundary.ix], indent));
                (from, indent) = (boundary.ix, boundary.next_indent as usize);
            }
            out.push(indented(&line[from..], indent));
        }
    }

    out
}

fn indented(line: &str, by: usize) -> SharedString {
    format!("{:by$}{}", "", line.trim_end()).into()
}

fn untabbed(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut column = 0;

    for c in line.chars() {
        let wide = if c == '\t' { TAB - column % TAB } else { 1 };
        match c {
            '\t' => out.extend(std::iter::repeat_n(' ', wide)),
            c => out.push(c),
        }
        column += wide;
    }

    out
}

impl Render for LicensesWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::integrations::frames::frame_begins(window, cx);

        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);

        let width = f32::from(window.viewport_size().width);
        let list = (width * LIST_SHARE).clamp(LIST_MIN, LIST_MAX);
        let text = px(width - list - LANE) - tokens::SPACE_MD * 2.;
        self.wrap(text, window);
        let line_height = (window.rem_size() * 0.75 * 1.5).round();

        panel::window_body(player, || {
            let search = div()
                .flex_none()
                .p(tokens::SPACE_SM)
                .border_b_1()
                .border_color(palette::border())
                .child(Input::new(&self.find).small().cleanable(true));

            let detail = self
                .parts
                .get(self.selected)
                .filter(|_| !self.shown.is_empty())
                .map(|part| self.detail(part, line_height));

            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .font_family(settings::app_font())
                .children(self.backdrop.layer(&self.state.now_art, window, cx))
                .track_focus(&self.focus)
                .on_key_down(cx.listener(Self::key))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .bg(palette::bg_elevated())
                        .child(search)
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .flex()
                                .flex_row()
                                .child(self.list(px(list), cx))
                                .children(detail),
                        ),
                )
                .into_any_element()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_reaches_the_next_stop() {
        assert_eq!(untabbed("\ta"), "        a");
        assert_eq!(untabbed("ab\tc"), "ab      c");
        assert_eq!(untabbed("plain"), "plain");
    }
}
