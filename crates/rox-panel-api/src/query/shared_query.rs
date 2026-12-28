use gpui::{
    App, Context, Div, Entity, EntityId, EventEmitter, SharedString, Window, div, prelude::*, px,
    svg,
};
use gpui_component::Side;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_library::projection::{FilterField, FilterSet};
use rox_library::value_eq;
use serde::{Deserialize, Serialize};

use crate::panel::{self, AppState};
use crate::pin::Pin;
use crate::query::search::SearchBox;
use rox_core::settings::{ShowIn, declared};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::ui::Rows;
use rox_services::selection::Selection;

pub enum SharedQueryEvent {
    Changed,
}

#[derive(Default)]
pub struct SharedQuery {
    text: String,
    filter: FilterSet,
    boxes: usize,
}

impl EventEmitter<SharedQueryEvent> for SharedQuery {}

impl SharedQuery {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn register_box(&mut self) {
        self.boxes += 1;
    }

    pub fn release_box(&mut self) {
        self.boxes = self.boxes.saturating_sub(1);
    }

    pub fn has_box(&self) -> bool {
        self.boxes > 0
    }

    /// A no-op when unchanged, which stops a follower's box echoing the value back.
    pub fn set(&mut self, text: String, cx: &mut Context<Self>) {
        if self.text == text {
            return;
        }
        self.text = text;
        cx.emit(SharedQueryEvent::Changed);
        cx.notify();
    }

    pub fn filter(&self) -> &FilterSet {
        &self.filter
    }

    pub fn set_filter(&mut self, filter: FilterSet, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        cx.emit(SharedQueryEvent::Changed);
        cx.notify();
    }

    /// Drops the typed text and the picks, for a workspace that may show neither.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.set(String::new(), cx);
        self.set_filter(FilterSet::default(), cx);
    }
}

fn field_label(field: FilterField) -> gpui::SharedString {
    match field {
        FilterField::Artist => rox_i18n::t!("filter-field-artist"),
        FilterField::AlbumArtist => rox_i18n::t!("filter-field-album-artist"),
        FilterField::Album => rox_i18n::t!("filter-field-album"),
        FilterField::Genre => rox_i18n::t!("filter-field-genre"),
        FilterField::Year => rox_i18n::t!("filter-field-year"),
        FilterField::Folder => rox_i18n::t!("filter-field-folder"),
        FilterField::Source => rox_i18n::t!("filter-field-source"),
        FilterField::Comment => rox_i18n::t!("filter-field-comment"),
        FilterField::Composer => rox_i18n::t!("tags-field-composer"),
        FilterField::OriginalYear => rox_i18n::t!("head-piece-original-year"),
        rox_library::text_filter_fields!() => field
            .text()
            .map(crate::order::text_label)
            .unwrap_or_default(),
        FilterField::Extra(tag) => crate::order::extra_label(tag),
    }
}

fn value_label(field: FilterField, value: &str) -> String {
    match field {
        FilterField::Year | FilterField::OriginalYear if value == "0" => {
            rox_i18n::t!("filter-unknown").to_string()
        }
        FilterField::Source => rox_library::cue::source_label(value),
        _ if value.is_empty() => rox_i18n::t!("filter-unknown").to_string(),
        _ => value.to_string(),
    }
}

/// Whether the workspace has a Query box that filters it. Without one, whatever would filter
/// opens Search.
pub fn filters(query: &Entity<SharedQuery>, cx: &App) -> bool {
    declared::SHOW_IN.now() == ShowIn::Adaptive && query.read(cx).has_box()
}

/// Adds the album's or artist's tag to the filter, or takes it off when it's there.
pub fn toggle_pin(state: &AppState, pin: &Pin, cx: &mut App) {
    let (field, name) = match pin {
        Pin::Album { title, .. } => (FilterField::Album, title),

        // A name no album is filed under is one of the tracks' own artists.
        Pin::Artist(name) => {
            let files_albums = state
                .library
                .read(cx)
                .projection()
                .is_some_and(|projection| {
                    projection
                        .album_artists
                        .strings
                        .iter()
                        .any(|held| value_eq(held, name, projection.fold))
                });

            match files_albums {
                true => (FilterField::AlbumArtist, name),
                false => (FilterField::Artist, name),
            }
        }

        Pin::Playlist(_) => return,
    };

    toggle_pick(&state.query, field, name, cx);
}

