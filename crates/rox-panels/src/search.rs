use std::sync::Arc;

use gpui::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, MouseButton, MouseDownEvent,
    Subscription, WeakEntity, Window, div, prelude::*,
};
use gpui_component::Icon;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_dock::{Panel, PanelEvent, TabPanel};
use serde::{Deserialize, Serialize};

use crate::catalog::LibraryEvent;
use crate::design::assets::icons;
use crate::design::{palette, tokens};
use crate::panel::{self, AppState, PanelChrome, PanelSettings};
use crate::panel_settings;
use crate::query::search::{SearchBox, SearchEvent};
use crate::query::shared_query::SharedQueryEvent;
use rox_core::settings::{ShowIn, declared};
use rox_panel_api::actions::FocusSearch;
use rox_panel_api::openers;
use rox_panel_api::suggest;
use rox_panel_kit::ui::{Query, Section};

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChipsPlacement {
    #[default]
    Inline,
    Below,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SearchConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    #[serde(default)]
    pub chips: ChipsPlacement,
}

/// Whether a press on the box opens Search, where it otherwise filters the workspace.
fn opens_search() -> bool {
    declared::SHOW_IN.now() == ShowIn::Search
}

fn hint() -> &'static str {
    match opens_search() {
        true => "search-placeholder-opens",
        false => "search-placeholder",
    }
}

pub struct SearchPanel {
    state: AppState,
    config: SearchConfig,
    search: Entity<SearchBox>,
    focus: FocusHandle,
    resync_box: bool,
    /// Whether the box filtered the workspace when it was last drawn.
    filtered: bool,
    /// The next menu is for a press on the box, so it leads with the box's own rows.
    box_menu: bool,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _search_events: Subscription,
    _query_changed: Subscription,
    _library_changed: Subscription,
    _query_boxes: Subscription,
}

impl SearchPanel {
    pub fn new(
        state: AppState,
        config: SearchConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial = match opens_search() {
            true => String::new(),
            false => state.query.read(cx).text().to_string(),
        };

        let search = cx.new(|cx| {
            SearchBox::new(hint(), &initial, window, cx)
                .bare()
                .xsmall()
                .icon()
        });
        let _search_events = cx.subscribe_in(&search, window, Self::on_search_event);

        let _query_changed = cx.subscribe(
            &state.query,
            |this: &mut Self, _, _: &SharedQueryEvent, cx| {
                this.resync_box = true;
                cx.notify();
                panel::refresh_tab_panel(&this.tab_panel, cx);
            },
        );
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Updated) {
                    this.attach_suggestions(cx);
                }
            },
        );

        state.query.update(cx, |q, _| q.register_box());
        let query = state.query.clone();
        let _query_boxes = cx.on_release(move |_, cx| {
            query.update(cx, |q, _| q.release_box());
        });
        let this = SearchPanel {
            state,
            config,
            search,
            focus: cx.focus_handle(),
            resync_box: false,
            filtered: !opens_search(),
            box_menu: false,
            tab_panel: None,
            _search_events,
            _query_changed,
            _library_changed,
            _query_boxes,
        };
        this.attach_suggestions(cx);
        this
    }

    /// A box that stops filtering takes its text out of the shared query, which would go on
    /// narrowing the workspace with nothing showing it.
    fn follow_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let filters = !opens_search();
        if self.filtered == filters {
            return;
        }
        self.filtered = filters;

        self.search
            .update(cx, |search, cx| search.set_hint(hint(), window, cx));

        if filters {
            self.resync_box = true;
            return;
        }

        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        let query = self.state.query.clone();
        cx.defer(move |cx| query.update(cx, |q, cx| q.set(String::new(), cx)));
    }

    fn attach_suggestions(&self, cx: &mut Context<Self>) {
        let provider = suggest::query_provider(&self.state.library, cx);
        self.search
            .update(cx, |search, cx| search.set_completions(provider, cx));
    }

    fn sync_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.state.query.read(cx).text().to_string();
        self.search.update(cx, |search, cx| {
            if search.query() != text {
                search.set_value(&text, window, cx);
            }
        });
    }

    fn on_search_event(
        &mut self,
        search: &Entity<SearchBox>,
        event: &SearchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            // Emptying the box is a change too, and leaves nothing to search for.
            SearchEvent::Changed if opens_search() => {
                if !search.read(cx).query().is_empty() {
                    self.hand_to_quick_play(window, cx);
                }
            }

            SearchEvent::Changed => {
                let text = search.read(cx).query().to_string();
                self.state.query.update(cx, |q, cx| q.set(text, cx));
                cx.notify();
                panel::refresh_tab_panel(&self.tab_panel, cx);
            }

            SearchEvent::FocusChanged
                if opens_search() && search.read(cx).is_focused(window, cx) =>
            {
                self.hand_to_quick_play(window, cx);
            }

            SearchEvent::FocusChanged => {
                cx.notify();
                panel::refresh_tab_panel(&self.tab_panel, cx);
            }
            SearchEvent::Dismissed => {
                window.focus(&self.focus);
                cx.notify();
                panel::refresh_tab_panel(&self.tab_panel, cx);
            }
            SearchEvent::Submitted => {}
        }
    }

    /// Empties the box into Search, which takes the focus with it.
    fn hand_to_quick_play(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.search.read(cx).query().to_string();
        if !text.is_empty() {
            self.search
                .update(cx, |search, cx| search.set_value("", window, cx));
        }

        rox_panel_api::openers::quick_play(text, window, cx);
        cx.notify();
        panel::refresh_tab_panel(&self.tab_panel, cx);
    }

    fn chips_menu(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            for (label, place) in [
                (rox_i18n::t!("search-chips-inline"), ChipsPlacement::Inline),
                (rox_i18n::t!("search-chips-below"), ChipsPlacement::Below),
            ] {
                submenu = submenu.item(panel::check_row(
                    label,
                    None,
                    move |this: &Self| this.config.chips == place,
                    move |this, cx| {
                        this.config.chips = place;
                        cx.notify();
                    },
                    &panel,
                ));
            }
            submenu
        });
        menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("search-filter-chips"),
            submenu,
        ))
    }
}

