use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Focusable, Global, KeyDownEvent, Subscription,
    WeakEntity, Window, WindowHandle, div, prelude::*, px, size,
};
use gpui_component::Root;

use rox_core::settings::{SearchWindowState, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, AppState};

use crate::album_page::{AlbumPage, PageEvent, Subject};
use crate::power_search::{PowerSearch, Seed};

const MIN: gpui::Size<gpui::Pixels> = gpui::Size {
    width: px(720.),
    height: px(360.),
};

struct OpenSearch {
    window: WindowHandle<Root>,
    view: WeakEntity<SearchWindow>,
}

impl Global for OpenSearch {}

enum Reopen {
    Keep,
    Seed(Seed),
    Query(String),
    Page(Subject),
}

pub fn open(state: AppState, cx: &mut App) {
    open_with(state, Reopen::Keep, cx);
}

pub fn open_seeded(state: AppState, seed: Seed, cx: &mut App) {
    open_with(state, Reopen::Seed(seed), cx);
}

/// Opens the window with `query` in it, or as it was when there's none.
pub fn open_with_query(state: AppState, query: &str, cx: &mut App) {
    let reopen = match query.trim().is_empty() {
        true => Reopen::Keep,
        false => Reopen::Query(query.to_string()),
    };
    open_with(state, reopen, cx);
}

pub(crate) fn open_page(state: AppState, subject: Subject, cx: &mut App) {
    open_with(state, Reopen::Page(subject), cx);
}

/// Shows the page of `subject` in the search window when `asked` is that window.
pub(crate) fn show_page(asked: gpui::AnyWindowHandle, subject: &Subject, cx: &mut App) -> bool {
    let Some(open) = cx.try_global::<OpenSearch>() else {
        return false;
    };
    if gpui::AnyWindowHandle::from(open.window) != asked {
        return false;
    }

    let view = open.view.clone();
    asked
        .update(cx, |_, window, cx| {
            let Some(view) = view.upgrade() else {
                return false;
            };
            view.update(cx, |view, cx| view.show_page(subject.clone(), window, cx));
            true
        })
        .unwrap_or(false)
}

fn open_with(state: AppState, reopen: Reopen, cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenSearch>() {
        let window = open.window;
        let view = open.view.clone();

        let raised = window
            .update(cx, |_, window, cx| {
                window.activate_window();
                let Some(view) = view.upgrade() else {
                    return false;
                };
                let focus = view.read(cx).focus_handle(cx);
                window.focus(&focus);
                true
            })
            .unwrap_or(false);
        if raised {
            window
                .update(cx, |_, window, cx| {
                    if let Some(view) = view.upgrade() {
                        view.update(cx, |this, cx| this.reopen(reopen, window, cx));
                    }
                })
                .ok();
            return;
        }
    }
    let saved = Settings::load().windows.search;
    let (width, height) = saved
        .as_ref()
        .filter(|s| s.width >= f32::from(MIN.width) && s.height >= f32::from(MIN.height))
        .map(|s| (s.width, s.height))
        .unwrap_or((1200., 720.));
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);

    let built: Rc<RefCell<Option<WeakEntity<SearchWindow>>>> = Rc::default();
    let sink = built.clone();
    let window = rox_panel_api::panel::open_child_window(
        cx,
        || rox_i18n::t!("search-window-title"),
        bounds,
        Some(MIN),
        move |window, cx| {
            let view = cx.new(|cx| SearchWindow::new(state, saved, reopen, window, cx));
            let focus = view.read(cx).focus_handle(cx);
            window.focus(&focus);
            *sink.borrow_mut() = Some(view.downgrade());
            view
        },
    );
    let Some(view) = built.borrow().clone() else {
        return;
    };
    cx.set_global(OpenSearch { window, view });
}

/// An album or artist drawn in place of the search.
struct Page {
    view: Entity<AlbumPage>,
    _events: Subscription,
}