/// A click on a tag's value: toggles it in the filter, or opens Search on it where nothing
/// filters.
pub fn find_pick(
    query: &Entity<SharedQuery>,
    field: FilterField,
    value: &str,
    window: &mut Window,
    cx: &mut App,
) {
    if filters(query, cx) {
        toggle_pick(query, field, value, cx);
        return;
    }

    let name = match field {
        FilterField::Artist => "artist",
        FilterField::AlbumArtist => "albumartist",
        FilterField::Album => "album",
        FilterField::Genre => "genre",
        FilterField::Year => "year",
        _ => return,
    };
    crate::openers::quick_play(field_term(name, value), window, cx);
}

/// `find_pick` for a field that's searched as text.
pub fn find_term(
    query: &Entity<SharedQuery>,
    field: &str,
    value: &str,
    window: &mut Window,
    cx: &mut App,
) {
    if filters(query, cx) {
        toggle_term(query, field, value, cx);
        return;
    }

    crate::openers::quick_play(field_term(field, value), window, cx);
}

pub fn field_term(field: &str, value: &str) -> String {
    format!("{field}:\"{value}\"")
}

pub fn toggle_pick(query: &Entity<SharedQuery>, field: FilterField, value: &str, cx: &mut App) {
    query.update(cx, |query, cx| {
        let mut filter = query.filter().clone();
        filter.toggle(field, value);
        query.set_filter(filter, cx);
    });
}

pub fn toggle_term(query: &Entity<SharedQuery>, field: &str, value: &str, cx: &mut App) {
    query.update(cx, |query, cx| {
        let next = toggled_term(query.text(), &field_term(field, value));
        query.set(next, cx);
    });
}

fn toggled_term(text: &str, term: &str) -> String {
    let Some(at) = text.find(term) else {
        return match text.trim_end() {
            "" => term.to_string(),
            head => format!("{head} {term}"),
        };
    };
    let head = text[..at].trim_end();
    let tail = text[at + term.len()..].trim_start();
    match (head.is_empty(), tail.is_empty()) {
        (true, _) => tail.to_string(),
        (false, true) => head.to_string(),
        (false, false) => format!("{head} {tail}"),
    }
}

pub fn filter_chips(query: &Entity<SharedQuery>, cx: &App) -> Option<Div> {
    let filter = query.read(cx).filter().clone();

    if filter.fields_empty() {
        return None;
    }
    let mut strip = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(tokens::SPACE_XS);
    let mut ix = 0usize;
    for (field, values) in &filter.fields {
        for value in values {
            let q = query.clone();
            let (field, value) = (*field, value.clone());
            let label = format!("{}: {}", field_label(field), value_label(field, &value));
            strip = strip.child(
                div()
                    .id(("filter-chip", ix))
                    .flex()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .pl(tokens::SPACE_XS)
                    .pr(px(3.))
                    .py(px(1.))
                    .rounded(tokens::RADIUS)
                    .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
                    .bg(palette::bg_control())
                    .text_xs()
                    .text_color(palette::text())
                    .cursor_pointer()
                    .hover(|d| d.bg(palette::bg_control_hover()))
                    .on_click(move |_, _, cx| {
                        q.update(cx, |query, cx| {
                            let mut filter = query.filter().clone();
                            filter.toggle(field, &value);
                            query.set_filter(filter, cx);
                        });
                    })
                    .child(SharedString::from(label))
                    .child(
                        svg()
                            .path(icons::CLOSE)
                            .size(px(10.))
                            .text_color(palette::text_muted()),
                    ),
            );
            ix += 1;
        }
    }
    let q = query.clone();
    strip = strip.child(
        div()
            .id("filter-chips-clear")
            .flex()
            .items_center()
            .px(tokens::SPACE_XS)
            .py(px(1.))
            .rounded(tokens::RADIUS)
            .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
            .text_xs()
            .text_color(palette::text_muted())
            .cursor_pointer()
            .hover(|d| d.text_color(palette::text()))
            .on_click(move |_, _, cx| {
                q.update(cx, |query, cx| query.set_filter(FilterSet::default(), cx));
            })
            .child(rox_i18n::t!("filter-clear")),
    );
    Some(strip)
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuerySource {
    Local,
    #[default]
    Global,
    Selection,
}

fn source_items<P: 'static>(
    mut menu: PopupMenu,
    get: impl Fn(&P) -> QuerySource + Clone + 'static,
    is_shown: impl Fn(&P) -> bool + Clone + 'static,
    panel: &Entity<P>,
    set: impl Fn(&mut P, QuerySource, &mut Context<P>) + Clone + 'static,
    toggle: impl Fn(&mut P, bool, &mut Context<P>) + Clone + 'static,
) -> PopupMenu {
    let shown_read = is_shown.clone();
    menu = menu.item(panel::check_row(
        rox_i18n::t!("query-show-search-box"),
        Some(icons::EYE),
        is_shown,
        move |this, cx| {
            let on = shown_read(this);
            toggle(this, !on, cx);
        },
        panel,
    ));
    for (label, icon, source) in [
        (
            rox_i18n::t!("query-own-query"),
            icons::SEARCH,
            QuerySource::Local,
        ),
        (
            rox_i18n::t!("query-shared-query"),
            icons::GLOBE,
            QuerySource::Global,
        ),
        (
            rox_i18n::t!("query-source-selection"),
            icons::PIN,
            QuerySource::Selection,
        ),
    ] {
        let get = get.clone();
        let set = set.clone();
        menu = menu.item(panel::check_row(
            label,
            Some(icon),
            move |this: &P| get(this) == source,
            move |this, cx| set(this, source, cx),
            panel,
        ));
    }
    menu
}

