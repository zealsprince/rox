use super::*;
use crate::album_page::Subject;

impl Workspace {
    pub(super) fn toggle_quick_play(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.quick_play.take().is_some() {
            self._quick_play_dismissed = None;
            window.focus(&self.focus);
            cx.notify();
            return;
        }
        let modal = cx.new(|cx| QuickPlay::new(self.state.clone(), window, cx));
        self._quick_play_dismissed =
            Some(
                cx.subscribe_in(&modal, window, |this, _, _: &DismissEvent, window, cx| {
                    this.quick_play = None;
                    this._quick_play_dismissed = None;
                    window.focus(&this.focus);
                    cx.notify();
                }),
            );
        window.focus(&modal.read(cx).focus_handle(cx));
        self.quick_play = Some(modal);
        cx.notify();
    }

    /// Opens Quick Play if it's closed, and puts `query` in it when there is one.
    pub(crate) fn show_quick_play(
        &mut self,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.quick_play.is_none() {
            self.toggle_quick_play(window, cx);
        }
        let Some(modal) = self.quick_play.clone() else {
            return;
        };

        if !query.is_empty() {
            modal.update(cx, |modal, cx| modal.set_query(query, window, cx));
        }
        window.focus(&modal.read(cx).focus_handle(cx));
    }

    pub(crate) fn quick_play_open(&self) -> bool {
        self.quick_play.is_some()
    }

    /// Opens the search on the page of `subject`. A window with no room for a page has it in the
    /// search window.
    pub(crate) fn show_quick_play_page(
        &mut self,
        subject: Subject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !crate::quick_play::page_fits(window) {
            let state = self.state.clone();
            cx.defer(move |cx| crate::search_window::open_page(state, subject, cx));
            return;
        }

        if self.quick_play.is_none() {
            self.toggle_quick_play(window, cx);
        }

        if let Some(modal) = self.quick_play.clone() {
            modal.update(cx, |modal, cx| modal.show_page(subject, window, cx));
        }
    }

    pub(super) fn toggle_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.goto.take().is_some() {
            self._goto_dismissed = None;
            window.focus(&self.focus);
            cx.notify();
            return;
        }
        if self.state.player.read(cx).now_playing().is_none() {
            return;
        }
        let modal = cx.new(|cx| GoTo::new(self.state.clone(), window, cx));
        self._goto_dismissed =
            Some(
                cx.subscribe_in(&modal, window, |this, _, _: &DismissEvent, window, cx| {
                    this.goto = None;
                    this._goto_dismissed = None;
                    window.focus(&this.focus);
                    cx.notify();
                }),
            );
        window.focus(&modal.read(cx).focus_handle(cx));
        self.goto = Some(modal);
        cx.notify();
    }

    pub(crate) fn toggle_queue_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.queue_modal.take().is_some() {
            window.focus(&self.focus);
            cx.notify();
            return;
        }
        let modal = cx.new(|cx| QueuePanel::windowed(self.state.clone(), window, cx));
        window.focus(&modal.read(cx).focus_handle(cx));
        self.queue_modal = Some(modal);
        cx.notify();
    }

    fn close_queue_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.queue_modal = None;
        window.focus(&self.focus);
        cx.notify();
    }

    pub(super) fn queue_modal_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let queue = self.queue_modal.clone()?;
        let card = div()
            .w(px(640.))
            .h(px(520.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(tokens::RADIUS)
            .bg(palette::bg_menu_opaque())
            .border_1()
            .border_color(palette::border_light())
            .shadow_md()
            .occlude()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.close_queue_modal(window, cx);
                }
            }))
            .child(queue);
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000066))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_queue_modal(window, cx)),
                )
                .child(card)
                .into_any_element(),
        )
    }
}

/// The window without its shadow.
pub(crate) fn frame_size(window: &Window) -> gpui::Size<Pixels> {
    let size = window.viewport_size();
    let shadow = gpui_component::window_paddings(window);

    gpui::Size {
        width: size.width - shadow.left - shadow.right,
        height: size.height - shadow.top - shadow.bottom,
    }
}

/// How far a floating modal is from the top of the window. A short window gives it the room.
pub(crate) fn modal_top(window: &Window) -> Pixels {
    ((frame_size(window).height - px(400.)) * 0.5).clamp(px(8.), px(96.))
}

/// Darkens the window behind the search, corner to corner.
pub(super) fn dimmed(d: Div, window: &Window) -> Div {
    let radii = gpui_component::window_corner_radii(window);

    d.bg(rgba(0x00000080))
        .rounded_tl(radii.top_left)
        .rounded_tr(radii.top_right)
        .rounded_bl(radii.bottom_left)
        .rounded_br(radii.bottom_right)
}

pub(super) fn float_modal(modal: impl IntoElement, window: &Window) -> Div {
    div()
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .flex_col()
        .items_center()
        .pt(modal_top(window))
        .child(modal)
}