struct SearchWindow {
    state: AppState,
    search: Entity<PowerSearch>,
    page: Option<Page>,
    _saved_on_quit: Subscription,
}

impl Focusable for SearchWindow {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.page {
            Some(page) => page.view.read(cx).focus_handle(cx),
            None => self.search.read(cx).focus_handle(cx),
        }
    }
}

impl SearchWindow {
    fn new(
        state: AppState,
        saved: Option<SearchWindowState>,
        reopen: Reopen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| PowerSearch::new(state.clone(), saved.as_ref(), window, cx));

        let closing = search.clone();
        rox_panel_api::windows::on_close(window, cx, move |window, cx| {
            let frame = window.window_bounds().get_bounds();
            let mut kept = SearchWindowState {
                width: frame.size.width.into(),
                height: frame.size.height.into(),
                ..SearchWindowState::default()
            };
            closing.read(cx).save(&mut kept, cx);

            Settings::update(move |s| s.windows.search = Some(kept));
            true
        });

        // Quitting runs no close hook. The size stays the one the last close left.
        let _saved_on_quit = cx.on_app_quit(|this: &mut Self, cx| {
            let search = this.search.read(cx);
            Settings::update(|s| search.save(s.windows.search.get_or_insert_default(), cx));

            async {}
        });

        let mut this = SearchWindow {
            state,
            search,
            page: None,
            _saved_on_quit,
        };
        this.reopen(reopen, window, cx);
        this
    }

    fn reopen(&mut self, reopen: Reopen, window: &mut Window, cx: &mut Context<Self>) {
        match reopen {
            Reopen::Keep => {}

            Reopen::Seed(seed) => {
                self.page = None;
                self.search.update(cx, |search, cx| {
                    search.set_query("", window, cx);
                    search.set_seed(Some(seed), cx);
                });
            }

            Reopen::Query(query) => {
                self.page = None;
                self.search.update(cx, |search, cx| {
                    search.set_seed(None, cx);
                    search.set_query(&query, window, cx);
                });
            }

            Reopen::Page(subject) => self.show_page(subject, window, cx),
        }

        // The box and a page take turns on screen, and only the one that shows can hold it.
        window.focus(&self.focus_handle(cx));
        cx.notify();
    }

    /// Opens the page of `subject`, behind the one that's open already.
    fn show_page(&mut self, subject: Subject, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(page) = &self.page {
            page.view
                .update(cx, |view, cx| view.go(subject, window, cx));
            return;
        }

        let state = self.state.clone();
        let view = cx.new(|cx| AlbumPage::new(state, subject, false, window, cx));
        let _events = cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
            PageEvent::Left => this.leave_page(window, cx),
            PageEvent::Picked | PageEvent::Taken => {}
        });

        self.page = Some(Page { view, _events });
        cx.notify();
    }

    fn leave_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page = None;
        window.focus(&self.focus_handle(cx));
        cx.notify();
    }

    fn page_body(&self, page: &Page, cx: &App) -> gpui::Div {
        let view = page.view.clone();
        let back = rox_panel_kit::ui::small_button(
            view.read(cx).back_label(),
            icons::ARROW_LEFT,
            false,
            move |_, window, cx| view.update(cx, |view, cx| view.back(window, cx)),
        )
        .keyed("album-page-back");

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    // The page's own side padding, so the button starts at the cover's edge.
                    .px(px(16.))
                    .py(tokens::SPACE_SM)
                    .border_b_1()
                    .border_color(palette::border())
                    .child(back),
            )
            .child(div().flex_1().min_h_0().child(page.view.clone()))
    }
}

impl Render for SearchWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);

        let escape = cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" && this.page.is_some() {
                this.leave_page(window, cx);
            }
        });
        let body = match &self.page {
            Some(page) => self.page_body(page, cx).into_any_element(),
            None => self.search.clone().into_any_element(),
        };

        panel::window_body(player, || {
            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .on_key_down(escape)
                .child(body)
                .into_any_element()
        })
    }
}