#[allow(clippy::too_many_arguments)]
pub fn search_flyout<P: 'static>(
    menu: PopupMenu,
    get: impl Fn(&P) -> QuerySource + Clone + 'static,
    is_shown: impl Fn(&P) -> bool + Clone + 'static,
    panel: &Entity<P>,
    set: impl Fn(&mut P, QuerySource, &mut Context<P>) + Clone + 'static,
    toggle: impl Fn(&mut P, bool, &mut Context<P>) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let panel = panel.clone();
    let submenu = PopupMenu::build(window, cx, move |submenu, _, cx| {
        panel::follow_panel(&panel, cx);
        source_items(
            submenu.check_side(Side::Right),
            get,
            is_shown,
            &panel,
            set,
            toggle,
        )
    });
    menu.item(PopupMenuItem::submenu(
        rox_i18n::t!("query-search"),
        submenu,
    ))
}

pub fn search_rows<'a, P: 'static>(
    rows: Rows<'a>,
    show: bool,
    on_show: impl Fn(&mut P, bool, &mut Context<P>) + 'static,
    source: QuerySource,
    on_source: impl Fn(&mut P, QuerySource, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Rows<'a> {
    let rows = rows.keyed(
        "query-search-box",
        &["search", "filter", "query"],
        panel::toggle(show, on_show, cx),
    );
    source_rows(rows, source, on_source, cx)
}

pub fn source_rows<'a, P: 'static>(
    rows: Rows<'a>,
    current: QuerySource,
    on_pick: impl Fn(&mut P, QuerySource, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Rows<'a> {
    rows.keyed(
        "query-source",
        &["search", "filter", "query", "shared", "own", "selection"],
        source_choices(current, on_pick, cx),
    )
}

fn source_choices<P: 'static>(
    current: QuerySource,
    on_pick: impl Fn(&mut P, QuerySource, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    panel::choices_shared(
        &[
            (rox_i18n::t!("query-source-shared"), QuerySource::Global),
            (rox_i18n::t!("query-source-own"), QuerySource::Local),
            (
                rox_i18n::t!("query-source-selection"),
                QuerySource::Selection,
            ),
        ],
        current,
        on_pick,
        cx,
    )
}

// The panel fields QueryFilter reads. Every panel points these at its own fields,
// so the provided methods below are the one copy of the query wiring.
pub struct QueryFields<'a> {
    pub shared: &'a Entity<SharedQuery>,
    pub selection: &'a Entity<Selection>,
    pub query_box: &'a Entity<SearchBox>,
    pub source: QuerySource,
    pub query: &'a str,
    pub box_shown: bool,
    pub selection_ids: &'a [i64],
}

pub struct QueryFieldsMut<'a> {
    pub source: &'a mut QuerySource,
    pub query: &'a mut String,
    pub box_shown: &'a mut bool,
    pub resync: &'a mut bool,
    pub selection_ids: &'a mut Vec<i64>,
}

