//! The command palette: every command that runs from anywhere, found by typing. A command that
//! needs a choice asks for it in the same popup. The workspace opens it, closes it and runs what's
//! picked, since a command goes to the panel that had the focus before the palette took it.

use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, ScrollStrategy, SharedString, Size, Stateful, Subscription, WeakEntity,
    Window, div, prelude::*, px, relative, size, svg,
};
use gpui_component::input::{Backspace, MoveDown, MovePageDown, MovePageUp, MoveUp};
use gpui_component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_component::{Icon, VirtualListScrollHandle, v_virtual_list};

use rox_core::settings::{self, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::fold::fold;
use rox_panel_api::buttons::{self, StateCase, StateSpec};
use rox_panel_api::marks::MarkCache;
use rox_panel_api::panel::AppState;
use rox_panel_api::position_bound;
use rox_panel_api::query::search::{SearchBox, SearchEvent};
use rox_panel_kit::ui::kbd;
use rox_services::catalog::LibraryEvent;
use rox_services::player::AbState;

use crate::commands;
use crate::keymap::{self, Command, Group, Takes};
use crate::panels::controls;
use crate::panels::navigation::steer;
use crate::quick_play::modal_inner_width;
use crate::workspace::{self, Workspace, frame_size, modal_top};

const ID: &str = "open_command_palette";

const ROW_H: f32 = 44.;
const OPTION_H: f32 = 30.;
const HEAD_H: f32 = 26.;
const LIST_H: f32 = 460.;
const MODAL_GAP: f32 = 8.;
/// The frame's two side borders, which the search's inner width leaves out.
const BORDERS: f32 = 2.;

const PAGE_ROWS: isize = 8;

/// How many of the last run commands are kept.
const RECENT: usize = 5;

/// Commands with a state that reads as a fact about the player, not as a switch. They run like
/// any other.
const NOT_SWITCHES: &[&str] = &["ab_repeat", "sleep_off", "stop_playback", "toggle_playback"];

/// Commands with a state that close the palette all the same. The speeds are each picked once, and
/// the mini layout resizes the window to its own size, which can leave the palette no room.
const CLOSES: &[&str] = &["daycore", "nightcore", "normal_speed", "toggle_mini"];

pub enum PaletteEvent {
    Dismissed,
    /// `stays` keeps the palette up, for a switch whose new state shows in its row.
    Run {
        action: String,
        stays: bool,
    },
    /// Open the Keymap page with this search on it.
    Rebind(SharedString),
}

/// One command, or one with its argument.
struct Entry {
    action: String,
    command: &'static Command,
    label: SharedString,
    description: SharedString,
    text: Folded,
    /// How recently it ran, 0 the last.
    recent: Option<usize>,
}

struct Folded {
    label: String,
    description: String,
}

impl Folded {
    fn new(label: &str, description: &str) -> Self {
        Folded {
            label: fold(label),
            description: fold(description),
        }
    }
}

#[derive(Clone)]
enum Row {
    Head(SharedString),
    /// An index into the entries, or into a step's options.
    Item(usize),
}

/// The choice a command asks for before it runs.
struct Step {
    command: &'static Command,
    options: Vec<Choice>,
    /// The list of output devices the options were read from.
    devices: u64,
    /// The query and cursor to go back to.
    query: String,
    cursor: usize,
}

struct Choice {
    action: String,
    label: SharedString,
    text: Folded,
}

pub struct CommandPalette {
    state: AppState,
    workspace: WeakEntity<Workspace>,
    search: Entity<SearchBox>,
    query: String,
    entries: Vec<Entry>,
    step: Option<Step>,
    rows: Vec<Row>,
    /// A row, never a heading.
    cursor: usize,
    menu_row: Option<usize>,
    scroll: VirtualListScrollHandle,
    marks: MarkCache,
    /// Whether the panel focused before the palette has a list of sort orders to open.
    can_order: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PaletteEvent> for CommandPalette {}

impl Focusable for CommandPalette {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.read(cx).focus_handle(cx)
    }
}

impl CommandPalette {
    pub fn new(
        state: AppState,
        query: &str,
        can_order: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Entity<Self> {
        let workspace = cx.weak_entity();

        cx.new(|cx| {
            let search = cx.new(|cx| SearchBox::new("button-editor-action-search", "", window, cx));

            // A field made with text has its caret before it, and typing goes on after.
            search.update(cx, |search, cx| search.set_value(query, window, cx));

            let subscriptions = vec![
                cx.subscribe_in(&search, window, Self::on_search_event),
                cx.observe(&state.player, |_, _, cx| cx.notify()),
                cx.observe(&state.scrobbler, |_, _, cx| cx.notify()),
                cx.observe(&state.discord, |_, _, cx| cx.notify()),
                rox_services::player::observe_eq(cx),
                cx.subscribe(
                    &state.library,
                    |this: &mut Self, library, event: &LibraryEvent, cx| {
                        this.marks.apply(event, library.read(cx));
                        cx.notify();
                    },
                ),
            ];

            // Which views a window has is read off its workspace, which is still building this.
            cx.defer_in(window, |this, window, cx| {
                this.entries = entries(window, cx);
                this.refresh(cx);
            });

            CommandPalette {
                state,
                workspace,
                search,
                query: query.to_string(),
                entries: Vec::new(),
                step: None,
                rows: Vec::new(),
                cursor: 0,
                menu_row: None,
                scroll: VirtualListScrollHandle::new(),
                marks: MarkCache::default(),
                can_order,
                _subscriptions: subscriptions,
            }
        })
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.rows = match &self.step {
            Some(step) => step.rows(&self.query),
            None => rows(&self.entries, &self.query),
        };
        self.cursor = self.first_item();
        self.menu_row = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn first_item(&self) -> usize {
        self.rows
            .iter()
            .position(|row| matches!(row, Row::Item(_)))
            .unwrap_or(0)
    }

    fn on_search_event(
        &mut self,
        search: &Entity<SearchBox>,
        event: &SearchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SearchEvent::Changed => {
                let query = search.read(cx).query();

                // The field reports what this puts in it too.
                if query == self.query {
                    return;
                }
                self.query = query.to_string();
                self.refresh(cx);
            }

            SearchEvent::Submitted => self.activate(self.cursor, window, cx),

            SearchEvent::Dismissed => cx.emit(PaletteEvent::Dismissed),

            SearchEvent::FocusChanged => {}
        }
    }

    fn put_query(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.query = text.to_string();
        self.search
            .update(cx, |search, cx| search.set_value(text, window, cx));
    }

    fn move_cursor(&mut self, delta: isize, cx: &mut Context<Self>) {
        let ix = stepped(&self.rows, self.cursor, delta);
        if ix == self.cursor {
            return;
        }
        self.cursor = ix;

        // Going up to the first of a group brings its heading along.
        let headed = delta < 0 && ix > 0 && matches!(self.rows[ix - 1], Row::Head(_));
        let shown = if headed { ix - 1 } else { ix };
        self.scroll.scroll_to_item(shown, ScrollStrategy::Top);
        cx.notify();
    }

    fn action(&self, ix: usize) -> Option<&str> {
        let Some(Row::Item(item)) = self.rows.get(ix) else {
            return None;
        };

        Some(match &self.step {
            Some(step) => &step.options[*item].action,
            None => &self.entries[*item].action,
        })
    }

    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.action(ix).map(str::to_string) else {
            return;
        };
        self.cursor = ix;
        cx.notify();

        if !self.ready(&action, window, cx) {
            return;
        }

        if self.step.is_none()
            && let Some(step) = self.step_for(&action, window, cx)
        {
            let key = step.placeholder();
            self.step = Some(step);
            self.search
                .update(cx, |search, cx| search.set_hint(key, window, cx));
            self.put_query("", window, cx);
            self.refresh(cx);

            // The layout showing is listed, but switching to it can go nowhere.
            self.cursor = (0..self.rows.len())
                .find(|ix| {
                    self.action(*ix)
                        .is_some_and(|action| self.ready(action, window, cx))
                })
                .unwrap_or(self.cursor);
            return;
        }

        let stays = self.step.is_none() && stays(&action);
        remember(&action);
        cx.emit(PaletteEvent::Run { action, stays });
    }

    /// What `action` asks for first. None for one that takes nothing, or that has what it takes.
    fn step_for(&self, action: &str, window: &Window, cx: &App) -> Option<Step> {
        let (id, arg) = keymap::split(action);
        if arg.is_some() {
            return None;
        }

        let command = keymap::command(id)?;
        commands::prepare(id, cx);
        let options = choices(command, window, cx);

        // Its bare form is the only one there is.
        if command.runs_bare() && options.len() < 2 {
            return None;
        }

        Some(Step {
            command,
            options,
            devices: commands::device_lists(),
            query: self.query.clone(),
            cursor: self.cursor,
        })
    }

    /// Reads the output devices again once a new list of them is in, with the cursor kept on the
    /// one it was on.
    fn take_devices(&mut self, window: &Window, cx: &mut Context<Self>) {
        let lists = commands::device_lists();
        let held = self.action(self.cursor).map(str::to_string);
        let Some(step) = &mut self.step else {
            return;
        };
        if step.command.takes != Some(Takes::OutputDevice) || step.devices == lists {
            return;
        }

        step.options = choices(step.command, window, cx);
        step.devices = lists;
        self.rows = step.rows(&self.query);
        self.cursor = (0..self.rows.len())
            .find(|ix| self.action(*ix) == held.as_deref())
            .unwrap_or_else(|| self.first_item());
    }

    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(step) = self.step.take() else {
            return;
        };

        self.search.update(cx, |search, cx| {
            search.set_hint("button-editor-action-search", window, cx)
        });
        self.put_query(&step.query, window, cx);
        self.refresh(cx);
        self.cursor = step.cursor;
        self.scroll.scroll_to_item(step.cursor, ScrollStrategy::Top);
        window.focus(&self.search.read(cx).focus_handle(cx));
    }

    /// Puts the cursor on the row a menu opens for.
    fn point_at(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_row = Some(ix);
        self.cursor = ix;
        window.focus(&self.search.read(cx).focus_handle(cx));
        cx.notify();
    }

    /// Whether running `action` would do anything as things stand. A command that says itself why
    /// it can't, in a message, counts as ready.
    fn ready(&self, action: &str, window: &Window, cx: &App) -> bool {
        let (id, arg) = keymap::split(action);
        let player = self.state.player.read(cx);
        let library = self.state.library.read(cx);

        let picked = || self.state.selection.read(cx).tracks();
        let local = |ids: &[i64]| ids.iter().any(|id| !library.local_ids(&[*id]).is_empty());
        let playing = || player.now_playing().map(|now| now.key);
        let positioned = || playing().filter(|_| position_bound::allowed(&self.state, cx));

        match id {
            "toggle_playback" | "stop_playback" | "next_track" | "previous_track" => {
                player.is_active() || player.keeps_saved_session()
            }

            "seek_backward" | "seek_forward" | "step_backward" | "step_forward" | "go_to_time"
            | "jump_to_playing" => playing().is_some(),

            "ab_repeat" | "bookmark" | "bookmark_named" | "cue" => positioned().is_some(),

            "ab_clear" => player.ab_state() != AbState::Off,

            "prev_bookmark" | "next_bookmark" => {
                positioned().is_some_and(|key| !library.bookmarks_for(&key).is_empty())
            }

            "cue_prev" | "cue_next" => {
                positioned().is_some_and(|key| !self.state.cues.read(cx).for_key(&key).is_empty())
            }

            "cue_clear" => {
                playing().is_some_and(|key| !self.state.cues.read(cx).for_key(&key).is_empty())
            }

            "toggle_favourite" => playing().is_some_and(|key| library.id_for_key(&key).is_some()),

            "play_similar" => {
                settings::similarity_ready()
                    && playing().is_some_and(|key| library.id_for_key(&key).is_some())
            }

            "sleep_off" => player.sleep_remaining().is_some(),

            "clear_queue" => !player.queued_up_to(1).is_empty(),

            "abort_scan" => library.scanning(),

            "rename_track" => picked().first().is_some_and(|id| local(&[*id])),

            "edit_tags" => local(picked()),

            "trash_selection" | "play_next" | "add_to_queue" => !picked().is_empty(),

            "pick_order" => self.can_order,

            "reopen_closed_panel" => workspace::closed::len(cx) > 0,

            "view_back" => steer::steps(window, cx).is_some_and(|(back, _)| back),

            "view_forward" => steer::steps(window, cx).is_some_and(|(_, forward)| forward),

            "next_view" | "prev_view" | "toggle_navigation_fold" => {
                steer::steps(window, cx).is_some()
            }

            // The panels with sort orders have a search box of their own.
            "focus_search" if self.can_order => true,

            "focus_search" | "toggle_mini" | "convert_layout_to_canvas" => self
                .workspace
                .upgrade()
                .is_some_and(|ws| ws.read(cx).can_run(id, cx)),

            "switch_layout" => match arg {
                Some(name) => self
                    .workspace
                    .upgrade()
                    .is_some_and(|ws| ws.read(cx).can_switch_to(name)),
                None => !settings::layouts::names().is_empty(),
            },

            "run_plugin_action" if arg.is_none() => {
                keymap::command(id).is_some_and(|command| !choices(command, window, cx).is_empty())
            }

            _ => commands::ready(id, arg, &self.state, cx).unwrap_or(true),
        }
    }

    /// The state a row shows, and whether it's lit.
    fn case(&self, action: &str, live: &buttons::Live) -> Option<&'static StateCase> {
        let (id, arg) = keymap::split(action);
        let spec = switch(id)?;
        let live = buttons::Live {
            arg,
            ..live.clone()
        };
        let case = (spec.read)(&live);

        spec.cases.iter().find(|held| held.id == case)
    }

    /// Whether a choice is the one in use: the layout or the view showing, or the speed playing.
    fn chosen(&self, action: &str, live: &buttons::Live) -> bool {
        let (id, arg) = keymap::split(action);
        if arg.is_none() || id == keymap::JUMP_TO_PLAYING {
            return false;
        }

        let live = buttons::Live {
            arg,
            ..live.clone()
        };
        spec(id).is_some_and(|spec| (spec.read)(&live) == "active")
    }

    fn reads_saved(&self, ix: usize) -> bool {
        self.action(ix).is_some_and(|action| {
            let (id, arg) = keymap::split(action);
            arg.is_some() && spec(id).is_some_and(|spec| buttons::needs_saved(spec.id))
        })
    }

    // ── Drawing ──

    fn drawn_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let marks = controls::playing_marks(&mut self.marks, &self.state, true, cx);
        let mut shell = controls::shell(window, cx);
        shell.views = steer::showing(window.window_handle(), cx, None);
        if range.clone().any(|ix| self.reads_saved(ix)) {
            commands::read_saved(&mut shell);
        }

        let live = buttons::Live {
            player: self.state.player.read(cx),
            library: self.state.library.read(cx),
            scrobbler: self.state.scrobbler.read(cx),
            discord: self.state.discord.read(cx),
            marks,
            shell,
            arg: None,
        };

        range
            .filter_map(|ix| match self.rows.get(ix)? {
                Row::Head(label) => Some(head(ix, label.clone())),
                Row::Item(item) => Some(self.item(ix, *item, &live, window, cx)),
            })
            .collect()
    }

    fn item(
        &self,
        ix: usize,
        item: usize,
        live: &buttons::Live,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let (action, command, label, description) = match &self.step {
            Some(step) => {
                let choice = &step.options[item];
                (&choice.action, step.command, &choice.label, None)
            }

            None => {
                let entry = &self.entries[item];
                let description = Some(entry.description.clone());
                (&entry.action, entry.command, &entry.label, description)
            }
        };

        let ready = self.ready(action, window, cx);
        let chosen = self.chosen(action, live);
        let case = self.case(action, live).filter(|_| ready);
        let opens = self.step.is_none() && command.takes.is_some() && !action.contains(':');

        let note = match (ready, chosen) {
            (true, true) if command.takes == Some(Takes::Layout) => Some(rox_i18n::t!(
                "button-layout-leave",
                name = keymap::split(action).1.unwrap_or_default()
            )),
            (false, false) => Some(rox_i18n::t!("command-palette-unavailable")),
            _ => None,
        };
        let (ink, dim) = match ready || chosen {
            true => (palette::text(), palette::text_secondary()),
            false => (palette::text_faint(), palette::text_faint()),
        };

        div()
            .id(("command-palette-row", ix))
            .w_full()
            .h(px(row_h(self.step.is_some())))
            .px(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .when(ready, |d| d.cursor_pointer())
            .when(self.cursor == ix, |d| {
                d.bg(palette::alpha(palette::accent(), 0x26))
            })
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.search.read(cx).focus_handle(cx));
                this.activate(ix, window, cx)
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.point_at(ix, window, cx)
                }),
            )
            .child(
                svg()
                    .path(glyph(command, live))
                    .flex_none()
                    .size(px(16.))
                    .text_color(if ready || chosen {
                        palette::text_muted()
                    } else {
                        dim
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .line_height(relative(1.3))
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_color(ink)
                            .child(label.clone()),
                    )
                    .children(description.map(|description| {
                        div()
                            .w_full()
                            .truncate()
                            .text_xs()
                            .text_color(dim)
                            .child(description)
                    })),
            )
            .children(note.map(|note| {
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(note)
            }))
            .children(case.map(|case| {
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(match case.color {
                        "accent" => palette::accent(),
                        _ => palette::text_muted(),
                    })
                    .child(rox_i18n::t!(case.label_key))
            }))
            .children(
                keymap::shortcut(action)
                    .filter(|_| ready)
                    .map(|chord| kbd(chord.into())),
            )
            .when(chosen, |d| d.child(icon(icons::CHECK, palette::accent())))
            .when(opens, |d| {
                d.child(icon(icons::CHEVRON_RIGHT, palette::text_muted()))
            })
    }

    fn top_row(&mut self, cx: &mut Context<Self>) -> Div {
        let chip = self.step.as_ref().map(|step| {
            div()
                .id("command-palette-step")
                .flex_none()
                .max_w(px(220.))
                .truncate()
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .rounded(tokens::RADIUS)
                .bg(palette::bg_control())
                .border_1()
                .border_color(palette::border_light())
                .cursor_pointer()
                .hover(|d| d.bg(palette::bg_control_hover_opaque()))
                .on_click(cx.listener(|this, _, window, cx| this.step_back(window, cx)))
                .child(step.command.label())
        });

        div()
            .flex_none()
            .p(tokens::SPACE_SM)
            .border_b_1()
            .border_color(palette::border())
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .children(chip)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.search.update(cx, |search, cx| search.element(cx))),
            )
    }

    fn hint(&self) -> Div {
        div()
            .flex_none()
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .border_t_1()
            .border_color(palette::border())
            .text_xs()
            .text_color(palette::text_muted())
            .child(match self.step {
                Some(_) => rox_i18n::t!("command-palette-hint-step"),
                None => rox_i18n::t!("command-palette-hint"),
            })
    }

    fn list(&self, cx: &mut Context<Self>) -> Div {
        let heights: Rc<Vec<Size<Pixels>>> = Rc::new(
            self.rows
                .iter()
                .map(|row| {
                    let height = match row {
                        Row::Head(_) => HEAD_H * palette::font_scale(),
                        Row::Item(_) => row_h(self.step.is_some()),
                    };
                    size(px(0.), px(height))
                })
                .collect(),
        );

        if heights.is_empty() {
            return div()
                .h(px(row_h(false)))
                .flex()
                .items_center()
                .justify_center()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("picker-no-matches"));
        }

        let full = heights
            .iter()
            .fold(px(0.), |total, size| total + size.height);
        let list = v_virtual_list(
            cx.entity(),
            "command-palette-rows",
            heights,
            |this, range, window, cx| this.drawn_rows(range, window, cx),
        )
        .track_scroll(&self.scroll)
        .size_full();

        div()
            .min_h_0()
            .h(full.min(px(LIST_H * palette::font_scale())))
            .child(list)
    }

    /// The search that finds `action` on the Keymap page. None for one that page has no row for.
    fn rebind_search(&self, ix: usize) -> Option<SharedString> {
        let action = self.action(ix)?;

        keymap::bindable()
            .any(|command| command.id == action)
            .then(|| keymap::action_label(action))
    }
}

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.take_devices(window, cx);

        let weak = cx.entity().downgrade();
        let list = self
            .list(cx)
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
                if event.button == MouseButton::Right {
                    this.menu_row = None;
                }
            }))
            .context_menu(move |menu, _, cx| {
                let Some(this) = weak.upgrade() else {
                    return menu;
                };
                let view = this.read(cx);
                let Some(search) = view.menu_row.and_then(|ix| view.rebind_search(ix)) else {
                    return menu;
                };

                let this = this.downgrade();
                menu.item(
                    PopupMenuItem::new(rox_i18n::t!("command-palette-change-shortcut"))
                        .icon(Icon::default().path(icons::KEYBOARD))
                        .on_click(move |_, _, cx| {
                            this.update(cx, |_, cx| cx.emit(PaletteEvent::Rebind(search.clone())))
                                .ok();
                        }),
                )
            });

        div()
            .w(modal_inner_width(window) + px(BORDERS))
            .max_h(frame_size(window).height - modal_top(window) - px(MODAL_GAP))
            .flex()
            .flex_col()
            .bg(palette::bg_menu_opaque())
            .rounded(tokens::RADIUS)
            .border_1()
            .border_color(palette::border_light())
            .shadow_md()
            .occlude()
            .key_context("SearchInput")
            // The single-line input swallows up, down and the page keys, so the list goes first.
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.move_cursor(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.move_cursor(1, cx)))
            .capture_action(
                cx.listener(|this, _: &MovePageUp, _, cx| this.move_cursor(-PAGE_ROWS, cx)),
            )
            .capture_action(
                cx.listener(|this, _: &MovePageDown, _, cx| this.move_cursor(PAGE_ROWS, cx)),
            )
            .capture_action(cx.listener(|this, _: &Backspace, window, cx| {
                if this.step.is_some() && this.query.is_empty() {
                    cx.stop_propagation();
                    this.step_back(window, cx);
                }
            }))
            // Before the field, which clears its text on the first Escape.
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.step.is_some() {
                    cx.stop_propagation();
                    this.step_back(window, cx);
                }
            }))
            .child(self.top_row(cx))
            .child(list)
            .child(self.hint())
    }
}

