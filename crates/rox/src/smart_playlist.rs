use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, Focusable, KeyBinding, Pixels, ScrollHandle,
    SharedString, Subscription, UniformListScrollHandle, Window, actions, div, prelude::*, px,
    relative, size, svg, uniform_list,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::text::TextView;

use rox_core::settings::orders;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::order::{Kind, Order, Sort, choices, keys, row_values};
use rox_library::playlists::{SmartDef, Stored};
use rox_library::projection::{Slip, SortKey, slip};
use rox_panel_api::order::{self as order_ui, PreviewValue};
use rox_panel_api::panel::{AppState, Captions, arrange_editor_captioned};
use rox_panel_api::query::search::{SearchBox, SearchEvent};
use rox_panel_api::query::syntax::{syntax_button, syntax_sheet};
use rox_panel_api::suggest;
use rox_panel_api::unsaved::{self, Leaving};
use rox_panel_kit::ui::{self as settings_ui, Seg, kbd_line, section, small_button};
use rox_panel_kit::{PlaceholderKey as _, choices_shared};
use rox_services::backdrop::WindowBackdrop;

use crate::query_rules::{RuleEditor, RulesEvent, note};

const CONTROLS_W: Pixels = px(340.);

const LABEL_W: Pixels = px(64.);

const ROW_H: Pixels = px(22.);

/// The width a matched row keeps for one of the order's values.
const VALUE_W: Pixels = px(72.);

/// How many of the order's values a matched row shows in a window `width` wide: those that
/// fit in under half the row, and one at the least.
fn values_shown(width: Pixels) -> usize {
    let row = width - CONTROLS_W - tokens::SPACE_MD * 2.;

    usize::max((row * 0.45 / VALUE_W) as usize, 1)
}

/// The keys the editor builds an order from: the ones a list of tracks sorts by and a
/// track's genre, then any other key the order being edited has, so a sort this window
/// doesn't offer still shows and can be taken out.
fn sort_keys(placed: &[Sort]) -> Vec<SortKey> {
    let mut all = keys(Kind::Track);
    all.push(SortKey::Genre);

    order_ui::editor_keys(all, placed)
}

/// The keys a matched track shows its values under: the order's, less the two every row
/// shows anyway.
fn value_keys(sorts: &[Sort]) -> Vec<SortKey> {
    sorts
        .iter()
        .map(|sort| sort.key)
        .filter(|key| !matches!(key, SortKey::Title | SortKey::Artist))
        .collect()
}

actions!(smart_playlist, [Save]);

const CONTEXT: &str = "SmartPlaylist";

/// Enter saves except from a button, where it presses the button.
const SAVE_CONTEXT: &str = "SmartPlaylist && !FocusedControl";

pub fn bindings() -> Vec<KeyBinding> {
    vec![KeyBinding::new("enter", Save, Some(SAVE_CONTEXT))]
}

/// What's wrong with the query, when it says something the language doesn't take.
pub(crate) fn query_note(query: &str) -> Option<SharedString> {
    Some(match slip(query)? {
        Slip::Unknown(field) => rox_i18n::t!("smart-playlist-unknown-field", field = field),
        Slip::Days(term) => rox_i18n::t!("smart-playlist-slip-days", term = term),
        Slip::Number { term, field } => {
            rox_i18n::t!("smart-playlist-slip-number", term = term, field = field)
        }
        Slip::Stars => rox_i18n::t!("smart-playlist-slip-stars"),
        Slip::Year => rox_i18n::t!("smart-playlist-slip-year"),
        Slip::Folder => rox_i18n::t!("smart-playlist-slip-folder"),
        Slip::Lyrics(term) => rox_i18n::t!("smart-playlist-slip-lyrics", term = term),
        Slip::Unit(word) => rox_i18n::t!("smart-playlist-slip-unit", word = word),
        Slip::Or(word) => rox_i18n::t!("smart-playlist-slip-or", word = word),
        Slip::And(word) => rox_i18n::t!("smart-playlist-slip-and", word = word),
        Slip::Not(word) => rox_i18n::t!("smart-playlist-slip-not", word = word),
        Slip::Hyphen(term) => rox_i18n::t!("smart-playlist-slip-hyphen", term = term),
    })
}