pub trait QueryFilter: Sized + 'static {
    fn query_fields(&self) -> QueryFields<'_>;
    fn query_fields_mut(&mut self) -> QueryFieldsMut<'_>;
    fn rebuild_query_view(&mut self, cx: &mut Context<Self>);

    fn after_query_change(&mut self, cx: &mut Context<Self>) {
        let _ = cx;
    }

    fn effective_query(&self, cx: &App) -> String {
        match self.query_fields().source {
            QuerySource::Global => self.query_fields().shared.read(cx).text().to_string(),
            QuerySource::Local | QuerySource::Selection if self.query_fields().box_shown => {
                self.query_fields().query.to_string()
            }
            QuerySource::Local | QuerySource::Selection => String::new(),
        }
    }

    fn effective_filter(&self, cx: &App) -> FilterSet {
        match self.query_fields().source {
            QuerySource::Global => self.query_fields().shared.read(cx).filter().clone(),
            QuerySource::Local => FilterSet::default(),
            QuerySource::Selection => {
                FilterSet::with_ids(self.query_fields().selection_ids.to_vec())
            }
        }
    }

    fn query_box_text(&self, cx: &App) -> String {
        match self.query_fields().source {
            QuerySource::Global => self.query_fields().shared.read(cx).text().to_string(),
            QuerySource::Local | QuerySource::Selection => self.query_fields().query.to_string(),
        }
    }

    fn sync_query_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.query_box_text(cx);
        self.query_fields()
            .query_box
            .clone()
            .update(cx, |box_, cx| {
                if box_.query() != text {
                    box_.set_value(&text, window, cx);
                }
            });
    }

    fn pick_query_source(&mut self, source: QuerySource, cx: &mut Context<Self>) {
        if self.query_fields().source == source {
            return;
        }
        *self.query_fields_mut().source = source;

        if source == QuerySource::Selection {
            let ids = self.query_fields().selection.read(cx).tracks().to_vec();
            *self.query_fields_mut().selection_ids = ids;
        }
        *self.query_fields_mut().resync = true;
        self.rebuild_query_view(cx);
        cx.notify();
        self.after_query_change(cx);
    }

    fn on_query_box_changed(&mut self, cx: &mut Context<Self>) {
        let text = self.query_fields().query_box.read(cx).query().to_string();
        match self.query_fields().source {
            QuerySource::Global => {
                self.query_fields()
                    .shared
                    .clone()
                    .update(cx, |q, cx| q.set(text, cx));
            }
            QuerySource::Local | QuerySource::Selection => {
                *self.query_fields_mut().query = text;
                self.rebuild_query_view(cx);
            }
        }
        cx.notify();
        self.after_query_change(cx);
    }

    fn jump_to_query(&mut self, field: &str, value: &str, cx: &mut Context<Self>) {
        if value.is_empty() {
            return;
        }
        let query = field_term(field, value);
        match self.query_fields().source {
            QuerySource::Global => {
                if !filters(self.query_fields().shared, cx) {
                    *self.query_fields_mut().box_shown = true;
                }
                self.query_fields()
                    .shared
                    .clone()
                    .update(cx, |q, cx| q.set(query, cx));
            }

            QuerySource::Local | QuerySource::Selection => {
                *self.query_fields_mut().box_shown = true;
                *self.query_fields_mut().query = query;
                self.rebuild_query_view(cx);
            }
        }
        *self.query_fields_mut().resync = true;
        cx.notify();
        self.after_query_change(cx);
    }

    fn on_selection_changed(&mut self, source: EntityId, cx: &mut Context<Self>) {
        if self.query_fields().source != QuerySource::Selection || source == cx.entity().entity_id()
        {
            return;
        }
        let ids = self.query_fields().selection.read(cx).tracks().to_vec();
        *self.query_fields_mut().selection_ids = ids;
        self.rebuild_query_view(cx);
        cx.notify();
        self.after_query_change(cx);
    }

    fn on_shared_query_changed(&mut self, cx: &mut Context<Self>) {
        if self.query_fields().source != QuerySource::Global {
            return;
        }
        *self.query_fields_mut().resync = true;
        self.rebuild_query_view(cx);
        cx.notify();
        self.after_query_change(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn clearing_drops_the_text_and_the_picks(cx: &mut gpui::TestAppContext) {
        let query = cx.new(|_| SharedQuery::default());
        query.update(cx, |query, cx| {
            let mut filter = FilterSet::default();
            filter.toggle(FilterField::Artist, "Infected Mushroom");
            query.set_filter(filter, cx);
            query.set("mescaline".into(), cx);
            query.register_box();

            query.clear(cx);

            assert_eq!(query.text(), "");
            assert!(query.filter().is_empty());
            // The boxes on screen are counted apart, and go as their panels do.
            assert!(query.has_box());
        });
    }

    #[test]
    fn a_term_lands_on_the_end_of_whats_typed() {
        assert_eq!(toggled_term("", "title:\"Dockside\""), "title:\"Dockside\"");
        assert_eq!(
            toggled_term("remix", "title:\"Dockside\""),
            "remix title:\"Dockside\""
        );
    }

    #[test]
    fn the_same_term_again_comes_back_off() {
        assert_eq!(toggled_term("title:\"Dockside\"", "title:\"Dockside\""), "");
        assert_eq!(
            toggled_term("remix title:\"Dockside\"", "title:\"Dockside\""),
            "remix"
        );
        assert_eq!(
            toggled_term("remix title:\"Dockside\" 2013", "title:\"Dockside\""),
            "remix 2013"
        );
        assert_eq!(
            toggled_term("title:\"Dockside\" remix", "title:\"Dockside\""),
            "remix"
        );
    }
}