fn row_h(option: bool) -> f32 {
    let base = if option { OPTION_H } else { ROW_H };
    base * palette::font_scale()
}

fn icon(path: &'static str, color: gpui::Rgba) -> impl IntoElement {
    svg().path(path).flex_none().size(px(14.)).text_color(color)
}

fn head(ix: usize, label: SharedString) -> Stateful<Div> {
    div()
        .id(("command-palette-row", ix))
        .w_full()
        .h(px(HEAD_H * palette::font_scale()))
        .px(tokens::SPACE_SM)
        .pb(tokens::SPACE_XS)
        .flex()
        .items_end()
        .text_xs()
        .text_color(palette::text_muted())
        .child(label)
}

// ── What's listed ──

/// The commands that run from anywhere, then the recent ones that carry an argument.
fn entries(window: &Window, cx: &App) -> Vec<Entry> {
    let recent = Settings::load().windows.recent_commands;
    let entry = |action: &str, command: &'static Command| {
        let label = keymap::action_label(action);
        let description = command.description();

        Entry {
            action: action.to_string(),
            command,
            text: Folded::new(&label, &description),
            label,
            description,
            recent: recent.iter().position(|held| held == action),
        }
    };

    let mut entries: Vec<Entry> = Group::ALL
        .iter()
        .flat_map(|group| keymap::global_commands().filter(move |c| c.group == *group))
        .filter(|command| command.id != ID)
        .map(|command| entry(command.id, command))
        .collect();

    for action in &recent {
        let (id, Some(arg)) = keymap::split(action) else {
            continue;
        };
        let Some(command) = keymap::command(id) else {
            continue;
        };

        // A layout or a view can be gone since it was last picked.
        let there = match command.takes {
            Some(Takes::Layout | Takes::View | Takes::PluginAction | Takes::Speed) => {
                choices(command, window, cx)
                    .iter()
                    .any(|choice| choice.action == *action)
            }
            Some(takes) => commands::still_there(takes, arg),
            None => false,
        };
        if there {
            entries.push(entry(action, command));
        }
    }

    entries
}