#[derive(Debug, PartialEq)]
enum Commit {
    Create,
    Update(i64),
    Rename(i64),
}

/// A locked definition is one this build can't read, so writing ours would lose it.
fn save_plan(id: Option<i64>, locked: bool) -> Commit {
    match (id, locked) {
        (None, _) => Commit::Create,
        (Some(id), true) => Commit::Rename(id),
        (Some(id), false) => Commit::Update(id),
    }
}

/// The note over a definition this build can't edit, or none when it can.
fn locked_note(stored: &Stored) -> Option<&'static str> {
    match stored {
        Stored::Newer(_) => Some("smart-playlist-locked"),
        Stored::Damaged(_) => Some("smart-playlist-damaged"),
        Stored::Absent | Stored::Readable(_) => None,
    }
}

/// A definition the editor shows but never saves.
struct Lock {
    raw: SharedString,
    note: &'static str,
}

/// A fence longer than any backtick run inside, so the definition renders verbatim.
fn code_block(raw: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in raw.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }

    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}\n{raw}\n{fence}")
}

/// `folder` is where a new playlist goes, the top level when it's none.
pub fn open(state: AppState, id: Option<i64>, folder: Option<i64>, cx: &mut App) {
    open_window(state, id, folder, None, cx);
}

/// A new smart playlist, filled in with `def`.
pub(crate) fn open_with(state: AppState, def: SmartDef, cx: &mut App) {
    open_window(state, None, None, Some(def), cx);
}

