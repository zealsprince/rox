//! A host whose box sits in a tab title row must notify its tab panel on `Changed` and
//! `FocusChanged`, since that row only repaints then.

use std::rc::Rc;

use gpui::{
    Action, AnyElement, App, AppContext, Context, Div, Entity, EntityInputHandler, EventEmitter,
    FocusHandle, Focusable, InteractiveElement, KeyDownEvent, ParentElement, SharedString, Styled,
    Subscription, Window, div,
};
use gpui_component::input::{
    CompletionProvider, Copy, Cut, Enter, IndentInline, Input, InputEvent, InputState, MoveDown,
    MoveUp, Paste, SelectAll,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme, Icon, Sizable};
use rox_panel_kit::PlaceholderKey as _;

use rox_design::assets::icons;

pub enum SearchEvent {
    Changed,
    Submitted,
    FocusChanged,
    Dismissed,
}

pub struct SearchBox {
    input: Entity<InputState>,
    query: String,
    small: bool,
    xsmall: bool,
    bare: bool,
    icon: bool,
    _input_events: Subscription,
}

impl EventEmitter<SearchEvent> for SearchBox {}

/// FocusSearch from inside a panel lands in the panel's own box while it shows. With no box, or
/// pressed again from the box, it goes on to the global search, which stays one more press away.
pub fn focus_own(shown: bool, search: &Entity<SearchBox>, window: &mut Window, cx: &mut App) {
    let focus = search.read(cx).focus_handle(cx);
    if !shown || focus.is_focused(window) {
        cx.propagate();
        return;
    }

    window.focus(&focus);
}

