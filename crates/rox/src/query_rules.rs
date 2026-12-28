//! A query as rules: a row per term, each a field, an operator and a value. The query's text
//! stays what is saved. A row writes it only when the row is changed, so opening a smart
//! playlist and saving it untouched keeps the text as it was typed.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, PathPromptOptions, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use gpui_component::input::CompletionProvider;
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};

use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::projection::{
    NumOp, QUERY_FIELDS, QueryField, Rule, RuleOp, counts_days, full_path, print_rules, rule_ops,
    rules_of,
};
use rox_panel_api::query::search::{SearchBox, SearchEvent};
use rox_panel_api::query::syntax::{empty_label, field_label};
use rox_panel_api::suggest;
use rox_panel_kit::ui::{self as settings_ui, small_button};
use rox_services::catalog::Library;

const FIELD_W: gpui::Pixels = px(120.);

/// What the operator gets of the column: the field, the bin and two gaps take the rest.
const OP_W: gpui::Pixels = px(166.);

/// The fields the menu lists by themselves, a separator between the groups. The rest sit in a
/// submenu.
const COMMON: &[&[QueryField]] = &[
    &[
        QueryField::Title,
        QueryField::Artist,
        QueryField::AlbumArtist,
        QueryField::Album,
        QueryField::Genre,
        QueryField::Year,
        QueryField::Folder,
    ],
    &[
        QueryField::Rating,
        QueryField::Plays,
        QueryField::LastPlayed,
        QueryField::Added,
        QueryField::Modified,
        QueryField::Intake,
        QueryField::Lyrics,
    ],
];

/// What the file itself says, in a submenu of its own.
const FILE: &[QueryField] = &[
    QueryField::FileName,
    QueryField::Codec,
    QueryField::Length,
    QueryField::Bitrate,
    QueryField::SampleRate,
    QueryField::BitDepth,
];

fn more_fields() -> impl Iterator<Item = QueryField> {
    QUERY_FIELDS
        .iter()
        .map(|&(_, field)| field)
        .filter(|field| !FILE.contains(field))
        .filter(|field| !COMMON.iter().any(|group| group.contains(field)))
}

struct RuleRow {
    /// Names the row's controls, so a row keeps its own menus when one above it goes.
    id: usize,
    field: Option<QueryField>,
    op: RuleOp,
    value: Entity<SearchBox>,
    _value_events: Subscription,
}

impl RuleRow {
    fn rule(&self, cx: &App) -> Rule {
        Rule {
            field: self.field,
            op: self.op,
            value: self.value.read(cx).query().to_string(),
        }
    }
}

/// The kinds of value a field takes. One typed for a field of another kind means nothing, so
/// a change of kind clears it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Takes {
    Text,
    Count,
    /// Minutes and seconds.
    Length,
    /// Kilohertz, with a fraction.
    Rate,
    Days,
}

fn takes(field: Option<QueryField>) -> Takes {
    match field {
        Some(field) if counts_days(field) => Takes::Days,
        Some(QueryField::Length) => Takes::Length,
        Some(QueryField::SampleRate) => Takes::Rate,
        Some(field) if field.numeric() => Takes::Count,
        _ => Takes::Text,
    }
}

fn row_label(field: Option<QueryField>) -> SharedString {
    field.map_or_else(|| rox_i18n::t!("smart-playlist-any-text"), field_label)
}

fn op_label(field: Option<QueryField>, op: RuleOp) -> SharedString {
    let dated = takes(field) == Takes::Days;

    match op {
        RuleOp::Has => rox_i18n::t!("smart-playlist-op-has"),
        RuleOp::HasNot => rox_i18n::t!("smart-playlist-op-has-not"),
        RuleOp::Within => rox_i18n::t!("smart-playlist-op-in"),
        RuleOp::NotWithin => rox_i18n::t!("smart-playlist-op-not-in"),
        RuleOp::Present => rox_i18n::t!("smart-playlist-op-yes"),
        RuleOp::Absent => field.map(empty_label).unwrap_or_default(),

        RuleOp::Num(NumOp::Lt) if dated => rox_i18n::t!("smart-playlist-op-within"),
        RuleOp::NumNot(_) if dated => rox_i18n::t!("smart-playlist-op-not-within"),
        RuleOp::Num(_) if dated => rox_i18n::t!("smart-playlist-op-older"),

        RuleOp::Num(NumOp::Eq) => rox_i18n::t!("smart-playlist-op-is"),
        RuleOp::Num(NumOp::Lt) => rox_i18n::t!("smart-playlist-op-less"),
        RuleOp::Num(NumOp::Le) => rox_i18n::t!("smart-playlist-op-at-most"),
        RuleOp::Num(NumOp::Gt) => rox_i18n::t!("smart-playlist-op-more"),
        RuleOp::Num(NumOp::Ge) => rox_i18n::t!("smart-playlist-op-at-least"),
        RuleOp::NumNot(_) => rox_i18n::t!("smart-playlist-op-is-not"),
    }
}