impl EventEmitter<PanelEvent> for SearchPanel {}

impl Focusable for SearchPanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.read(cx).focus_handle(cx)
    }
}

impl PanelSettings for SearchPanel {
    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn chrome(&self) -> &PanelChrome {
        &self.config.chrome
    }

    fn chrome_mut(&mut self) -> &mut PanelChrome {
        &mut self.config.chrome
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.config.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }

    fn behavior_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        vec![Section::bare(q, |rows| {
            rows.keyed(
                "search-filter-chips",
                &["query", "filters", "inline", "below"],
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("search-chips-inline"), ChipsPlacement::Inline),
                        (rox_i18n::t!("search-chips-below"), ChipsPlacement::Below),
                    ],
                    self.config.chips,
                    |this: &mut Self, chips, cx| {
                        this.config.chips = chips;
                        cx.notify();
                    },
                    cx,
                ),
            )
        })]
    }
}

impl Panel for SearchPanel {
    fn panel_name(&self) -> &'static str {
        "search"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("panel-title-search"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                tokens::CONTROL_H + tokens::SPACE_XS + tokens::SPACE_XS,
            ),
        )
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.tab_panel = None;
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let menu = if std::mem::take(&mut self.box_menu) {
            self.search
                .update(cx, |search, cx| search.edit_items(menu, window, cx))
                .separator()
        } else {
            menu
        };
        let menu = menu.item(self.power_item(cx)).separator();
        let menu = self.chips_menu(menu, window, cx);
        let menu = panel_settings::rename_item(
            menu,
            &cx.entity(),
            self,
            self.tab_panel.clone(),
            window,
            cx,
        );
        let menu = panel_settings::settings_item(menu, &cx.entity(), cx);
        let menu = panel::duplicate_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            |this, window, cx| {
                let (state, config) = {
                    let panel = this.read(cx);
                    (panel.state.clone(), panel.config.clone())
                };
                SearchPanel::new(state, config, window, cx)
            },
        );
        panel::popout_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }
}

impl Render for SearchPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

impl SearchPanel {
    /// Opens Power Search on what the box filters by. A box that opens Search holds no text.
    fn power_item(&self, cx: &App) -> PopupMenuItem {
        let state = self.state.clone();
        let query = self.search.read(cx).query().to_string();

        PopupMenuItem::new(rox_i18n::t!("power-search-open"))
            .icon(Icon::default().path(icons::EXTERNAL_LINK))
            .on_click(move |_, _, cx| openers::power_search(state.clone(), &query, cx))
    }

    /// The box fills the panel and its own right-click menu wins over the panel's, so in design
    /// mode a right press opens the panel's menu, with the box's rows on top.
    fn on_press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.button != MouseButton::Right || !rox_core::settings::design_mode() {
            return;
        }

        // Popped out, there's no dock to open the menu.
        let Some(tabs) = self.tab_panel.clone() else {
            return;
        };

        cx.stop_propagation();
        self.box_menu = true;
        TabPanel::offer_panel_menu(tabs, Arc::new(cx.entity()), event.position, window, cx);
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.follow_mode(window, cx);
        if self.resync_box {
            self.resync_box = false;
            if !opens_search() {
                self.sync_box(window, cx);
            }
        }
        let input = self.search.update(cx, |search, cx| search.element(cx));
        let chips = crate::query::shared_query::filter_chips(&self.state.query, cx);
        let base = div()
            .track_focus(&self.focus)
            .capture_any_mouse_down(cx.listener(Self::on_press))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                crate::query::search::focus_own(true, &this.search, window, cx)
            }))
            .size_full()
            .bg(palette::bg_root())
            .px(tokens::SPACE_SM);
        match self.config.chips {
            ChipsPlacement::Inline => base
                .flex()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(input.flex_1())
                .when_some(chips, |d, chips| d.child(chips.flex_none())),
            ChipsPlacement::Below => base
                .flex()
                .flex_col()
                .justify_center()
                .py(tokens::SPACE_XS)
                .gap(tokens::SPACE_XS)
                .child(input.w_full())
                .when_some(chips, |d, chips| d.child(chips)),
        }
    }
}