/// What a command's argument can be here. One that also runs without has that first.
fn choices(command: &'static Command, window: &Window, cx: &App) -> Vec<Choice> {
    let views = || steer::view_names(window.window_handle(), cx, None);
    let Some(argument) = controls::argument(command.id, views) else {
        return Vec::new();
    };

    argument
        .options
        .into_iter()
        .filter(|(arg, _)| !arg.is_empty() || command.runs_bare())
        .map(|(arg, label)| Choice {
            action: match arg.is_empty() {
                true => command.id.to_string(),
                false => keymap::with_arg(command.id, &arg),
            },
            text: Folded::new(&label, ""),
            label,
        })
        .collect()
}

impl Step {
    fn rows(&self, query: &str) -> Vec<Row> {
        ranked(
            self.options.iter().map(|choice| (&choice.text, None)),
            query,
        )
        .into_iter()
        .map(Row::Item)
        .collect()
    }

    fn placeholder(&self) -> &'static str {
        match self.command.takes {
            Some(Takes::Layout) => "button-editor-layout-none",
            Some(Takes::View) => "button-editor-view-none",
            Some(Takes::PluginAction) => "button-editor-plugin-action-none",
            Some(Takes::Speed) => "button-editor-speed-none",
            Some(_) => "query-search",
            None => "button-editor-action-search",
        }
    }
}