/// What a rule takes that its words don't say: the folders inside the one named, or a track
/// never played.
fn reach_hint(rule: &Rule) -> Option<SharedString> {
    if matches!(rule.op, RuleOp::Within | RuleOp::NotWithin) {
        return Some(rox_i18n::t!("smart-playlist-rule-subfolders"));
    }

    if rule.field != Some(QueryField::LastPlayed) {
        return None;
    }

    match rule.op {
        RuleOp::NumNot(NumOp::Lt) => Some(rox_i18n::t!("smart-playlist-rule-never-in")),
        RuleOp::Num(NumOp::Gt) => Some(rox_i18n::t!("smart-playlist-rule-never-out")),
        _ => None,
    }
}

/// What's wrong with a value that has been typed.
fn value_warning(rule: &Rule) -> Option<SharedString> {
    if !rule.op.takes_value() || rule.value.trim().is_empty() {
        return None;
    }

    let asks = match takes(rule.field) {
        Takes::Text => None,
        Takes::Count | Takes::Days => Some("smart-playlist-rule-number"),
        Takes::Length => Some("smart-playlist-rule-length"),
        Takes::Rate => Some("smart-playlist-rule-rate"),
    };
    if let Some(asks) = asks {
        return rule.number().is_none().then(|| rox_i18n::t!(asks));
    }

    let whole = matches!(rule.op, RuleOp::Within | RuleOp::NotWithin);
    if whole && !full_path(&rule.value.replace('"', "")) {
        return Some(rox_i18n::t!("smart-playlist-rule-path"));
    }

    rule.value
        .contains('"')
        .then(|| rox_i18n::t!("smart-playlist-rule-quote"))
}

/// `rule` moved to another field, with the value and the operator the new one can still take.
fn moved(rule: Rule, field: Option<QueryField>) -> Rule {
    let ops = rule_ops(field);
    let kept = takes(rule.field) == takes(field);

    // Both offer "contains", so a rule with nothing typed yet would never start on the
    // folder's own first operator.
    let untouched = rule.op == RuleOp::Has && rule.value.trim().is_empty();

    Rule {
        field,
        op: if kept && !untouched && ops.contains(&rule.op) {
            rule.op
        } else {
            ops[0]
        },
        value: if kept { rule.value } else { String::new() },
    }
}

fn blank() -> Rule {
    Rule {
        field: None,
        op: RuleOp::Has,
        value: String::new(),
    }
}

pub(crate) fn note(text: SharedString, color: gpui::Rgba) -> Div {
    div().text_xs().text_color(color).child(text)
}

pub(crate) enum RulesEvent {
    /// Enter in a value, which its own menu didn't take.
    Submitted,
}

/// The rules of `query`, which the rows and whoever types in the box both write.
pub(crate) struct RuleEditor {
    library: Entity<Library>,
    query: Entity<SearchBox>,
    rows: Vec<RuleRow>,
    next_row: usize,
}

impl EventEmitter<RulesEvent> for RuleEditor {}

impl Render for RuleEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.rules_block(cx)
    }
}

impl RuleEditor {
    pub(crate) fn new(library: Entity<Library>, query: Entity<SearchBox>) -> Self {
        RuleEditor {
            library,
            query,
            rows: Vec::new(),
            next_row: 0,
        }
    }

    fn rules(&self, cx: &App) -> Vec<Rule> {
        self.rows.iter().map(|row| row.rule(cx)).collect()
    }

    /// Whether the rows already say `text`, as they do when they're what wrote it.
    pub(crate) fn says(&self, text: &str, cx: &App) -> bool {
        !self.rows.is_empty() && print_rules(&self.rules(cx)) == text
    }

    /// Builds the rows from the query's text, or returns the term no rule can show.
    pub(crate) fn load(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), SharedString> {
        let mut rules = rules_of(self.query.read(cx).query())?;
        if rules.is_empty() {
            rules.push(blank());
        }

        self.rows = rules
            .into_iter()
            .map(|rule| self.new_row(rule, window, cx))
            .collect();
        cx.notify();

        Ok(())
    }

