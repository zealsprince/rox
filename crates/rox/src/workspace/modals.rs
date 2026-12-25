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

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::TestAppContext;
    use gpui_component::menu::{ContextMenuExt, PopupMenuItem};

    use super::*;

    const CARD: f32 = 100.;

    /// A card floated as the search is, with a menu that reaches past its edge.
    struct Floated {
        closed: Rc<Cell<u32>>,
        picked: Rc<Cell<u32>>,
    }

    impl Render for Floated {
        fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let (closed, picked) = (self.closed.clone(), self.picked.clone());
            let card = div()
                .size(px(CARD))
                .occlude()
                .child(div().size_full().context_menu(move |menu, _, _| {
                    let picked = picked.clone();
                    menu.item(
                        PopupMenuItem::new("Play")
                            .on_click(move |_, _, _| picked.set(picked.get() + 1)),
                    )
                }));

            div().size_full().child(
                float_modal(card, window)
                    .on_any_mouse_down(move |_, _, _| closed.set(closed.get() + 1)),
            )
        }
    }

    #[gpui::test]
    fn a_menu_past_the_edge_picks_and_a_press_outside_closes(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let (closed, picked) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (_, cx) = cx.add_window_view(|_, _| Floated {
            closed: closed.clone(),
            picked: picked.clone(),
        });
        let none = gpui::Modifiers::none();
        let (card, top) = cx.update(|window, _| {
            let left = (frame_size(window).width - px(CARD)) / 2.;
            (left + px(CARD), modal_top(window))
        });

        // Right at the card's edge, so the menu is over what's outside it.
        let at = gpui::point(card - px(2.), top + px(50.));
        cx.simulate_mouse_move(at, None, none);
        cx.simulate_mouse_down(at, MouseButton::Right, none);
        cx.simulate_mouse_up(at, MouseButton::Right, none);
        cx.run_until_parked();

        let item = at + gpui::point(px(30.), px(16.));
        cx.simulate_mouse_move(item, None, none);
        cx.simulate_click(item, none);
        cx.run_until_parked();
        assert_eq!(picked.get(), 1, "the item took the click");
        assert_eq!(closed.get(), 0, "and the modal stayed for it");

        cx.simulate_click(gpui::point(px(5.), px(5.)), none);
        assert_eq!(closed.get(), 1);
    }
}