/// The recent commands, then the rest under their groups. With a query, one list of what matches.
fn rows(entries: &[Entry], query: &str) -> Vec<Row> {
    if !query.trim().is_empty() {
        // One run before with an argument doesn't lead: typing "rate playing" and pressing Enter
        // must ask for the stars again, never give the last ones a second time.
        let texts = entries.iter().map(|entry| {
            let bare = keymap::split(&entry.action).1.is_none();
            (&entry.text, entry.recent.filter(|_| bare))
        });
        return ranked(texts, query).into_iter().map(Row::Item).collect();
    }

    let mut recent: Vec<(usize, usize)> = entries
        .iter()
        .enumerate()
        .filter_map(|(ix, entry)| Some((entry.recent?, ix)))
        .collect();
    recent.sort_unstable();

    let mut rows = Vec::new();
    if !recent.is_empty() {
        rows.push(Row::Head(rox_i18n::t!("command-palette-recent")));
        rows.extend(recent.into_iter().map(|(_, ix)| Row::Item(ix)));
    }

    for group in Group::ALL {
        let mut listed = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.command.group == *group && entry.recent.is_none())
            .peekable();

        if listed.peek().is_some() {
            rows.push(Row::Head(group.label().into()));
            rows.extend(listed.map(|(ix, _)| Row::Item(ix)));
        }
    }

    rows
}