    fn new_row(&mut self, rule: Rule, window: &mut Window, cx: &mut Context<Self>) -> RuleRow {
        let placeholder = match takes(rule.field) {
            Takes::Text => "smart-playlist-rule-blank",
            _ => "smart-playlist-rule-blank-number",
        };
        let provider = self.completions(rule.field, rule.op, cx);
        let value = cx.new(|cx| {
            let mut value = SearchBox::new(placeholder, &rule.value, window, cx).small();
            value.set_completions(provider, cx);
            value
        });

        let _value_events = cx.subscribe_in(
            &value,
            window,
            |this: &mut Self, _, event: &SearchEvent, window, cx| match event {
                SearchEvent::Changed => this.write_rules(window, cx),
                SearchEvent::Submitted => cx.emit(RulesEvent::Submitted),
                SearchEvent::FocusChanged | SearchEvent::Dismissed => {}
            },
        );

        self.next_row += 1;
        RuleRow {
            id: self.next_row,
            field: rule.field,
            op: rule.op,
            value,
            _value_events,
        }
    }

    fn completions(
        &self,
        field: Option<QueryField>,
        op: RuleOp,
        cx: &App,
    ) -> Option<Rc<dyn CompletionProvider>> {
        if matches!(op, RuleOp::Within | RuleOp::NotWithin) {
            return Some(suggest::folder_provider(&self.library));
        }

        suggest::value_provider(&self.library, field?, cx)
    }

    /// Gives a row another operator, and its value the completions that go with it.
    fn change_op(&mut self, at: usize, op: RuleOp, cx: &mut Context<Self>) {
        let provider = self.completions(self.rows[at].field, op, cx);
        let row = &mut self.rows[at];

        row.op = op;
        row.value
            .update(cx, |value, cx| value.set_completions(provider, cx));
    }

    /// Puts what the rows say into the query, which searches again when its text changed.
    fn write_rules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rules = self.rules(cx);
        let text = print_rules(&rules);