fn open_window(
    state: AppState,
    id: Option<i64>,
    folder: Option<i64>,
    draft: Option<SmartDef>,
    cx: &mut App,
) {
    let verb = if id.is_some() {
        "smart-playlist-edit-title"
    } else {
        "smart-playlist-new-title"
    };
    let title = move || {
        rox_i18n::t!(
            "smart-playlist-window-title",
            verb = rox_i18n::t!(verb).to_string()
        )
    };
    let bounds = Bounds::centered(None, size(px(900.), px(560.)), cx);
    rox_panel_api::panel::open_child_window(
        cx,
        title,
        bounds,
        Some(settings_ui::MIN_SIZE),
        move |window, cx| {
            cx.new(|cx| SmartPlaylistWindow::new(state, id, folder, draft, window, cx))
        },
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    Rules,
    Text,
}

struct SmartPlaylistWindow {
    state: AppState,
    id: Option<i64>,
    folder: Option<i64>,
    name: Entity<InputState>,
    query: Entity<SearchBox>,
    limit: Entity<InputState>,
    face: Face,
    rules: Entity<RuleEditor>,
    /// The term that keeps the query from showing as rules, from the last try until an edit.
    stuck: Option<SharedString>,
    show_syntax: bool,
    /// The order of the matched tracks, the library's own when empty.
    sorts: Vec<Sort>,
    filter: rox_library::projection::FilterSet,
    extra: serde_json::Map<String, serde_json::Value>,
    /// The stored definition when this build can't read it: the editor shows it and saves
    /// only the name.
    locked: Option<Lock>,
    matched: Vec<u32>,
    /// One Enter can reach [`Self::commit`] twice, and a second save files a second playlist.
    saved: bool,
    /// The name and definition the window opened with.
    opened: (String, SmartDef),
    leaving: Leaving,
    scroll: UniformListScrollHandle,
    fields_scroll: ScrollHandle,
    backdrop: WindowBackdrop,
    _query_events: Subscription,
    _rules_events: Subscription,
    _name_events: Subscription,
    _limit_events: Subscription,
    _backdrop_changed: Subscription,
}

impl SmartPlaylistWindow {
    fn new(
        state: AppState,
        id: Option<i64>,
        folder: Option<i64>,
        draft: Option<SmartDef>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let stored = id.map_or(Stored::Absent, |id| {
            state.library.read(cx).playlist_stored(id)
        });
        let current_name = id
            .and_then(|id| {
                state
                    .library
                    .read(cx)
                    .playlists()
                    .into_iter()
                    .find(|playlist| playlist.id == id)
            })
            .map(|playlist| playlist.name)
            .unwrap_or_default();
        let locked = locked_note(&stored)
            .zip(stored.locked())
            .map(|(note, raw)| Lock {
                raw: SharedString::from(raw.to_string()),
                note,
            });
        let def = draft.or_else(|| stored.readable()).unwrap_or_default();

        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("smart-playlist-name-placeholder", window, cx)
                .default_value(current_name)
        });
        let query = cx
            .new(|cx| SearchBox::new("smart-playlist-query-label", &def.query, window, cx).small());

        let provider = suggest::query_provider(&state.library, cx);
        query.update(cx, |query, cx| query.set_completions(provider, cx));
        let limit = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("smart-playlist-limit-placeholder", window, cx)
                .default_value(def.limit.map(|n| n.to_string()).unwrap_or_default())
        });

        let _query_events = cx.subscribe_in(
            &query,
            window,
            |this: &mut Self, _, event: &SearchEvent, window, cx| match event {
                SearchEvent::Changed => {
                    this.stuck = None;
                    this.requery(cx);
                }
                SearchEvent::Submitted => this.commit(window, cx),
                _ => {}
            },
        );
        let rules = cx.new(|_| RuleEditor::new(state.library.clone(), query.clone()));
        let _rules_events = cx.subscribe_in(
            &rules,
            window,
            |this: &mut Self, _, event: &RulesEvent, window, cx| match event {
                RulesEvent::Submitted => this.commit(window, cx),
            },
        );
        let _name_events = cx.subscribe_in(
            &name,
            window,
            |this: &mut Self, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.commit(window, cx),
                _ => {}
            },
        );
        let _limit_events = cx.subscribe_in(
            &limit,
            window,
            |this: &mut Self, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => this.requery(cx),
                InputEvent::PressEnter { .. } => this.commit(window, cx),
                _ => {}
            },
        );
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        window.focus(&name.read(cx).focus_handle(cx));

        let mut this = SmartPlaylistWindow {
            state,
            id,
            folder,
            name,
            query,
            limit,
            face: Face::Text,
            rules,
            stuck: None,
            show_syntax: false,
            sorts: def.sort.sorts().to_vec(),
            filter: def.filter,
            extra: def.extra,
            locked,
            matched: Vec::new(),
            saved: false,
            opened: Default::default(),
            leaving: Leaving::new(cx),
            scroll: UniformListScrollHandle::new(),
            fields_scroll: ScrollHandle::new(),
            backdrop: WindowBackdrop::default(),
            _query_events,
            _rules_events,
            _name_events,
            _limit_events,
            _backdrop_changed,
        };
        if this.locked.is_none() {
            this.show_rules(window, cx);
        }
        this.requery(cx);
        this.opened = this.draft(cx);
        unsaved::guard(window, cx);
        this
    }

    /// Shows the query as rules, or as text with the reason when no rules say the same.
    fn show_rules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.rules.update(cx, |rules, cx| rules.load(window, cx)) {
            Ok(()) => {
                self.face = Face::Rules;
                self.stuck = None;
            }

            Err(term) => {
                self.face = Face::Text;
                self.stuck = Some(term);
            }
        }

        cx.notify();
    }

    fn definition(&self, cx: &App) -> SmartDef {
        let limit = self.limit.read(cx).value().trim().parse::<u32>().ok();
        SmartDef {
            query: self.query.read(cx).query().to_string(),
            filter: self.filter.clone(),
            sort: self.sorts.iter().copied().collect(),
            limit: limit.filter(|&n| n > 0),
            extra: self.extra.clone(),
        }
    }

    fn draft(&self, cx: &App) -> (String, SmartDef) {
        let name = self.name.read(cx).value().trim().to_string();
        (name, self.definition(cx))
    }

    fn requery(&mut self, cx: &mut Context<Self>) {
        if self.locked.is_some() {
            return;
        }

        let def = self.definition(cx);
        self.matched = self.state.library.read(cx).smart_rows(&def);
        cx.notify();
    }

    fn set_sorts(&mut self, sorts: Vec<Sort>, cx: &mut Context<Self>) {
        self.sorts = sorts;
        self.requery(cx);
    }

    fn savable(&self, cx: &App) -> bool {
        !self.name.read(cx).value().trim().is_empty()
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leaving.stop(window);

        let name = self.name.read(cx).value().trim().to_string();
        if self.saved || name.is_empty() {
            return;
        }
        self.saved = true;
        let def = self.definition(cx);
        let plan = save_plan(self.id, self.locked.is_some());
        self.state.library.update(cx, |library, cx| match plan {
            Commit::Rename(id) => library.rename_playlist(id, &name, cx),
            Commit::Update(id) => {
                library.rename_playlist(id, &name, cx);
                library.set_playlist_definition(id, &def, cx);
            }
            Commit::Create => {
                library.create_smart_playlist(&name, &def, self.folder, cx);
            }
        });
        window.remove_window();
    }

    fn field(label: impl Into<SharedString>, control: impl IntoElement) -> gpui::Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .w(LABEL_W)
                    .flex_none()
                    .text_color(palette::text_muted())
                    .child(label.into()),
            )
            .child(div().flex_1().min_w_0().child(control))
    }

    fn locked_rules(lock: &Lock, window: &mut Window, cx: &mut App) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .text_xs()
                    .text_color(palette::tone_warn())
                    .child(rox_i18n::t!(lock.note)),
            )
            .child(
                div().text_xs().text_color(palette::text()).child(
                    TextView::markdown(
                        "smart-locked-definition",
                        code_block(&lock.raw),
                        window,
                        cx,
                    )
                    .selectable(true),
                ),
            )
    }

    /// The query, as rules or as text, under the switch between the two.
    fn query_block(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let faces = [
            (rox_i18n::t!("smart-playlist-face-rules"), Face::Rules),
            (rox_i18n::t!("smart-playlist-face-text"), Face::Text),
        ];
        let host = window.window_handle();

        let head = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("smart-playlist-find-by")),
            )
            .child(
                choices_shared(
                    &faces,
                    self.face,
                    move |this: &mut Self, face, cx| {
                        if face == this.face {
                            return;
                        }

                        if face == Face::Text {
                            this.face = face;
                            cx.notify();
                            return;
                        }

                        // Rows hold inputs, which take a window to build, and a pick comes
                        // without one.
                        let this = cx.entity();
                        cx.defer(move |cx| {
                            host.update(cx, |_, window, cx| {
                                this.update(cx, |this, cx| this.show_rules(window, cx))
                            })
                            .ok();
                        });
                    },
                    cx,
                )
                .text_xs(),
            );

        let query = self.query.read(cx).query();
        let slip = query_note(query).map(|text| note(text, palette::tone_warn()));
        let stuck = self.stuck.clone().map(|term| {
            note(
                rox_i18n::t!("smart-playlist-no-rule", term = term.to_string()),
                palette::text_muted(),
            )
        });

        let body = match self.face {
            Face::Rules => div().child(self.rules.clone()),
            Face::Text => self.text_block(cx),
        };

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(head)
            .child(body)
            .children(slip)
            .children(stuck)
    }

    fn text_block(&self, cx: &mut Context<Self>) -> Div {
        let help = syntax_button(
            self.show_syntax,
            cx.listener(|this, _, _, cx| {
                this.show_syntax = !this.show_syntax;
                cx.notify();
            }),
        );
        let entry = self
            .query
            .update(cx, |query, cx| query.element(cx))
            .flex_1()
            .min_w_0();

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .child(entry)
                    .child(help),
            )
            .when(self.show_syntax, |d| d.child(syntax_sheet(&self.query)))
    }

    fn controls(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let heading = if self.id.is_some() {
            rox_i18n::t!("smart-playlist-edit-title")
        } else {
            rox_i18n::t!("smart-playlist-new-title")
        };
        let fields = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(Self::field(
                rox_i18n::t!("panel-rename-name"),
                Input::new(&self.name).w_full(),
            ));
        if let Some(lock) = &self.locked {
            let fields = fields.child(Self::locked_rules(lock, window, cx));
            return self.column(heading, fields);
        }

        let fields = fields
            .child(self.query_block(window, cx))
            .child(self.sort_block(cx))
            .child(Self::field(
                rox_i18n::t!("smart-playlist-limit-label"),
                Input::new(&self.limit).w_full(),
            ));
        self.column(heading, fields)
    }

    /// The order of the matched tracks: its sorts as chips, and a menu that starts it from
    /// one of the orders a list of tracks offers or from a saved one.
    fn sort_block(&self, cx: &mut Context<Self>) -> Div {
        let head = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("smart-playlist-sort-label")),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .when(self.sorts.is_empty(), |d| {
                        d.child(rox_i18n::t!("smart-playlist-sort-default"))
                    }),
            )
            .children(order_ui::tag_button(
                &self.state.library,
                &self.sorts,
                Self::set_sorts,
                cx,
            ))
            .child(self.start_from(cx));

        let editor = arrange_editor_captioned(
            "smart-sorts",
            order_ui::sort_entries(Kind::Track, sort_keys(&self.sorts)),
            &self.sorts,
            Captions {
                placed: rox_i18n::t!("order-sort-by"),
                tray: rox_i18n::t!("order-unused"),
            },
            Self::set_sorts,
            cx,
        );

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(head)
            .child(editor)
    }

    fn start_from(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();

        settings_ui::menu_button(
            "smart-start",
            rox_i18n::t!("order-start-from"),
            icons::LIST_ORDERED,
        )
        .dropdown_menu(move |mut menu, _, _| {
            let start = |label: SharedString, sorts: Vec<Sort>| {
                let this = this.clone();

                PopupMenuItem::new(label).on_click(move |_, _, cx| {
                    this.update(cx, |this, cx| this.set_sorts(sorts.clone(), cx))
                        .ok();
                })
            };

            // A kind's first choice is the library's own order, which a definition keeps
            // as no sorts at all.
            menu = menu.item(start(
                rox_i18n::t!("smart-playlist-sort-default"),
                Vec::new(),
            ));
            for choice in choices(Kind::Track).iter().skip(1) {
                let label = order_ui::keys_label(Kind::Track, None, choice.keys.iter().copied());
                menu = menu.item(start(label, Order::of(choice).sorts().to_vec()));
            }

            let saved = orders::saved_of(Kind::Track);
            if !saved.is_empty() {
                menu = crate::workspace::popup_section(menu, "order-saved");
            }
            for saved in saved {
                menu = menu.item(start(saved.name.into(), saved.sorts.sorts().to_vec()));
            }

            menu
        })
    }

    /// The fields under their heading, scrolling when the window is too short for them.
    fn column(&self, heading: SharedString, fields: Div) -> Div {
        div()
            .w(CONTROLS_W)
            .flex_none()
            .h_full()
            .relative()
            .child(
                div()
                    .id("smart-playlist-fields")
                    .size_full()
                    .flex()
                    .flex_col()
                    .p(tokens::SPACE_MD)
                    .overflow_y_scroll()
                    .track_scroll(&self.fields_scroll)
                    // Once the column scrolls, an input filling a width that isn't stated
                    // collapses to its padding.
                    .child(section(heading, None, fields).w(CONTROLS_W - tokens::SPACE_MD * 2.)),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.fields_scroll)),
            )
    }

    fn preview(&mut self, cx: &mut Context<Self>) -> Div {
        // A locked definition never ran, so it has no count and no matches to show.
        let locked = self.locked.is_some();
        let count = if locked {
            svg()
                .path(icons::LOCK)
                .size(px(13.))
                .text_color(palette::text_muted())
                .into_any_element()
        } else {
            rox_i18n::t!(
                "smart-playlist-match-count",
                count = self.matched.len() as u64
            )
            .into_any_element()
        };
        let this = cx.entity().downgrade();
        let list = if locked {
            div().into_any_element()
        } else if self.matched.is_empty() {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("smart-playlist-no-matches"))
                .into_any_element()
        } else {
            uniform_list(
                "smart-matches",
                self.matched.len(),
                move |range, window, cx| {
                    let values = values_shown(window.viewport_size().width);

                    this.upgrade()
                        .map(|this| {
                            this.update(cx, |this, cx| this.preview_rows(range, values, cx))
                        })
                        .unwrap_or_default()
                },
            )
            .track_scroll(self.scroll.clone())
            .size_full()
            .into_any_element()
        };
        let body = div().flex_1().min_h_0().relative().child(list).child(
            div()
                .absolute()
                .inset_0()
                .child(Scrollbar::vertical(&self.scroll)),
        );
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .p(tokens::SPACE_MD)
            .border_l_1()
            .border_color(palette::border())
            .child(
                section(
                    rox_i18n::t!("smart-playlist-matched-tracks"),
                    Some(
                        div()
                            .text_xs()
                            .text_color(palette::text())
                            .child(count)
                            .into_any_element(),
                    ),
                    body,
                )
                .flex_1()
                .min_h_0(),
            )
    }

    /// The matched tracks of `range`, each with its values under the first `values` of the
    /// order's keys that show one.
    fn preview_rows(&self, range: std::ops::Range<usize>, values: usize, cx: &App) -> Vec<Div> {
        let library = self.state.library.read(cx);
        let Some(projection) = library.projection() else {
            return Vec::new();
        };
        let mut keys = value_keys(&self.sorts);
        keys.truncate(values);

        range
            .filter_map(|i| {
                let row = *self.matched.get(i)?;

                if row as usize >= projection.len() || projection.is_dead(row) {
                    return None;
                }
                let view = projection.resolve(row);
                let values = row_values(projection, row, keys.iter().copied())
                    .into_iter()
                    .map(|value| PreviewValue::of(value.as_ref()));

                Some(preview_row(view.title, view.artist, values))
            })
            .collect()
    }

    fn footer(&self, savable: bool, cx: &mut Context<Self>) -> Div {
        let hint = if savable {
            kbd_line([
                Seg::Text(rox_i18n::t!("hint-press")),
                Seg::Key(rox_i18n::t!("hint-key-enter")),
                Seg::Text(rox_i18n::t!("hint-to-save")),
            ])
            .text_xs()
            .into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(palette::tone_warn())
                .child(rox_i18n::t!("smart-playlist-name-to-save"))
                .into_any_element()
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_t_1()
            .border_color(palette::border())
            .bg(palette::bg_panel())
            .child(hint)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(small_button(
                        rox_i18n::t!("dialog-save"),
                        icons::CHECK,
                        !savable,
                        cx.listener(|this, _, window, cx| this.commit(window, cx)),
                    ))
                    .child(small_button(
                        rox_i18n::t!("settings-common-cancel"),
                        icons::CLOSE,
                        false,
                        cx.listener(|_, _, window, _| window.remove_window()),
                    )),
            )
    }
}