/// The items every word of `query` is in, the best first. Among equals the recent ones lead, then
/// the order they came in.
fn ranked<'a>(items: impl Iterator<Item = (&'a Folded, Option<usize>)>, query: &str) -> Vec<usize> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();

    let mut found: Vec<(Place, usize, usize)> = items
        .enumerate()
        .filter_map(|(ix, (text, recent))| {
            let place = place(text, query.trim(), &words)?;
            Some((place, recent.unwrap_or(usize::MAX), ix))
        })
        .collect();
    found.sort_unstable();

    found.into_iter().map(|(_, _, ix)| ix).collect()
}

/// Where a query was found, the best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    LabelStart,
    WordStart,
    Label,
    Description,
}

/// The worst place any of the words is in, so "toggle eq" doesn't rank every toggle alike. A label
/// that starts with the query whole is the best match however many words it has.
fn place(text: &Folded, query: &str, words: &[&str]) -> Option<Place> {
    let worst = words
        .iter()
        .map(|word| word_place(text, word))
        .try_fold(Place::LabelStart, |worst, place| {
            place.map(|place| worst.max(place))
        })?;

    Some(match text.label.starts_with(query) {
        true => Place::LabelStart,
        false => worst,
    })
}

fn word_place(text: &Folded, word: &str) -> Option<Place> {
    let label = text
        .label
        .match_indices(word)
        .map(|(at, _)| match text.label[..at].chars().next_back() {
            None => Place::LabelStart,
            Some(before) if before.is_alphanumeric() => Place::Label,
            Some(_) => Place::WordStart,
        })
        .min();

    label.or_else(|| {
        text.description
            .contains(word)
            .then_some(Place::Description)
    })
}