        if self.query.read(cx).query() != text {
            self.query
                .update(cx, |query, cx| query.set_value(&text, window, cx));
        }
        cx.notify();
    }

    fn row_at(&self, id: usize) -> Option<usize> {
        self.rows.iter().position(|row| row.id == id)
    }

    fn focus_value(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.get(at) {
            window.focus(&row.value.read(cx).focus_handle(cx));
        }
    }

    fn add_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.new_row(blank(), window, cx);
        self.rows.push(row);

        self.focus_value(self.rows.len() - 1, window, cx);
        self.write_rules(window, cx);
    }

    fn remove_rule(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.rows.retain(|row| row.id != id);
        self.write_rules(window, cx);
    }

    fn set_field(
        &mut self,
        id: usize,
        field: Option<QueryField>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = self.row_at(id) else {
            return;
        };

        let rule = moved(self.rows[at].rule(cx), field);
        self.rows[at] = self.new_row(rule, window, cx);

        self.focus_value(at, window, cx);
        self.write_rules(window, cx);
    }

    fn set_op(&mut self, id: usize, op: RuleOp, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.row_at(id) else {
            return;
        };

        self.change_op(at, op, cx);
        if op.takes_value() {
            self.focus_value(at, window, cx);
        }
        self.write_rules(window, cx);
    }

    fn choose_folder(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "query rules: folder",
            PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: None,
            },
        );

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = rx.await else {
                return;
            };
            let Some(folder) = paths.pop() else {
                return;
            };

            this.update_in(cx, |this, window, cx| {
                let Some(at) = this.row_at(id) else {
                    return;
                };

                let op = match this.rows[at].op {
                    RuleOp::HasNot | RuleOp::NotWithin => RuleOp::NotWithin,
                    _ => RuleOp::Within,
                };
                this.change_op(at, op, cx);

                // The row's own Changed event writes the query.
                this.rows[at].value.update(cx, |value, cx| {
                    value.set_value(&folder.to_string_lossy(), window, cx)
                });
            })
            .ok();
        })
        .detach();
    }

    fn rules_block(&self, cx: &mut Context<Self>) -> Div {
        let rules = self.rules(cx);

        let add = small_button(
            rox_i18n::t!("smart-playlist-rule-add"),
            icons::PLUS,
            false,
            cx.listener(|this, _, window, cx| this.add_rule(window, cx)),
        )
        .keyed("smart-rule-add");

        let every = note(
            rox_i18n::t!("smart-playlist-rule-every"),
            palette::text_faint(),
        );

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .children(
                self.rows
                    .iter()
                    .zip(&rules)
                    .map(|(row, rule)| self.rule_row(row, rule, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_x(tokens::SPACE_SM)
                    .gap_y(tokens::SPACE_XS)
                    .child(add)
                    .child(every),
            )
    }

    fn rule_row(&self, row: &RuleRow, rule: &Rule, cx: &mut Context<Self>) -> Div {
        let id = row.id;
        let head = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(self.field_menu(row, cx))
            .child(self.op_menu(row, cx))
            .child(
                settings_ui::icon_button(
                    icons::TRASH,
                    false,
                    cx.listener(move |this, _, window, cx| this.remove_rule(id, window, cx)),
                )
                .keyed(("smart-rule-remove", id)),
            );

        let value = rule.op.takes_value().then(|| {
            let entry = row
                .value
                .update(cx, |value, cx| value.element(cx))
                .flex_1()
                .min_w_0();

            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .child(entry)
                .children(self.beside_value(row, rule, cx))
        });

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(head)
            .children(value)
            .children(value_warning(rule).map(|text| note(text, palette::tone_warn())))
            .children(reach_hint(rule).map(|text| note(text, palette::text_faint())))
    }

    /// The folder button or the unit that goes with the value.
    fn beside_value(
        &self,
        row: &RuleRow,
        rule: &Rule,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = row.id;
        if rule.field == Some(QueryField::Folder) {
            let button = settings_ui::icon_button(
                icons::FOLDER,
                false,
                cx.listener(move |this, _, window, cx| this.choose_folder(id, window, cx)),
            )
            .keyed(("smart-rule-folder", id));

            return Some(button.into_any_element());
        }

        if takes(rule.field) != Takes::Days {
            return None;
        }

        let count = rule.number().unwrap_or(0);
        let unit = match rule.op {
            RuleOp::Num(NumOp::Gt) => rox_i18n::t!("smart-playlist-unit-days-ago", count = count),
            _ => rox_i18n::t!("smart-playlist-unit-days", count = count),
        };

        Some(
            div()
                .flex_none()
                .text_xs()
                .text_color(palette::text_muted())
                .child(unit)
                .into_any_element(),
        )
    }

    fn field_menu(&self, row: &RuleRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let (id, current) = (row.id, row.field);
        let library = self.library.clone();

        settings_ui::select_field(("smart-rule-field", id), row_label(current), false)
            .w(FIELD_W)
            .dropdown_menu(move |menu, window, cx| {
                let add = {
                    let this = this.clone();
                    move |menu: PopupMenu, field: Option<QueryField>| {
                        let this = this.clone();

                        menu.item(
                            PopupMenuItem::new(row_label(field))
                                .checked(field == current)
                                .on_click(move |_, window, cx| {
                                    this.update(cx, |this, cx| {
                                        this.set_field(id, field, window, cx)
                                    })
                                    .ok();
                                }),
                        )
                    }
                };

                let mut menu = add(menu, None).separator();
                for group in COMMON {
                    for &field in *group {
                        menu = add(menu, Some(field));
                    }
                    menu = menu.separator();
                }

                let custom: Vec<QueryField> = library
                    .read(cx)
                    .projection()
                    .map(|projection| projection.extras().custom())
                    .unwrap_or_default()
                    .into_iter()
                    .map(QueryField::Custom)
                    .collect();

                let groups = [
                    (
                        rox_i18n::t!("smart-playlist-more-tags"),
                        more_fields().collect(),
                    ),
                    (rox_i18n::t!("column-group-custom"), custom),
                    (rox_i18n::t!("column-group-file"), FILE.to_vec()),
                ];

                for (name, fields) in groups {
                    if fields.is_empty() {
                        continue;
                    }

                    let add = add.clone();
                    menu = menu.submenu(name, window, cx, move |menu, _, _| {
                        // Longer than a short window is tall.
                        fields
                            .iter()
                            .fold(menu.scrollable(true), |menu, &field| add(menu, Some(field)))
                    });
                }

                menu
            })
    }

    fn op_menu(&self, row: &RuleRow, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let (id, field, current) = (row.id, row.field, row.op);

        settings_ui::select_field(("smart-rule-op", id), op_label(field, current), false)
            .w(OP_W)
            .dropdown_menu(move |mut menu, _, _| {
                for &op in rule_ops(field) {
                    let this = this.clone();

                    menu = menu.item(
                        PopupMenuItem::new(op_label(field, op))
                            .checked(op == current)
                            .on_click(move |_, window, cx| {
                                this.update(cx, |this, cx| this.set_op(id, op, window, cx))
                                    .ok();
                            }),
                    );
                }

                menu
            })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn rule(field: Option<QueryField>, op: RuleOp, value: &str) -> Rule {
        Rule {
            field,
            op,
            value: value.into(),
        }
    }

    #[test]
    fn the_menus_reach_every_field_once() {
        let listed: Vec<QueryField> = COMMON
            .iter()
            .flat_map(|group| group.iter().copied())
            .chain(FILE.iter().copied())
            .chain(more_fields())
            .collect();

        assert_eq!(listed.len(), QUERY_FIELDS.len());
        for (name, field) in QUERY_FIELDS.iter() {
            assert!(listed.contains(field), "{name}");
        }
    }

    #[test]
    fn a_fields_operators_all_read_differently() {
        for (name, field) in QUERY_FIELDS.iter() {
            let ops = rule_ops(Some(*field));
            let labels: HashSet<SharedString> =
                ops.iter().map(|&op| op_label(Some(*field), op)).collect();

            assert_eq!(labels.len(), ops.len(), "{name}");
        }
    }

    #[test]
    fn a_new_field_keeps_only_what_it_can_take() {
        let artist = rule(Some(QueryField::Artist), RuleOp::HasNot, "Air");

        let album = moved(artist.clone(), Some(QueryField::Album));
        assert_eq!((album.op, album.value.as_str()), (RuleOp::HasNot, "Air"));

        let any = moved(artist.clone(), None);
        assert_eq!((any.op, any.value.as_str()), (RuleOp::Has, "Air"));

        let played = moved(artist, Some(QueryField::LastPlayed));
        assert_eq!(
            (played.op, played.value.as_str()),
            (RuleOp::Num(NumOp::Lt), "")
        );

        let added = moved(
            rule(Some(QueryField::Plays), RuleOp::Num(NumOp::Lt), "3"),
            Some(QueryField::Added),
        );
        assert_eq!(added.value, "", "three plays aren't three days");
    }

    #[test]
    fn a_new_folder_rule_starts_on_the_whole_folder() {
        let folder = Some(QueryField::Folder);

        assert_eq!(moved(blank(), folder).op, RuleOp::Within);
        assert_eq!(
            moved(rule(None, RuleOp::Has, "jazz"), folder).op,
            RuleOp::Has,
            "text already typed is a part of a path"
        );

        let left = moved(
            rule(folder, RuleOp::Within, "/Music"),
            Some(QueryField::Artist),
        );
        assert_eq!(left.op, RuleOp::Has);
    }

    #[test]
    fn a_whole_folder_asks_for_its_full_path() {
        let warning = |value| value_warning(&rule(Some(QueryField::Folder), RuleOp::Within, value));

        assert!(warning("Jazz").is_some());
        assert!(warning("/Music/Jazz").is_none());
        assert!(warning(r"D:\Music").is_none());
        assert_ne!(warning("Jazz"), warning("/Music/12\" Mixes"));
    }

    #[test]
    fn a_row_says_what_happens_to_tracks_never_played() {
        let hint = |field, op| reach_hint(&rule(Some(field), op, "200"));
        let played = QueryField::LastPlayed;

        let within = RuleOp::Num(NumOp::Lt);
        let not_within = RuleOp::NumNot(NumOp::Lt);
        let older = RuleOp::Num(NumOp::Gt);

        assert!(hint(played, within).is_none());
        assert_ne!(hint(played, not_within), hint(played, older));
        assert!(hint(QueryField::Added, not_within).is_none());
    }

    #[test]
    fn a_value_search_cant_take_is_called_out() {
        let rating = |value| {
            value_warning(&rule(
                Some(QueryField::Rating),
                RuleOp::Num(NumOp::Ge),
                value,
            ))
        };

        assert!(rating("four").is_some());
        assert!(rating("4").is_none());
        assert!(rating("").is_none(), "a blank rule has its placeholder");
        assert!(value_warning(&rule(None, RuleOp::Has, "12\" Mix")).is_some());
        assert!(value_warning(&rule(None, RuleOp::Has, "12 Mix")).is_none());
    }
}