impl SearchBox {
    pub fn new(
        placeholder: &'static str,
        initial: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key(placeholder, window, cx)
                .default_value(initial.to_string())
        });
        let _input_events = cx.subscribe(&input, |this: &mut Self, input, event, cx| {
            match event {
                InputEvent::Change => {
                    this.query = input.read(cx).value().to_string();
                    cx.emit(SearchEvent::Changed);
                }
                InputEvent::PressEnter { .. } => cx.emit(SearchEvent::Submitted),
                InputEvent::Focus | InputEvent::Blur => cx.emit(SearchEvent::FocusChanged),
            }
            cx.notify();
        });
        SearchBox {
            input,
            query: initial.to_string(),
            small: false,
            xsmall: false,
            bare: false,
            icon: false,
            _input_events,
        }
    }

    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    pub fn xsmall(mut self) -> Self {
        self.xsmall = true;
        self
    }

    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn icon(mut self) -> Self {
        self.icon = true;
        self
    }

    pub fn set_completions(
        &mut self,
        provider: Option<Rc<dyn CompletionProvider>>,
        cx: &mut Context<Self>,
    ) {
        self.input
            .update(cx, |input, _| input.lsp.completion_provider = provider);
    }

    pub fn set_hint(&mut self, key: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        rox_panel_kit::set_placeholder_key(&self.input, key, window, cx);
    }

    pub fn set_value(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.set_value(value.to_string(), window, cx)
        });
    }

    pub fn append_term(&mut self, term: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            let value = input.value().to_string();
            let sep = if value.is_empty() || value.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };

            input.set_value(format!("{value}{sep}"), window, cx);
            window.focus(&input.focus_handle(cx));
            input.replace_text_in_range(None, term, window, cx);
        });
    }

    pub fn menu_action(
        &mut self,
        action: Box<dyn Action>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.input.update(cx, |input, cx| {
            input.handle_action_for_context_menu(action, window, cx)
        })
    }

    /// The field's own right-click rows, for a menu that opens in place of it.
    pub fn edit_items(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let selected = self.input.update(cx, |input, cx| {
            input
                .selected_text_range(true, window, cx)
                .is_some_and(|selection| !selection.range.is_empty())
        });
        let has_paste = cx.read_from_clipboard().is_some();
        let focus = self.focus_handle(cx);

        let row = |label: SharedString, enabled: bool, action: Box<dyn Action>| {
            let focus = focus.clone();
            PopupMenuItem::new(label)
                .disabled(!enabled)
                // The menu's own actions go to the panel's focus, which isn't the field's.
                .on_click(move |_, window, cx| {
                    window.focus(&focus);
                    window.dispatch_action(action.boxed_clone(), cx);
                })
        };

        menu.item(row(rox_i18n::t!("playlists-cut"), selected, Box::new(Cut)))
            .item(row(rox_i18n::t!("panel-copy"), selected, Box::new(Copy)))
            .item(row(
                rox_i18n::t!("playlists-paste"),
                has_paste,
                Box::new(Paste),
            ))
            .item(row(
                rox_i18n::t!("canvas-menu-select-all"),
                true,
                Box::new(SelectAll),
            ))
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }

    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.focus_handle(cx).is_focused(window)
    }

    pub fn element(&self, cx: &mut Context<Self>) -> Div {
        self.element_with_suffix(None, cx)
    }

    pub fn element_with_suffix(&self, suffix: Option<AnyElement>, cx: &mut Context<Self>) -> Div {
        let mut input = Input::new(&self.input).w_full().cleanable(true);
        if let Some(suffix) = suffix {
            input = input.suffix(suffix);
        }
        if self.xsmall {
            input = input.xsmall();
        } else if self.small {
            input = input.small();
        }
        if self.bare {
            input = input.appearance(false);
        }
        if self.icon {
            input = input.prefix(
                Icon::default()
                    .path(icons::SEARCH)
                    .small()
                    .text_color(cx.theme().muted_foreground),
            );
        }
        div()
            .key_context("SearchInput")
            // The input binds tab to IndentInline, which the menu ignores, so translate it.
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if !this.menu_action(Box::new(Enter { secondary: false }), window, cx) {
                    cx.propagate();
                }
            }))
            // The input's own handler lets an Enter its menu took go on to the window, where it
            // would save a dialog the pick was meant to fill in.
            .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                if this.menu_action(Box::new(Enter { secondary: false }), window, cx) {
                    cx.stop_propagation();
                }
            }))
            // The input only hands up/down to its menu on a multi-line box, so do it here.
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if !this.menu_action(Box::new(MoveUp), window, cx) {
                    cx.propagate();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if !this.menu_action(Box::new(MoveDown), window, cx) {
                    cx.propagate();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "escape" {
                    return;
                }
                cx.stop_propagation();
                if this.query.is_empty() {
                    cx.emit(SearchEvent::Dismissed);
                } else {
                    this.input
                        .update(cx, |input, cx| input.set_value("", window, cx));
                }
            }))
            .child(input)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::Arc;

    use gpui::{
        Axis, EntityId, KeyBinding, Render, TestAppContext, VisualTestContext, WeakEntity, actions,
        div, prelude::*,
    };
    use rox_dock::{DockArea, DockItem, Panel, PanelEvent, PanelView, TabPanel};

    use super::*;
    use crate::actions::FocusSearch;
    use crate::panel;

    // Draws its box the way the grid panels do: in the tab strip when the strip carries it,
    // as its own row otherwise.
    struct Boxed {
        focus: FocusHandle,
        search: Entity<SearchBox>,
        shown: bool,
        tab_panel: Option<WeakEntity<TabPanel>>,
        _dismissed: Subscription,
    }

    impl Boxed {
        fn new(shown: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
            let search = cx.new(|cx| SearchBox::new("source-browser-search", "", window, cx));
            let _dismissed =
                cx.subscribe_in(&search, window, |this: &mut Self, _, event, window, _| {
                    if let SearchEvent::Dismissed = event {
                        window.focus(&this.focus);
                    }
                });

            Boxed {
                focus: cx.focus_handle(),
                search,
                shown,
                tab_panel: None,
                _dismissed,
            }
        }
    }

    impl EventEmitter<PanelEvent> for Boxed {}

    impl Focusable for Boxed {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Render for Boxed {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let row = self.shown && panel::draws_own_header(&self.tab_panel, cx.entity_id(), cx);

            div()
                .size_full()
                .track_focus(&self.focus)
                .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                    focus_own(this.shown, &this.search, window, cx)
                }))
                .when(row, |d| {
                    d.child(self.search.update(cx, |search, cx| search.element(cx)))
                })
        }
    }

    impl Panel for Boxed {
        fn panel_name(&self) -> &'static str {
            "Boxed"
        }

        fn title_suffix(
            &mut self,
            _: &mut Window,
            cx: &mut Context<Self>,
        ) -> Option<impl IntoElement> {
            self.shown
                .then(|| self.search.update(cx, |search, cx| search.element(cx)))
        }

        fn on_added_to(
            &mut self,
            tabs: WeakEntity<TabPanel>,
            _: &mut Window,
            _: &mut Context<Self>,
        ) {
            self.tab_panel = Some(tabs);
        }
    }

    // Stands in for the workspace, whose handler raises the global search.
    struct Host {
        area: Entity<DockArea>,
        global: Rc<Cell<usize>>,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .key_context("Workspace")
                .on_action(cx.listener(|this, _: &FocusSearch, _, _| {
                    this.global.set(this.global.get() + 1);
                }))
                .child(self.area.clone())
        }
    }

    struct Layout {
        tabbed: [Entity<Boxed>; 2],
        alone: Entity<Boxed>,
        bare: Entity<Boxed>,
        global: Rc<Cell<usize>>,
    }

    fn layout(cx: &mut TestAppContext) -> (Layout, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.bind_keys([KeyBinding::new("ctrl-l", FocusSearch, Some("Workspace"))]);
        });

        let global = Rc::new(Cell::new(0));
        let mut made = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let area = cx.new(|cx| DockArea::new("area", None, window, cx));
            let weak = area.downgrade();

            let tabbed = [true, true].map(|shown| cx.new(|cx| Boxed::new(shown, window, cx)));
            let alone = cx.new(|cx| Boxed::new(true, window, cx));
            let bare = cx.new(|cx| Boxed::new(false, window, cx));

            let group = |panels: Vec<Arc<dyn PanelView>>, window: &mut Window, cx: &mut App| {
                DockItem::tabs(panels, &weak, window, cx)
            };
            let items = vec![
                group(
                    tabbed.iter().map(|p| Arc::new(p.clone()) as _).collect(),
                    window,
                    cx,
                ),
                group(vec![Arc::new(alone.clone())], window, cx),
                group(vec![Arc::new(bare.clone())], window, cx),
            ];
            let center = DockItem::split(Axis::Vertical, items, &weak, window, cx);
            area.update(cx, |area, cx| area.set_center(center, window, cx));

            made = Some(Layout {
                tabbed,
                alone,
                bare,
                global: global.clone(),
            });
            // The box's input reads the window's root as a gpui-component Root.
            let host = cx.new(|_| Host { area, global });
            gpui_component::Root::new(host, window, cx)
        });
        cx.run_until_parked();

        (made.expect("the window was built"), cx)
    }

    actions!(search_box_tests, [Confirm]);

    // Stands in for a dialog that saves on Enter.
    struct Dialog {
        search: Entity<SearchBox>,
        confirmed: Rc<Cell<usize>>,
    }

    impl Render for Dialog {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .key_context("Dialog")
                .on_action(cx.listener(|this, _: &Confirm, _, _| {
                    this.confirmed.set(this.confirmed.get() + 1);
                }))
                .child(self.search.update(cx, |search, cx| search.element(cx)))
        }
    }

    #[gpui::test]
    fn enter_on_an_open_menu_picks_and_goes_no_further(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.bind_keys([KeyBinding::new("enter", Confirm, Some("Dialog"))]);
        });

        let confirmed = Rc::new(Cell::new(0));
        let mut made = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let search = cx.new(|cx| SearchBox::new("source-browser-search", "", window, cx));
            search.update(cx, |search, cx| {
                search.set_completions(Some(crate::suggest::criteria_provider()), cx)
            });
            made = Some(search.clone());

            let confirmed = confirmed.clone();
            let dialog = cx.new(|_| Dialog { search, confirmed });
            gpui_component::Root::new(dialog, window, cx)
        });
        let search = made.expect("the window was built");
        let handle = cx.update(|_, cx| search.read(cx).focus_handle(cx));
        cx.update(|window, _| window.focus(&handle));
        cx.run_until_parked();

        cx.simulate_input("art");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let query = cx.update(|_, cx| search.read(cx).query().to_string());
        assert_eq!(query, "artist:", "the menu took the press");
        assert_eq!(confirmed.get(), 0, "and the dialog never saw it");

        cx.simulate_keystrokes("enter");
        assert!(
            confirmed.get() > 0,
            "with no menu the press is the dialog's"
        );
    }

    // A box with something else holding the focus, and its rows in a menu that isn't its own.
    struct Menued {
        elsewhere: FocusHandle,
        search: Entity<SearchBox>,
        menu: Option<Entity<PopupMenu>>,
    }

    impl Render for Menued {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(div().track_focus(&self.elsewhere).child("elsewhere"))
                .child(self.search.update(cx, |search, cx| search.element(cx)))
                .children(self.menu.clone())
        }
    }

    fn pick(view: &Entity<Menued>, keys: &str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            view.update(cx, |this, cx| {
                window.focus(&this.elsewhere);
                let (search, elsewhere) = (this.search.clone(), this.elsewhere.clone());
                let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
                    let menu = menu.action_context(elsewhere);
                    search.update(cx, |search, cx| search.edit_items(menu, window, cx))
                });
                window.focus(&menu.focus_handle(cx));
                this.menu = Some(menu);
                cx.notify();
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_edit_rows_act_on_a_box_that_was_not_focused(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let mut made = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| Menued {
                elsewhere: cx.focus_handle(),
                search: cx.new(|cx| SearchBox::new("source-browser-search", "tide", window, cx)),
                menu: None,
            });
            made = Some(view.clone());
            gpui_component::Root::new(view, window, cx)
        });
        let view = made.expect("the window was built");
        let clipboard = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
        };
        let query = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| view.read(cx).search.read(cx).query().to_string())
        };

        // The first press lands on Cut even while it's off. The next skips to a row that's on:
        // Select All, with nothing selected or copied yet.
        pick(&view, "down down enter", cx);
        assert_eq!(clipboard(cx), None);

        pick(&view, "down down enter", cx);
        assert_eq!(clipboard(cx).as_deref(), Some("tide"), "Copy took it");
        assert_eq!(query(cx), "tide");

        pick(&view, "down enter", cx);
        assert_eq!(query(cx), "", "Cut emptied the box");

        // The selection went with the cut, so the second press skips Copy.
        pick(&view, "down down enter", cx);
        assert_eq!(query(cx), "tide", "Paste filled it again");
    }

    fn focus(panel: &Entity<Boxed>, cx: &mut VisualTestContext) {
        let handle = cx.update(|_, cx| panel.read(cx).focus.clone());
        cx.update(|window, _| window.focus(&handle));
        cx.run_until_parked();
    }

    fn holds(panel: &Entity<Boxed>, cx: &mut VisualTestContext) -> (bool, bool) {
        cx.update(|window, cx| {
            let panel = panel.read(cx);
            (
                panel.focus.is_focused(window),
                panel.search.read(cx).is_focused(window, cx),
            )
        })
    }

    fn id(panel: &Entity<Boxed>) -> EntityId {
        panel.entity_id()
    }

    #[gpui::test]
    fn a_row_box_takes_the_press_and_hands_the_next_one_on(cx: &mut TestAppContext) {
        let (layout, cx) = layout(cx);
        let alone = &layout.alone;
        cx.update(|_, cx| {
            let tabs = alone.read(cx).tab_panel.clone();
            assert!(
                panel::draws_own_header(&tabs, id(alone), cx),
                "a lone tab draws its own row"
            );
        });

        focus(alone, cx);
        cx.simulate_keystrokes("ctrl-l");
        assert_eq!(
            holds(alone, cx),
            (false, true),
            "the panel's own box took focus"
        );
        assert_eq!(layout.global.get(), 0, "and the global search wasn't asked");

        cx.simulate_keystrokes("ctrl-l");
        assert_eq!(
            layout.global.get(),
            1,
            "a second press goes on to the global search"
        );

        cx.simulate_keystrokes("escape");
        assert_eq!(
            holds(alone, cx),
            (true, false),
            "escape hands focus back to the panel"
        );
    }

    #[gpui::test]
    fn a_strip_box_follows_the_active_tab(cx: &mut TestAppContext) {
        let (layout, cx) = layout(cx);
        let [shown, hidden] = &layout.tabbed;
        cx.update(|_, cx| {
            let tabs = shown.read(cx).tab_panel.clone();
            assert!(
                !panel::draws_own_header(&tabs, id(shown), cx),
                "the strip carries the group"
            );
        });

        focus(shown, cx);
        cx.simulate_keystrokes("ctrl-l");
        assert_eq!(
            holds(shown, cx),
            (false, true),
            "the active tab's box took focus"
        );
        assert_eq!(holds(hidden, cx), (false, false), "and not the other tab's");
        assert_eq!(layout.global.get(), 0);

        cx.simulate_keystrokes("ctrl-l");
        assert_eq!(
            layout.global.get(),
            1,
            "a press from the strip box goes on too"
        );
    }

    #[gpui::test]
    fn a_panel_with_no_box_leaves_the_press_to_the_global_search(cx: &mut TestAppContext) {
        let (layout, cx) = layout(cx);

        focus(&layout.bare, cx);
        cx.simulate_keystrokes("ctrl-l");
        assert_eq!(layout.global.get(), 1);
        assert_eq!(
            holds(&layout.bare, cx),
            (true, false),
            "the panel kept focus here"
        );
    }
}