/// `cursor` moved `delta` items, past the headings and held to the list's ends.
fn stepped(rows: &[Row], cursor: usize, delta: isize) -> usize {
    let items: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, row)| matches!(row, Row::Item(_)))
        .map(|(ix, _)| ix)
        .collect();
    let Some(at) = items.iter().position(|ix| *ix == cursor) else {
        return cursor;
    };

    let to = (at as isize + delta).clamp(0, items.len() as isize - 1);
    items[to as usize]
}

// ── Switches ──

fn spec(id: &str) -> Option<&'static StateSpec> {
    buttons::STATES.iter().find(|spec| spec.action == id)
}

/// The state behind a command that flips a switch or steps through a setting's values.
fn switch(id: &str) -> Option<&'static StateSpec> {
    let takes = keymap::command(id)?.takes.is_some();

    spec(id).filter(|_| !takes && !NOT_SWITCHES.contains(&id))
}

/// A command's glyph, the one of the state it's in where it has any. Shuffle's off state is
/// an ordered list, which nobody looks for under Toggle Shuffle.
fn glyph(command: &Command, live: &buttons::Live) -> &'static str {
    spec(command.id)
        .filter(|_| command.takes.is_none() && command.id != "toggle_shuffle")
        .and_then(|spec| {
            let case = (spec.read)(live);
            spec.cases.iter().find(|held| held.id == case)
        })
        .map_or_else(|| command.icon(), |case| case.icon)
}