/// A matched track: its title and artist, then what it has under the order's other keys.
fn preview_row(title: &str, artist: &str, values: impl IntoIterator<Item = PreviewValue>) -> Div {
    let values = values
        .into_iter()
        .map(|value| div().flex_none().child(value.draw()));

    div()
        .w_full()
        .h(ROW_H)
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_MD)
        .text_xs()
        // A title of one width on every row keeps the artists in a column, whatever the
        // values after them take.
        .child(
            div()
                .flex_none()
                .w(relative(0.42))
                .truncate()
                .child(title.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(palette::text_muted())
                .child(artist.to_string()),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .gap(tokens::SPACE_MD)
                .text_color(palette::text_faint())
                .children(values),
        )
}

impl Focusable for SmartPlaylistWindow {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name.read(cx).focus_handle(cx)
    }
}

impl unsaved::Draft for SmartPlaylistWindow {
    fn unsaved(&self, cx: &App) -> bool {
        !self.saved && self.draft(cx) != self.opened
    }

    fn leaving(&mut self) -> &mut Leaving {
        &mut self.leaving
    }

    fn save_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(window, cx);
    }
}

impl Render for SmartPlaylistWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let savable = self.savable(cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &Save, window, cx| this.commit(window, cx)))
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .children(self.backdrop.layer(&self.state.now_art, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .bg(palette::bg_elevated())
                    .child(self.controls(window, cx))
                    .child(self.preview(cx)),
            )
            .child(self.footer(savable, cx))
            .children(unsaved::prompt(self, window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editor_offers_the_track_keys_the_genre_and_whatever_the_order_has() {
        let offered = sort_keys(&[]);
        assert_eq!(&offered[..keys(Kind::Track).len()], keys(Kind::Track));
        assert!(offered.contains(&SortKey::Artist));
        assert_eq!(offered.last(), Some(&SortKey::Genre));

        let tempo = Sort {
            key: SortKey::Bpm,
            descending: true,
        };
        let genre = Sort {
            key: SortKey::Genre,
            descending: false,
        };
        let with_tempo = sort_keys(&[genre, tempo]);
        assert_eq!(with_tempo.len(), offered.len() + 1, "each key once");
        assert_eq!(with_tempo.last(), Some(&SortKey::Bpm));
    }

    #[test]
    fn a_matched_row_shows_the_values_that_fit_and_one_at_the_least() {
        assert_eq!(values_shown(settings_ui::MIN_SIZE.width), 1);
        assert_eq!(values_shown(px(900.)), 3);
        assert_eq!(values_shown(CONTROLS_W), 1);
    }

    #[test]
    fn a_matched_row_shows_no_value_for_the_title_or_the_artist() {
        let sorts: Vec<Sort> = [
            SortKey::Artist,
            SortKey::Rating,
            SortKey::Title,
            SortKey::Year,
        ]
        .into_iter()
        .map(|key| Sort {
            key,
            descending: false,
        })
        .collect();

        assert_eq!(value_keys(&sorts), [SortKey::Rating, SortKey::Year]);
    }

    #[test]
    fn an_unknown_prefix_says_it_reads_as_text() {
        let note = query_note("ac:dc").expect("an unknown prefix earns a note");
        assert!(note.contains("ac:"), "{note}");
    }

    #[test]
    fn the_real_fields_pass_quietly() {
        assert!(query_note("").is_none());
        assert!(query_note("stronger").is_none());
        assert!(query_note("year:1997 rating:>=4 added:<90d folder:live").is_none());
        assert!(query_note("artist:\"ac:dc\"").is_none());
        assert!(query_note("composer:bach -composer:telemann -composer").is_none());
    }

    #[test]
    fn a_mistake_is_named_in_the_words_that_made_it() {
        for (query, word) in [
            ("lastplayed:<200w", "lastplayed:<200w"),
            ("rating:great", "rating:>=4"),
            ("plays:many", "plays:>=4"),
            ("lastplayed:<200 days", "\"days\""),
            ("genre:rock OR genre:jazz", "\"OR\""),
            ("genre:rock AND plays:0", "\"AND\""),
            ("NOT genre:rock", "-genre:rock"),
            ("-live", "\"-live\""),
            ("year:>1990", "year:199"),
            ("rating:>7", "5"),
            ("folder:=Jazz", "folder:=\"/Music/Jazz\""),
        ] {
            let note = query_note(query).unwrap_or_else(|| panic!("{query} earns a note"));
            assert!(note.contains(word), "{query}: {note}");
        }
    }

    #[test]
    fn the_sort_list_offers_the_optional_columns_as_it_offers_the_comment() {
        let keys = sort_keys(&[]);
        assert!(!keys.contains(&SortKey::Comment));
        assert!(!keys.contains(&SortKey::Composer));
    }

    #[test]
    fn a_locked_definition_saves_only_the_name() {
        assert_eq!(save_plan(Some(7), true), Commit::Rename(7));
        assert_eq!(save_plan(Some(7), false), Commit::Update(7));
        assert_eq!(save_plan(None, false), Commit::Create);
    }

    #[test]
    fn a_newer_and_a_damaged_definition_each_get_their_own_note() {
        let newer = Stored::Newer(r#"{"sort":["Mood",true]}"#.into());
        let damaged = Stored::Damaged(r#"{"query":"air","filt"#.into());

        let (newer_note, damaged_note) = (locked_note(&newer), locked_note(&damaged));
        assert_eq!(newer_note, Some("smart-playlist-locked"));
        assert_eq!(damaged_note, Some("smart-playlist-damaged"));
        assert_ne!(
            rox_i18n::t!("smart-playlist-locked"),
            rox_i18n::t!("smart-playlist-damaged")
        );

        assert_eq!(locked_note(&Stored::Readable(SmartDef::default())), None);
        assert_eq!(locked_note(&Stored::Absent), None);
    }

    #[test]
    fn a_damaged_definition_saves_only_the_name() {
        let damaged = Stored::Damaged("not json".into());

        assert_eq!(
            save_plan(Some(7), locked_note(&damaged).is_some()),
            Commit::Rename(7)
        );
    }

    #[test]
    fn the_locked_definition_renders_inside_one_fence() {
        assert_eq!(code_block(r#"{"a":1}"#), "```\n{\"a\":1}\n```");
        assert!(code_block("x ```` y").starts_with("`````\n"));
    }
}