fn stays(action: &str) -> bool {
    switch(action).is_some() && !CLOSES.contains(&action)
}

// ── Recent commands ──

fn remember(action: &str) {
    let action = action.to_string();
    Settings::update(move |s| note_run(&mut s.windows.recent_commands, action));
}

fn note_run(recent: &mut Vec<String>, action: String) {
    recent.retain(|held| *held != action && keymap::dispatches(held));
    recent.insert(0, action);
    recent.truncate(RECENT);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(items: &[(&str, &str, Option<usize>)], query: &str) -> Vec<String> {
        let texts: Vec<(Folded, Option<usize>)> = items
            .iter()
            .map(|(label, description, recent)| (Folded::new(label, description), *recent))
            .collect();

        ranked(texts.iter().map(|(text, recent)| (text, *recent)), query)
            .into_iter()
            .map(|ix| items[ix].0.to_string())
            .collect()
    }

    fn plain(labels: &[&'static str], query: &str) -> Vec<String> {
        let items: Vec<_> = labels.iter().map(|label| (*label, "", None)).collect();
        found(&items, query)
    }

    #[test]
    fn a_label_that_starts_with_it_leads_and_a_description_comes_last() {
        let items = [
            ("Pick Order", "Play the queue at random", None),
            ("Replay", "", None),
            ("Similar Play", "", None),
            ("Play Next", "", None),
        ];

        assert_eq!(
            found(&items, "play"),
            ["Play Next", "Similar Play", "Replay", "Pick Order"]
        );
    }

    #[test]
    fn every_word_has_to_be_there_in_any_order() {
        let labels = ["Toggle Equalizer", "Toggle Shuffle", "Equalizer"];

        assert_eq!(plain(&labels, "equal tog"), ["Toggle Equalizer"]);
        assert!(plain(&labels, "toggle lyrics").is_empty());
    }

    #[test]
    fn the_worst_placed_word_decides_unless_the_label_starts_with_them_all() {
        let items = [
            ("Toggle Mute", "Silence the volume", None),
            ("Volume Toggle", "", None),
        ];
        assert_eq!(found(&items, "toggle volume")[0], "Volume Toggle");

        assert_eq!(
            plain(&["Next Play", "Play Next"], "play next"),
            ["Play Next", "Next Play"]
        );
    }

    #[test]
    fn recent_ones_lead_only_among_equals() {
        let items = [
            ("Open Stats", "", None),
            ("Open Lyrics", "", Some(1)),
            ("Open Chat", "", Some(0)),
            ("Reopen", "", Some(2)),
        ];

        assert_eq!(
            found(&items, "open"),
            ["Open Chat", "Open Lyrics", "Open Stats", "Reopen"]
        );
    }

    #[test]
    fn case_and_accents_are_folded_both_ways() {
        assert_eq!(plain(&["Égaliseur"], "egal"), ["Égaliseur"]);
        assert_eq!(plain(&["Egaliseur"], "ÉGAL"), ["Egaliseur"]);
        assert_eq!(plain(&["Größe ändern"], "grosse"), ["Größe ändern"]);
        assert_eq!(plain(&["Открыть очередь"], "ОЧЕРЕДЬ"), ["Открыть очередь"]);
    }

    /// Japanese and Chinese labels have no spaces, so a word from the middle still has to match.
    #[test]
    fn a_label_without_spaces_matches_from_the_middle() {
        assert_eq!(
            plain(&["次の再生", "再生を停止"], "再生"),
            ["再生を停止", "次の再生"]
        );
        assert_eq!(plain(&["打开均衡器"], "均衡"), ["打开均衡器"]);
    }

    #[test]
    fn every_command_is_found_by_its_own_label_in_every_language() {
        for locale in rox_i18n::LOCALES {
            rox_i18n::pin_thread_locale(locale.id);

            for command in keymap::global_commands() {
                let text = Folded::new(&command.label(), &command.description());
                let hit = ranked(std::iter::once((&text, None)), &command.label());
                assert_eq!(hit, [0], "{} in {}", command.id, locale.id);
            }
        }
    }

    #[test]
    fn the_cursor_skips_headings_and_stops_at_the_ends() {
        let rows = [
            Row::Head("a".into()),
            Row::Item(0),
            Row::Head("b".into()),
            Row::Item(1),
            Row::Item(2),
        ];

        assert_eq!(stepped(&rows, 1, 1), 3);
        assert_eq!(stepped(&rows, 3, -1), 1);
        assert_eq!(stepped(&rows, 1, -1), 1);
        assert_eq!(stepped(&rows, 1, 8), 4);
        assert_eq!(stepped(&[], 0, 1), 0);
    }

    #[test]
    fn a_run_moves_to_the_front_and_a_command_that_went_is_dropped() {
        let mut recent = vec!["gone_command".to_string(), "open_stats".to_string()];

        note_run(&mut recent, "switch_layout:Cinema".to_string());
        assert_eq!(recent, ["switch_layout:Cinema", "open_stats"]);

        note_run(&mut recent, "open_stats".to_string());
        assert_eq!(recent, ["open_stats", "switch_layout:Cinema"]);

        for id in ["next_track", "previous_track", "volume_up", "volume_down"] {
            note_run(&mut recent, id.to_string());
        }
        assert_eq!(recent.len(), RECENT);
        assert_eq!(recent[0], "volume_down");
    }

    #[test]
    fn a_typed_command_comes_before_the_one_run_with_an_argument() {
        let command = keymap::command("rate_playing").unwrap();
        let entries =
            [("rate_playing", None), ("rate_playing:4", Some(0))].map(|(action, recent)| {
                let label = keymap::action_label(action);

                Entry {
                    action: action.to_string(),
                    command,
                    text: Folded::new(&label, ""),
                    label,
                    description: SharedString::default(),
                    recent,
                }
            });

        let found = rows(&entries, &command.label().to_lowercase());
        assert!(matches!(found[..], [Row::Item(0), Row::Item(1)]));
    }

    #[test]
    fn typing_narrows_thousands_of_options() {
        let texts: Vec<Folded> = (0..20_000)
            .map(|n| Folded::new(&format!("Genre {n}"), ""))
            .collect();

        let found = ranked(texts.iter().map(|text| (text, None)), "genre 1999");
        assert_eq!(found.len(), 12);
        assert_eq!(found[0], 1999);
    }

    #[test]
    fn a_switch_stays_and_the_rest_closes() {
        assert!(stays("toggle_mute"));

        for action in [
            "toggle_playback",
            "toggle_mini",
            "nightcore",
            "normal_speed",
            "edit_tags",
            "switch_layout:Cinema",
            "set_speed:1.5",
        ] {
            assert!(!stays(action), "{action}");
        }

        for id in NOT_SWITCHES.iter().chain(CLOSES) {
            assert!(keymap::command(id).is_some(), "{id}");
        }
    }
}
