use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};

use gpui::{
    App, Bounds, ClickEvent, Context, Div, ElementId, Entity, FocusHandle, Focusable as _,
    KeyBinding, MouseButton, MouseDownEvent, Pixels, ScrollHandle, SharedString, Stateful,
    Subscription, WeakEntity, Window, actions, div, prelude::*, px, size, svg,
};
use gpui_component::input::{Enter, Input, InputEvent, InputState};
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::table::{Column, ColumnSort, Table, TableDelegate, TableEvent, TableState};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Sizable, Size};
use rox_panel_api::spin::Spinner;

use rox_library::cue::{TrackKey, local};
use rox_library::rating;
use rox_library::text_tags::TextTag;
use rox_library::writer::{self, Change, Edit, Field, UnknownValue};

use crate::matching::open_or_focus;
use crate::tags::guess;
use crate::tags::replace;
use rox_core::settings::{RatingStyle, Settings, rating_style};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_net::providers;
use rox_panel_api::panel::{self, AppState};
use rox_panel_api::suggest;
use rox_panel_api::track_ui::track_columns::{self, Choice, ColumnGroup};
use rox_panel_api::unsaved::{self, Leaving};
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::ui::{
    self as settings_ui, SECTION_GAP, Seg, kbd_line, section, section_with_control,
};
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::catalog::Library;

mod guess_panel;
mod replace_panel;
mod save;
mod sections;
mod table;

/// The fields every file has a row for, then the shown text tags, which are opt-in columns.
static FIELDS: LazyLock<Vec<(Field, &'static str, bool)>> = LazyLock::new(|| {
    let texts = TextTag::SHOWN
        .into_iter()
        .zip(TEXT_LABELS.iter())
        .map(|(tag, label)| (Field::Text(tag), *label, false));

    NAMED_FIELDS.iter().cloned().chain(texts).collect()
});

/// Each shown text tag's column name with spaces, the way the other labels are spelled.
static TEXT_LABELS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    TextTag::SHOWN
        .iter()
        .map(|tag| &*Box::leak(tag.column().replace('_', " ").into_boxed_str()))
        .collect()
});

const NAMED_FIELDS: &[(Field, &str, bool)] = &[
    (Field::Title, "title", true),
    (Field::TitleSort, "title sort", true),
    (Field::Artist, "artist", false),
    (Field::ArtistSort, "artist sort", false),
    (Field::AlbumArtist, "album artist", false),
    (Field::AlbumArtistSort, "album artist sort", false),
    (Field::Album, "album", false),
    (Field::AlbumSort, "album sort", false),
    (Field::Genre, "genre", false),
    (Field::Year, "year", false),
    (Field::OriginalDate, "original date", false),
    (Field::TrackNo, "track", true),
    (Field::DiscNo, "disc", true),
    (Field::Comment, "comment", false),
    (Field::Composer, "composer", false),
    (Field::Rating, "rating", false),
];

/// Disk-bound, so capped where the convert and analysis pools are.
const SAVE_WORKERS: usize = 4;

const LEAD: usize = 1;

const TAG_PREFIX: &str = "tag:";

const TAG_WIDTH: f32 = 150.;

const OPT_IN_COLUMNS: &[&str] = &[
    "title sort",
    "artist sort",
    "album artist sort",
    "album sort",
];

fn opt_in_column(key: &str) -> bool {
    key.starts_with(TAG_PREFIX) || OPT_IN_COLUMNS.contains(&key) || TEXT_LABELS.contains(&key)
}

fn sort_field(label: &str) -> bool {
    OPT_IN_COLUMNS.contains(&label)
}

fn form_fields(sort_fields: bool) -> Vec<usize> {
    FIELDS
        .iter()
        .enumerate()
        .filter(|(_, (_, label, _))| sort_fields || !sort_field(label))
        .map(|(i, _)| i)
        .collect()
}

/// Whether a field is a shown text tag the form holds only once there's something in it.
/// Grouping is always in the form, since shuffle can keep a grouping together.
fn on_rail(i: usize) -> bool {
    matches!(FIELDS[i].0, Field::Text(tag) if tag != TextTag::Grouping)
}

/// A rail field is in the form when any track has a value for it, when something has filled it,
/// or once it's been added from the rail.
fn in_form(i: usize, filled: &[SharedString], mixed: &[bool], current: &str, added: bool) -> bool {
    !on_rail(i)
        || added
        || mixed.get(i).copied().unwrap_or(false)
        || filled.get(i).is_some_and(|value| !value.is_empty())
        || !current.is_empty()
}

/// The fields to save: each one whose input moved off what the tracks share, or that is armed
/// to clear. An empty field over an empty value never makes the list.
fn armed_fields(
    values: &[String],
    filled: &[SharedString],
    cleared: &[bool],
    single: bool,
) -> Vec<(usize, String)> {
    FIELDS
        .iter()
        .enumerate()
        .filter(|(_, (_, _, per_track))| single || !per_track)
        .filter_map(|(i, _)| {
            let value = values.get(i)?;
            let unchanged = value == filled.get(i).map_or("", |v| v.as_ref());

            (!unchanged || cleared.get(i).copied().unwrap_or(false)).then(|| (i, value.clone()))
        })
        .collect()
}

fn first_form_input(sort_fields: bool, single: bool) -> usize {
    form_fields(sort_fields)
        .into_iter()
        .find(|&i| {
            let (field, _, per_track) = &FIELDS[i];
            (single || !per_track) && *field != Field::Rating
        })
        .unwrap_or(0)
}

const LABEL_CHAR_W: f32 = 7.5;

const LABEL_MIN_W: f32 = 84.;

/// A field's info mark and the gap before it.
const MARK_W: f32 = 17.;

const TIP_W: Pixels = px(280.);

fn label_column_w(rows: &[usize]) -> f32 {
    rows.iter()
        .map(|i| {
            let mark = field_note(FIELDS[*i].1).map_or(0., |_| MARK_W);
            field_title(FIELDS[*i].1).chars().count() as f32 * LABEL_CHAR_W + mark
        })
        .fold(LABEL_MIN_W, f32::max)
        .ceil()
}

fn fills_sort_field(values: &[(Field, String)]) -> bool {
    values.iter().any(|(field, value)| {
        !value.trim().is_empty()
            && FIELDS
                .iter()
                .any(|(f, label, _)| f == field && sort_field(label))
    })
}

fn sort_columns_to_show(values: &[(Field, String)], shown: &HashSet<String>) -> Vec<&'static str> {
    FIELDS
        .iter()
        .filter(|(field, label, _)| {
            sort_field(label)
                && !shown.contains(*label)
                && values
                    .iter()
                    .any(|(f, value)| f == field && !value.trim().is_empty())
        })
        .map(|(_, label, _)| *label)
        .collect()
}

fn column_shown(key: &str, hidden: &HashSet<String>, shown: &HashSet<String>) -> bool {
    if opt_in_column(key) {
        shown.contains(key)
    } else {
        !hidden.contains(key)
    }
}

pub(crate) fn field_title(key: &str) -> SharedString {
    rox_i18n::try_translate(&format!("tags-field-{}", key.replace(' ', "-")))
        .unwrap_or_else(|| title_case(key).into())
}

/// What a field is for, where rox does something with it that its name doesn't say.
fn field_note(key: &str) -> Option<SharedString> {
    (key == TextTag::Grouping.column()).then(|| rox_i18n::t!("tags-field-grouping-tip"))
}

fn with_note(id: impl Into<ElementId>, note: SharedString, on: Div) -> Stateful<Div> {
    on.id(id).tooltip(move |window, cx| {
        let note = note.clone();

        // Capped on its own block: a cap on the tooltip's text row clips instead of wrapping.
        Tooltip::element(move |_, _| div().max_w(TIP_W).child(note.clone())).build(window, cx)
    })
}

/// The field's name, with its note behind an info mark where it has one.
fn noted_title(id: impl Into<ElementId>, key: &str) -> Div {
    let mark = field_note(key).map(|note| {
        let glyph = svg()
            .path(icons::INFO)
            .size(px(13.))
            .text_color(palette::text_muted());

        with_note(id, note, div().flex_none().child(glyph))
    });

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(field_title(key))
        .children(mark)
}

fn title_case(label: &str) -> String {
    label
        .split(' ')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Where a column sits in the grouped column menu, as the other column choosers place it.
fn column_group(key: &str) -> ColumnGroup {
    if sort_field(key) {
        return ColumnGroup::SortNames;
    }

    let field = FIELDS.iter().find(|(_, label, _)| *label == key);
    match field.map(|(field, _, _)| field) {
        Some(Field::Text(tag)) => ColumnGroup::of_text(*tag),

        Some(Field::OriginalDate) => ColumnGroup::Release,

        Some(Field::Composer) => ColumnGroup::Classical,

        _ => ColumnGroup::Basics,
    }
}

/// The column menu's check row for the column `key`.
fn column_choice(key: SharedString, label: SharedString) -> Choice<TagEditor> {
    let shown = key.clone();

    Choice {
        label,
        group: column_group(&key),
        is_on: Rc::new(move |editor: &TagEditor| {
            column_shown(&shown, &editor.hidden, &editor.shown)
        }),
        toggle: Rc::new(move |editor: &mut TagEditor, cx: &mut Context<TagEditor>| {
            editor.toggle_column(key.clone(), cx)
        }),
    }
}

fn column_keys() -> impl Iterator<Item = &'static str> {
    std::iter::once("file").chain(FIELDS.iter().map(|(_, label, _)| *label))
}

fn canonical_ix(key: &str) -> Option<usize> {
    column_keys().position(|k| k == key)
}

fn default_widths() -> Vec<f32> {
    std::iter::once(220.)
        .chain(FIELDS.iter().map(|(field, _, _)| match field {
            Field::Year | Field::TrackNo | Field::DiscNo => 64.,
            Field::OriginalDate | Field::Rating => 96.,
            _ => 150.,
        }))
        .collect()
}

/// Columns that came after the first saved layouts, newest first. A layout saved before one of
/// them holds one width per column it had, in this order, so its length names its build.
fn added_columns() -> [&'static [&'static str]; 4] {
    [
        &TEXT_LABELS,
        &["original date"],
        &["composer"],
        OPT_IN_COLUMNS,
    ]
}

fn placed_widths(saved: &[f32]) -> Option<Vec<f32>> {
    let defaults = default_widths();
    let added = added_columns();

    (0..=added.len()).find_map(|before| {
        let missing = |key: &str| added[..before].iter().any(|added| added.contains(&key));
        if column_keys().filter(|key| !missing(key)).count() != saved.len() {
            return None;
        }

        let mut old = saved.iter().copied();
        Some(
            column_keys()
                .zip(&defaults)
                .map(|(key, &default)| match missing(key) {
                    true => default,
                    false => old.next().unwrap_or(default),
                })
                .collect(),
        )
    })
}

#[derive(Clone)]
struct TagColumn {
    key: String,
    name: SharedString,
    text: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ColumnKind {
    File,
    Field(usize),
    Tag(usize),
}

fn column_kind(key: &str, tags: &[TagColumn]) -> Option<ColumnKind> {
    if let Some(tag) = key.strip_prefix(TAG_PREFIX) {
        return tags
            .iter()
            .position(|column| column.key == tag)
            .map(ColumnKind::Tag);
    }
    if key == "file" {
        return Some(ColumnKind::File);
    }
    FIELDS
        .iter()
        .position(|(_, label, _)| *label == key)
        .map(ColumnKind::Field)
}

fn column_rank(key: &str, tags: &[TagColumn]) -> Option<usize> {
    if let Some(ix) = canonical_ix(key) {
        return Some(ix);
    }
    let tag = key.strip_prefix(TAG_PREFIX)?;
    let at = tags.iter().position(|column| column.key == tag)?;
    Some(LEAD + FIELDS.len() + at)
}

/// Where a column joins `columns`: right after the nearest one that ranks before it, wherever
/// that one was dragged to.
fn column_slot(columns: &[Column], key: &str, tags: &[TagColumn]) -> Option<usize> {
    let rank = column_rank(key, tags)?;
    let before = columns
        .iter()
        .enumerate()
        .filter_map(|(ix, column)| Some((column_rank(column.key.as_ref(), tags)?, ix)))
        .filter(|(other, _)| *other < rank)
        .max();

    Some(before.map_or(0, |(_, ix)| ix + 1))
}

/// Puts `columns` in the saved order. One the order doesn't name goes to its slot.
fn in_saved_order(columns: Vec<Column>, order: &[String], tags: &[TagColumn]) -> Vec<Column> {
    // A file can hold a tag under another case than the one the order was saved with.
    let place = |column: &Column| {
        let key = column.key.as_ref();
        order.iter().position(|saved| saved == key).or_else(|| {
            order
                .iter()
                .position(|saved| saved.eq_ignore_ascii_case(key))
        })
    };
    let (mut placed, rest): (Vec<Column>, Vec<Column>) = columns
        .into_iter()
        .partition(|column| place(column).is_some());
    placed.sort_by_key(|column| place(column));

    for column in rest {
        let at = column_slot(&placed, column.key.as_ref(), tags).unwrap_or(placed.len());
        placed.insert(at, column);
    }
    placed
}

fn field_owning(key: &str) -> Option<&'static str> {
    const ALIASES: &[(&str, &str)] = &[
        ("tit2", "title"),
        ("tsot", "title sort"),
        ("titlesort", "title sort"),
        ("titlesortorder", "title sort"),
        ("tpe1", "artist"),
        ("tsop", "artist sort"),
        ("artistsort", "artist sort"),
        ("artistsortorder", "artist sort"),
        ("tpe2", "album artist"),
        ("albumartist", "album artist"),
        ("tso2", "album artist sort"),
        ("albumartistsort", "album artist sort"),
        ("albumartistsortorder", "album artist sort"),
        ("talb", "album"),
        ("tsoa", "album sort"),
        ("albumsort", "album sort"),
        ("albumsortorder", "album sort"),
        ("tcon", "genre"),
        ("tdrc", "year"),
        ("tyer", "year"),
        ("date", "year"),
        ("tdor", "original date"),
        ("originalyear", "original date"),
        ("originalreleasedate", "original date"),
        ("trck", "track"),
        ("tracknumber", "track"),
        ("tpos", "disc"),
        ("discnumber", "disc"),
        ("partofset", "disc"),
        ("comm", "comment"),
        ("popm", "rating"),
        ("musicbrainzalbumtype", "release type"),
        ("tpub", "label"),
        ("publisher", "label"),
        ("organization", "label"),
        ("tmed", "media"),
        ("originalmediatype", "media"),
        ("musicbrainzalbumreleasecountry", "release country"),
        ("tit1", "grouping"),
        ("grp1", "grouping"),
        ("contentgroup", "grouping"),
        ("tpe3", "conductor"),
        ("text", "lyricist"),
        ("tpe4", "remixer"),
        ("mixartist", "remixer"),
    ];
    let letters = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(|c| c.to_lowercase())
            .collect()
    };
    let key = letters(key);
    if key.is_empty() {
        return None;
    }
    FIELDS
        .iter()
        .map(|(_, label, _)| *label)
        .find(|label| letters(label) == key)
        .or_else(|| {
            ALIASES
                .iter()
                .find(|(alias, _)| *alias == key)
                .map(|(_, label)| *label)
        })
}

fn tag_key_of(raw: &str) -> Option<String> {
    let key = raw.trim();
    (!key.is_empty() && field_owning(key).is_none()).then(|| key.to_owned())
}

/// Kept byte for byte: trimming a key like a TXXX ALBUMARTISTSORT would skip it silently at save.
fn file_tag_key(key: &str) -> Option<String> {
    (!key.is_empty()).then(|| key.to_owned())
}

/// The tag columns asked for that no open file carries. A key a named field owns is left out: a
/// file can spell one, but writing it fresh would shadow that field.
fn pinned_tags(shown: &HashSet<String>, carried: impl Fn(&str) -> bool) -> Vec<String> {
    shown
        .iter()
        .filter_map(|column| column.strip_prefix(TAG_PREFIX))
        .filter(|key| tag_key_of(key).as_deref() == Some(*key) && !carried(key))
        .map(str::to_owned)
        .collect()
}

/// Turns a remembered tag column to the spelling the open files hold it under, where they
/// hold it under another case only. A format that keeps a name its own way hands `Language`
/// back as `LANGUAGE`, and that's the column that was asked for.
fn respell_tags(shown: &mut HashSet<String>, carried: &[&str]) {
    let respelled: Vec<(String, String)> = shown
        .iter()
        .filter_map(|column| {
            let key = column.strip_prefix(TAG_PREFIX)?;
            if carried.contains(&key) {
                return None;
            }

            let held = carried.iter().find(|held| held.eq_ignore_ascii_case(key))?;
            Some((column.clone(), format!("{TAG_PREFIX}{held}")))
        })
        .collect();

    for (was, now) in respelled {
        shown.remove(&was);
        shown.insert(now);
    }
}

/// Whether the row at `at`, added by name as `key`, can become a table column: no named field
/// owns the name and no other row holds it.
fn can_be_column(key: &str, at: usize, keys: &[Option<String>]) -> bool {
    let taken = keys
        .iter()
        .enumerate()
        .any(|(ix, other)| ix != at && other.as_deref() == Some(key));

    field_owning(key).is_none() && !taken
}

/// What a saved row does to the remembered columns: a tag added by name is kept, and removing a
/// row no file carries drops its column, which is all that holds the row there.
fn remember_tag(
    shown: &mut HashSet<String>,
    key: &str,
    authored: bool,
    files: usize,
    removed: bool,
) {
    let column = format!("{TAG_PREFIX}{key}");
    match (authored, removed) {
        (true, false) => {
            shown.insert(column);
        }

        (false, true) if files == 0 => {
            shown.remove(&column);
        }

        _ => {}
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum TagIntent {
    Keep,
    Drop,
    Set(String),
}

fn fold_tag_intents(intents: Vec<(String, TagIntent)>) -> Vec<(String, TagIntent)> {
    let mut out: Vec<(String, TagIntent)> = Vec::with_capacity(intents.len());
    for (key, intent) in intents {
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some(folded) => {
                if intent != TagIntent::Keep {
                    folded.1 = intent;
                }
            }
            None => out.push((key, intent)),
        }
    }
    out
}

fn tag_change_for(
    key: &str,
    intent: &TagIntent,
    baseline: &[(String, UnknownValue)],
) -> Option<Change> {
    let value = match intent {
        TagIntent::Keep => return None,
        TagIntent::Drop => None,
        TagIntent::Set(value) => (!value.is_empty()).then(|| value.clone()),
    };
    let carried = baseline.iter().any(|(k, _)| k == key);
    let current = baseline.iter().find_map(|(k, v)| match v {
        UnknownValue::Text(text) if k == key => Some(text.as_str()),
        _ => None,
    });
    match &value {
        None if !carried => return None,
        Some(v) if current == Some(v.as_str()) => return None,
        _ => {}
    }
    Some(Change {
        field: Field::Unknown(key.to_owned()),
        value,
    })
}

fn fold_cell(current: &str, seed: &str, base: &str, form: Option<&str>) -> Option<SharedString> {
    if current != seed {
        return None;
    }
    Some(SharedString::from(form.unwrap_or(base).to_owned()))
}

fn baseline_value<'a>(baseline: &'a [(Field, String)], field: &Field) -> &'a str {
    baseline
        .iter()
        .find(|(f, _)| f == field)
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}

fn shared_value(field: &Field, baselines: &[Vec<(Field, String)>]) -> (SharedString, bool) {
    let mut values = baselines.iter().map(|fields| baseline_value(fields, field));
    let first = values.next().unwrap_or_default();
    let mixed = values.any(|v| v != first);
    let value = if mixed {
        SharedString::default()
    } else {
        SharedString::from(first.to_owned())
    };
    (value, mixed)
}

fn change_for(field: &Field, value: String, baseline: &[(Field, String)]) -> Option<Change> {
    if value == baseline_value(baseline, field) {
        return None;
    }
    Some(Change {
        field: field.clone(),
        value: (!value.is_empty()).then_some(value),
    })
}

fn tag_baseline_value(baseline: Option<&Vec<(String, UnknownValue)>>, key: &str) -> String {
    baseline
        .into_iter()
        .flatten()
        .find_map(|(k, value)| match value {
            UnknownValue::Text(text) if k == key => Some(text.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
fn fold_column(
    form_value: &str,
    filled: &str,
    bases: &[String],
    cells: &[Entity<InputState>],
    seeds: &mut [SharedString],
    reseed: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let drifted = form_value != filled;

    if !reseed && !drifted {
        return false;
    }
    let form = drifted.then_some(form_value);
    for ((cell, base), seed) in cells.iter().zip(bases).zip(seeds) {
        let current = cell.read(cx).value().clone();
        let Some(target) = fold_cell(&current, seed, base, form) else {
            continue;
        };
        if current != target {
            let value = target.clone();
            cell.update(cx, |cell, cx| cell.set_value(value, window, cx));
        }
        *seed = target;
    }
    drifted
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn field_placeholder(field: &Field) -> &'static str {
    match field {
        Field::Rating => "0-10",
        _ => "",
    }
}

fn rating_field(input: &Entity<InputState>, cx: &App) -> Div {
    let current = rating::parse_display(input.read(cx).value().trim()).unwrap_or(0);
    let input = input.clone();

    let key = input.entity_id().as_u64();
    rox_panel_api::rating_ui::control(key, current, move |value, window, cx| {
        let text = if value == 0 {
            String::new()
        } else {
            rating::display(value)
        };
        input.update(cx, |input, cx| input.set_value(text, window, cx));
    })
}

fn arm_chip(
    id: impl Into<ElementId>,
    on: bool,
    label: SharedString,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px(tokens::SPACE_XS)
        .py(px(1.))
        .rounded(tokens::RADIUS)
        .text_xs()
        .cursor_pointer()
        .map(|d| {
            if on {
                d.text_color(palette::accent())
            } else {
                d.text_color(palette::text_muted())
                    .hover(|d| d.text_color(palette::text()))
            }
        })
        .child(label)
        .on_click(on_click)
}

fn switch_row(
    id: &'static str,
    on: bool,
    label: SharedString,
    on_mouse_down: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .gap(tokens::SPACE_XS)
        .text_xs()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, on_mouse_down)
        .child(settings_ui::checkbox(on))
        .child(div().text_color(palette::text_muted()).child(label))
}

actions!(tag_editor, [FieldTab, FieldTabPrev, Save]);

const CONTEXT: &str = "TagEditor";

/// Enter on a focused button presses the button.
const SAVE_CONTEXT: &str = "TagEditor && !FocusedControl";

pub fn bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("tab", FieldTab, Some("TagField")),
        KeyBinding::new("shift-tab", FieldTabPrev, Some("TagField")),
        KeyBinding::new("enter", Save, Some(SAVE_CONTEXT)),
    ]
}

/// With no menu open, the input's Enter emits PressEnter, which saves and closes the window.
fn take_suggestion(input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    input.update(cx, |state, cx| {
        state.handle_action_for_context_menu(Box::new(Enter { secondary: false }), window, cx);
    });
}

fn accept_then_focus(
    input: &Entity<InputState>,
    target: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    take_suggestion(input, window, cx);
    window.focus(target);
    // Accepting propagates, which would let the root's tab binding move focus a second time.
    cx.stop_propagation();
}

rox_panel_kit::window_registry!(OpenTagEditors, Vec<i64>);

pub fn open(state: AppState, ids: Vec<i64>, cx: &mut App) {
    if ids.is_empty() {
        return;
    }
    let mut key = ids.clone();
    key.sort_unstable();
    open_or_focus::<OpenTagEditors>(
        key,
        move |cx| {
            let (width, height) = Settings::load()
                .windows
                .tag_editor
                .filter(|s| s.width >= 400. && s.height >= 300.)
                .map(|s| (s.width, s.height))
                .unwrap_or((1400., 680.));
            let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
            rox_panel_api::panel::open_child_window(
                cx,
                || rox_i18n::t!("tags-editor-window-title"),
                bounds,
                Some(settings_ui::MIN_SIZE),
                move |window, cx| cx.new(|cx| TagEditor::new(state, ids, window, cx)),
            )
        },
        cx,
    );
}

struct TrackRow {
    path: PathBuf,
    sub: u16,
    title: SharedString,
}

enum FileRead {
    Unsupported,
    Read {
        fields: Result<Vec<(Field, String)>, String>,
        unknown: Result<Vec<(String, UnknownValue)>, String>,
    },
}

/// A cue track's fields as the library shows them: the sheet's where it has a value, the
/// image's tags for the rest. A sheet holds no tag beyond those fields.
fn cue_read(image: &std::path::Path, sub: u16) -> FileRead {
    FileRead::Read {
        fields: writer::read_key(image, sub),
        unknown: Ok(Vec::new()),
    }
}

/// A sheet's SONGWRITER line is its track's composer, whatever key a row added it under.
fn sheet_composer(mut change: Change, sub: u16) -> Change {
    let songwriter = match &change.field {
        Field::Unknown(key) => {
            key.eq_ignore_ascii_case("SONGWRITER") || key.eq_ignore_ascii_case("COMPOSER")
        }
        _ => false,
    };
    if songwriter && !writer::writes_to_file(sub) {
        change.field = Field::Composer;
    }
    change
}

struct AdditionalTags {
    rows: Vec<AdditionalRow>,
    columns: usize,
    failed: usize,
    files: usize,
}

struct AdditionalRow {
    key: String,
    label: SharedString,
    key_input: Option<Entity<InputState>>,
    initial: SharedString,
    input: Option<Entity<InputState>>,
    binary: Option<SharedString>,
    files: usize,
    removed: bool,
    mixed: bool,
}

impl AdditionalRow {
    fn key(&self, cx: &App) -> Option<String> {
        match &self.key_input {
            Some(input) => tag_key_of(&input.read(cx).value()),
            None => file_tag_key(&self.key),
        }
    }
}

#[derive(Clone)]
enum TagCell {
    Edit(Entity<InputState>),
    Fixed(SharedString),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReplaceTarget {
    Field(usize),
    Tag(usize),
}

pub struct TagEditor {
    library: Entity<Library>,
    tracks: Vec<TrackRow>,
    baselines: Option<Vec<Vec<(Field, String)>>>,
    filled: Vec<SharedString>,
    mixed: Vec<bool>,
    cleared: Vec<bool>,
    inputs: Vec<Entity<InputState>>,
    table: bool,
    cells: Option<Vec<Vec<Entity<InputState>>>>,
    grid: Option<Entity<TableState<CellGrid>>>,
    hidden: HashSet<String>,
    shown: HashSet<String>,
    tag_cells: Option<Vec<Vec<TagCell>>>,
    seeds: Vec<Vec<SharedString>>,
    tag_seeds: Vec<Vec<SharedString>>,
    sort_fields: bool,
    /// Rail fields added this session, kept in the form even while empty.
    added: HashSet<usize>,
    guess: bool,
    pattern: Entity<InputState>,
    replace: Option<ReplaceTarget>,
    find: Entity<InputState>,
    replacement: Entity<InputState>,
    replace_regex: bool,
    replace_ignore_case: bool,
    additional: Option<AdditionalTags>,
    additional_baselines: Vec<Option<Vec<(String, UnknownValue)>>>,
    additional_open: bool,
    unsupported: usize,
    error: Option<SharedString>,
    saving: bool,
    lookup: bool,
    lookup_online: bool,
    saved: bool,
    leaving: Leaving,
    save_done: usize,
    save_total: usize,
    scroll: ScrollHandle,
    now_art: Entity<NowPlayingArt>,
    backdrop: WindowBackdrop,
    _input_events: Vec<Subscription>,
    _backdrop_changed: Subscription,
}

impl TagEditor {
    fn new(state: AppState, ids: Vec<i64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let projection = state.library.read(cx).projection().cloned();
        let tracks = {
            let library = state.library.read(cx);
            let row_of: HashMap<i64, u32> = projection
                .as_ref()
                .map(|projection| {
                    projection
                        .db_id
                        .iter()
                        .enumerate()
                        .filter(|(row, _)| !projection.is_dead(*row as u32))
                        .map(|(row, &id)| (id, row as u32))
                        .collect()
                })
                .unwrap_or_default();
            let mut tracks = Vec::with_capacity(ids.len());
            for &id in &ids {
                let Some(path) = library
                    .paths_for(&[id])
                    .ok()
                    .and_then(|mut paths| paths.pop())
                else {
                    continue;
                };
                let resolved = projection.as_ref().and_then(|projection| {
                    let row = *row_of.get(&id)?;
                    let v = projection.resolve(row);
                    Some((v.title.to_owned(), v.sub))
                });
                let (title, sub) = resolved.unwrap_or_else(|| {
                    let title = path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());
                    (title, 0)
                });
                tracks.push(TrackRow {
                    path,
                    sub,
                    title: title.into(),
                });
            }
            tracks
        };
        let inputs: Vec<Entity<InputState>> = FIELDS
            .iter()
            .map(|(field, _, _)| {
                cx.new(|cx| {
                    let mut input =
                        InputState::new(window, cx).placeholder(field_placeholder(field));
                    if *field == Field::Rating {
                        input = input.validate(|s, _| {
                            s.trim().is_empty() || rating::parse_display(s).is_some()
                        });
                    }
                    input.lsp.completion_provider = suggest::provider(&state.library, field, cx);
                    input
                })
            })
            .collect();
        let mut _input_events: Vec<Subscription> = inputs
            .iter()
            .map(|input| {
                cx.subscribe_in(
                    input,
                    window,
                    |this: &mut Self, _, event: &InputEvent, window, cx| match event {
                        InputEvent::PressEnter { .. } => this.save(window, cx),
                        InputEvent::Change => cx.notify(),
                        _ => {}
                    },
                )
            })
            .collect();

        let saved_pattern = Settings::load()
            .windows
            .tag_editor
            .map(|s| s.pattern)
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| "%artist% - %title%".to_owned());
        let pattern = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(saved_pattern)
                .placeholder("%artist% - %title%")
        });
        _input_events.push(cx.subscribe_in(
            &pattern,
            window,
            |this: &mut Self, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.apply_guesses(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        ));
        window.focus(&inputs[0].read(cx).focus_handle(cx));
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        unsaved::guard(window, cx);
        let table = tracks.len() > 1;

        let saved = Settings::load().windows.tag_editor;
        let hidden: HashSet<String> = saved
            .as_ref()
            .map(|s| s.hidden.clone())
            .unwrap_or_default()
            .into_iter()
            .filter(|key| canonical_ix(key).is_some() && !opt_in_column(key))
            .collect();
        let shown: HashSet<String> = saved
            .as_ref()
            .map(|s| s.shown.clone())
            .unwrap_or_default()
            .into_iter()
            .filter(|key| opt_in_column(key))
            .collect();
        let sort_fields = saved.as_ref().is_some_and(|s| s.sort_fields);
        let find = cx.new(|cx| InputState::new(window, cx));
        let replacement = cx.new(|cx| InputState::new(window, cx));
        for input in [&find, &replacement] {
            _input_events.push(cx.subscribe_in(
                input,
                window,
                |this: &mut Self, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.apply_replace(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            ));
        }
        let replace_regex = saved.as_ref().is_some_and(|s| s.replace_regex);
        let replace_ignore_case = saved.as_ref().is_some_and(|s| s.replace_ignore_case);
        let this = TagEditor {
            library: state.library,
            tracks,
            baselines: None,
            filled: Vec::new(),
            mixed: Vec::new(),
            cleared: vec![false; FIELDS.len()],
            inputs,
            table,
            cells: None,
            grid: None,
            hidden,
            shown,
            tag_cells: None,
            seeds: Vec::new(),
            tag_seeds: Vec::new(),
            sort_fields,
            added: HashSet::new(),
            guess: false,
            pattern,
            replace: None,
            find,
            replacement,
            replace_regex,
            replace_ignore_case,
            additional: None,
            additional_baselines: Vec::new(),
            additional_open: false,
            unsupported: 0,
            error: None,
            saving: false,
            lookup: rox_services::enrichment::metadata_available(),
            lookup_online: providers::metadata_online(),
            saved: false,
            leaving: Leaving::new(cx),
            save_done: 0,
            save_total: 0,
            scroll: ScrollHandle::new(),
            now_art: state.now_art,
            backdrop: WindowBackdrop::default(),
            _input_events,
            _backdrop_changed,
        };
        this.read_baselines(window, cx);
        this
    }

    fn read_baselines(&self, window: &mut Window, cx: &mut Context<Self>) {
        let keys: Vec<(PathBuf, u16)> = self
            .tracks
            .iter()
            .map(|track| (track.path.clone(), track.sub))
            .collect();
        cx.spawn_in(window, async move |this, cx| {
            let reads = cx
                .background_executor()
                .spawn(async move {
                    keys.iter()
                        .map(|(path, sub)| match sub {
                            0 if !writer::supported(path) => FileRead::Unsupported,
                            0 => FileRead::Read {
                                fields: writer::read(path),
                                unknown: writer::read_unknown(path),
                            },
                            sub => cue_read(path, *sub),
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.unsupported = reads
                    .iter()
                    .filter(|read| matches!(read, FileRead::Unsupported))
                    .count();
                if this.unsupported > 0 {
                    cx.notify();
                    return;
                }
                this.additional_baselines = reads
                    .iter()
                    .map(|read| match read {
                        FileRead::Read {
                            unknown: Ok(rows), ..
                        } => Some(rows.clone()),
                        _ => None,
                    })
                    .collect();

                let carried: Vec<&str> = this
                    .additional_baselines
                    .iter()
                    .flatten()
                    .flatten()
                    .map(|(key, _)| key.as_str())
                    .collect();
                respell_tags(&mut this.shown, &carried);

                let additional = build_additional(&reads, &this.shown, window, cx);
                this.additional_open = !this.table
                    && additional
                        .rows
                        .iter()
                        .any(|row| this.shown.contains(&format!("{TAG_PREFIX}{}", row.key)));
                this.additional = Some(additional);

                let mut baselines = Vec::with_capacity(reads.len());
                for (read, track) in reads.into_iter().zip(&this.tracks) {
                    let FileRead::Read { fields, .. } = read else {
                        continue;
                    };
                    match fields {
                        Ok(fields) => baselines.push(fields),
                        Err(e) => {
                            this.error = Some(format!("{}: {e}", track.title).into());
                            cx.notify();
                            return;
                        }
                    }
                }
                this.fill(baselines, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn toggle_additional(&mut self, cx: &mut Context<Self>) {
        self.additional_open = !self.additional_open;
        cx.notify();
    }

    fn toggle_remove_additional(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(row) = self
            .additional
            .as_mut()
            .and_then(|additional| additional.rows.get_mut(i))
        {
            row.removed = !row.removed;
            cx.notify();
        }
    }

    fn add_tag_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.additional.is_none() {
            return;
        }
        let key_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "tags-editor-tag-key-placeholder",
                window,
                cx,
            )
        });
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "tags-editor-tag-value-placeholder",
                window,
                cx,
            )
        });
        self._input_events.push(cx.subscribe_in(
            &key_input,
            window,
            |_: &mut Self, _, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            },
        ));
        let focus = key_input.read(cx).focus_handle(cx);
        if let Some(additional) = self.additional.as_mut() {
            additional.rows.push(AdditionalRow {
                key: String::new(),
                label: SharedString::default(),
                key_input: Some(key_input),
                initial: SharedString::default(),
                input: Some(input),
                binary: None,
                files: additional.files,
                removed: false,
                mixed: false,
            });
        }
        self.additional_open = true;
        window.focus(&focus);
        cx.notify();
    }

    fn remember_tags(&mut self, cx: &App) {
        for row in self.additional.iter().flat_map(|a| &a.rows) {
            let Some(key) = row.key(cx) else { continue };

            remember_tag(
                &mut self.shown,
                &key,
                row.key_input.is_some(),
                row.files,
                row.removed,
            );
        }
    }

    fn fill(
        &mut self,
        baselines: Vec<Vec<(Field, String)>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for ((field, _, _), input) in FIELDS.iter().zip(&self.inputs) {
            let (value, mixed) = shared_value(field, &baselines);
            input.update(cx, |input, cx| {
                if mixed {
                    input.set_placeholder(rox_i18n::t!("tags-editor-multiple-values"), window, cx);
                }
                input.set_value(value.clone(), window, cx);
            });
            self.filled.push(value);
            self.mixed.push(mixed);
        }
        self.baselines = Some(baselines);
        if self.table {
            self.seed_cells(window, cx);
            if let Some(focus) = self.first_cell_focus(cx) {
                window.focus(&focus);
            }
        }
        cx.notify();
    }

    fn persist_frame(&self, window: &Window, cx: &App) {
        let frame = window.window_bounds().get_bounds();
        let columns: Vec<(String, f32)> = self
            .grid
            .as_ref()
            .map(|grid| {
                grid.read(cx)
                    .delegate()
                    .columns
                    .iter()
                    .map(|column| (column.key.to_string(), column.width.into()))
                    .collect()
            })
            .unwrap_or_default();
        let mut hidden: Vec<String> = self.hidden.iter().cloned().collect();
        hidden.sort();
        let mut shown: Vec<String> = self.shown.iter().cloned().collect();
        shown.sort();
        let pattern = self.pattern.read(cx).value().to_string();
        let sort_fields = self.sort_fields;
        let (replace_regex, replace_ignore_case) = (self.replace_regex, self.replace_ignore_case);
        Settings::update(move |s| {
            let state = s.windows.tag_editor.get_or_insert_with(Default::default);
            state.width = frame.size.width.into();
            state.height = frame.size.height.into();

            if !columns.is_empty() {
                state.columns = placed_widths(&state.columns).unwrap_or_else(default_widths);
                state.column_order = columns.iter().map(|(key, _)| key.clone()).collect();
                for (key, width) in &columns {
                    match canonical_ix(key) {
                        Some(ix) => state.columns[ix] = *width,
                        None => {
                            if let Some(tag) = key.strip_prefix(TAG_PREFIX) {
                                state.tag_columns.insert(tag.to_owned(), *width);
                            }
                        }
                    }
                }
            }
            state.hidden = hidden;
            state.shown = shown;
            state.sort_fields = sort_fields;
            state.pattern = pattern;
            state.replace_regex = replace_regex;
            state.replace_ignore_case = replace_ignore_case;
        });
    }

    fn toggle_clear(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let on = !self.cleared.get(i).copied().unwrap_or(false);
        self.cleared[i] = on;
        self.inputs[i].update(cx, |input, cx| {
            if on {
                input.set_value("", window, cx);
                input.set_placeholder(rox_i18n::t!("tags-editor-clear-on-save"), window, cx);
            } else {
                input.set_placeholder(rox_i18n::t!("tags-editor-multiple-values"), window, cx);
            }
        });
        cx.notify();
    }

    /// Puts a rail field in the form and the cursor in it.
    fn add_rail_field(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || !on_rail(i) {
            return;
        }

        self.added.insert(i);

        // The chip presses on mouse down, and gpui focuses the chip itself after this returns.
        let focus = self.inputs[i].read(cx).focus_handle(cx);
        cx.defer_in(window, move |_, window, _| window.focus(&focus));
        cx.notify();
    }

    fn in_form(&self, i: usize, cx: &App) -> bool {
        let current = self.inputs[i].read(cx).value();
        in_form(
            i,
            &self.filled,
            &self.mixed,
            &current,
            self.added.contains(&i),
        )
    }

    fn toggle_sort_fields(&mut self, cx: &mut Context<Self>) {
        self.sort_fields = !self.sort_fields;
        cx.notify();
    }

    fn toggle_guess(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.guess = !self.guess;
        if self.guess {
            window.focus(&self.pattern.read(cx).focus_handle(cx));
        }
        cx.notify();
    }

    fn refresh_lookup(&mut self, cx: &mut Context<Self>) {
        let online = providers::metadata_online();
        if online == self.lookup_online {
            return;
        }

        self.lookup_online = online;
        self.lookup = rox_services::enrichment::metadata_available();
        let lookup = self.lookup;
        if let Some(grid) = &self.grid {
            grid.update(cx, |table, cx| {
                table.delegate_mut().lookup = lookup;
                cx.notify();
            });
        }
    }

    fn look_up(&mut self, track: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.tracks.get(track) else {
            return;
        };
        let key = TrackKey {
            source: local(),
            path: row.path.clone(),
            sub: row.sub,
        };
        let library = self.library.clone();
        let now_art = self.now_art.clone();
        let weak = cx.entity().downgrade();
        let handle = window.window_handle();
        crate::tags::matcher::open_fill(library, now_art, key, track, weak, handle, cx);
    }

    pub fn fill_fields(
        &mut self,
        track: usize,
        values: &[(Field, String)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let to_cells = self.cells.is_some() && (self.table || self.tracks.len() > 1);
        for (field, value) in values {
            let Some(i) = FIELDS.iter().position(|(f, _, _)| f == field) else {
                continue;
            };
            let value = value.clone();
            match to_cells {
                true => {
                    let Some(cell) = self
                        .cells
                        .as_ref()
                        .and_then(|cells| cells.get(track))
                        .map(|row| row[i].clone())
                    else {
                        continue;
                    };
                    cell.update(cx, |cell, cx| cell.set_value(value, window, cx));
                }
                false => self.inputs[i].update(cx, |input, cx| input.set_value(value, window, cx)),
            }
        }
        if fills_sort_field(values) {
            self.sort_fields = true;
        }
        if to_cells {
            for label in sort_columns_to_show(values, &self.shown) {
                self.toggle_column(label.into(), cx);
            }
        }
        cx.notify();
    }
}

struct CellGrid {
    columns: Vec<Column>,
    cells: Vec<Vec<Entity<InputState>>>,
    tags: Vec<TagColumn>,
    tag_cells: Vec<Vec<TagCell>>,
    names: Vec<Entity<InputState>>,
    order: Vec<usize>,
    editor: WeakEntity<TagEditor>,
    lookup: bool,
}

fn grid_columns(
    saved: &[f32],
    tag_widths: &BTreeMap<String, f32>,
    tags: &[TagColumn],
    hidden: &HashSet<String>,
    shown: &HashSet<String>,
) -> Vec<Column> {
    let defaults = default_widths();
    let placed = placed_widths(saved);
    let saved: &[f32] = placed.as_deref().unwrap_or(&[]);
    let width = |i: usize| {
        saved
            .get(i)
            .copied()
            .filter(|w| *w >= 24.)
            .unwrap_or(defaults[i])
    };
    let fixed = column_keys().enumerate().map(|(i, key)| {
        Column::new(key, field_title(key))
            .width(px(width(i)))
            .sortable()
    });
    let tags = tags.iter().map(|tag| {
        let width = tag_widths
            .get(&tag.key)
            .copied()
            .filter(|w| *w >= 24.)
            .unwrap_or(TAG_WIDTH);
        Column::new(format!("{TAG_PREFIX}{}", tag.key), tag.name.clone())
            .width(px(width))
            .sortable()
    });
    let columns: Vec<Column> = fixed.chain(tags).collect();
    let picked: Vec<Column> = columns
        .iter()
        .filter(|column| column_shown(column.key.as_ref(), hidden, shown))
        .cloned()
        .collect();
    if picked.is_empty() {
        columns.into_iter().take(LEAD + FIELDS.len()).collect()
    } else {
        picked
    }
}

impl CellGrid {
    fn kind(&self, col_ix: usize) -> Option<ColumnKind> {
        column_kind(self.columns[col_ix].key.as_ref(), &self.tags)
    }

    fn shift_column(&mut self, from: usize, to: usize) {
        if from >= self.columns.len() || to >= self.columns.len() {
            return;
        }

        let column = self.columns.remove(from);
        self.columns.insert(to, column);
    }

    fn tab_stops(&self, stars: bool) -> Vec<ColumnKind> {
        (0..self.columns.len())
            .filter_map(|ix| self.kind(ix))
            .filter(|kind| match kind {
                ColumnKind::File => false,
                ColumnKind::Field(i) => !(stars && FIELDS[*i].0 == Field::Rating),
                ColumnKind::Tag(ix) => self.tags[*ix].text,
            })
            .collect()
    }

    fn cell(&self, kind: ColumnKind, track: usize) -> Option<Entity<InputState>> {
        match kind {
            ColumnKind::File => None,
            ColumnKind::Field(i) => Some(self.cells[track][i].clone()),
            ColumnKind::Tag(ix) => match &self.tag_cells[track][ix] {
                TagCell::Edit(cell) => Some(cell.clone()),
                TagCell::Fixed(_) => None,
            },
        }
    }

    fn file_cell(&self, track: usize) -> Div {
        let reveal = self.editor.clone();
        let look_up = self.editor.clone();
        div()
            .h_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.names[track])
                        .small()
                        .appearance(false)
                        .disabled(true),
                ),
            )
            .child(settings_ui::icon_button(
                icons::FOLDER,
                false,
                move |_, _, cx| {
                    if let Some(editor) = reveal.upgrade() {
                        let path = editor.read(cx).tracks[track].path.clone();
                        rox_core::desktop::reveal_path(cx, "tag editor: reveal file", &path);
                    }
                },
            ))
            .when(self.lookup, |d| {
                d.child(settings_ui::icon_button(
                    icons::DOWNLOAD,
                    false,
                    move |_, window, cx| {
                        look_up
                            .update(cx, |editor, cx| editor.look_up(track, window, cx))
                            .ok();
                    },
                ))
            })
    }
}

impl TableDelegate for CellGrid {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.order.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> &Column {
        &self.columns[col_ix]
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let editor = self.editor.clone();
        let tags: Vec<(SharedString, SharedString)> = self
            .tags
            .iter()
            .map(|tag| {
                (
                    SharedString::from(format!("{TAG_PREFIX}{}", tag.key)),
                    tag.name.clone(),
                )
            })
            .collect();

        let column = self.column(col_ix, cx);
        let name = match column.key.strip_prefix(TAG_PREFIX) {
            Some(_) => div().child(column.name.clone()),
            None => noted_title("tag-column-note", &column.key),
        };
        div()
            .size_full()
            .child(name)
            .context_menu(move |menu, window, cx| {
                let Some(editor) = editor.upgrade() else {
                    return menu;
                };

                // The groups the library's and the metadata panel's column menus open, then
                // the tags that are columns here by name alone.
                let choices = column_keys()
                    .map(|key| column_choice(key.into(), field_title(key)))
                    .collect();
                let menu = track_columns::group_submenus(menu, choices, &editor, window, cx);
                if tags.is_empty() {
                    return menu;
                }

                let tags = tags.clone();
                let submenu = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
                    panel::follow_panel(&editor, cx);
                    for (key, name) in &tags {
                        let choice = column_choice(key.clone(), name.clone());
                        let (is_on, toggle) = (choice.is_on, choice.toggle);
                        submenu = submenu.item(panel::check_row(
                            choice.label,
                            None,
                            move |editor: &TagEditor| is_on(editor),
                            move |editor, cx| toggle(editor, cx),
                            &editor,
                        ));
                    }
                    submenu
                });
                menu.separator().item(PopupMenuItem::submenu(
                    rox_i18n::t!("tags-editor-tag-columns"),
                    submenu,
                ))
            })
    }

    /// The table reorders its own headers and widths right after this, so both have to land the
    /// column in the same place.
    fn move_column(
        &mut self,
        col_ix: usize,
        to_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) {
        self.shift_column(col_ix, to_ix);
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        for (ix, column) in self.columns.iter_mut().enumerate() {
            column.sort = Some(if ix == col_ix {
                sort
            } else {
                ColumnSort::Default
            });
        }
        if matches!(sort, ColumnSort::Default) {
            self.order = (0..self.cells.len()).collect();
            return;
        }
        let kind = self.kind(col_ix);
        let numeric = matches!(kind, Some(ColumnKind::Field(i)) if matches!(
            FIELDS[i].0,
            Field::Year | Field::OriginalDate | Field::TrackNo | Field::DiscNo | Field::Rating
        ));
        let mut keyed: Vec<(usize, String)> = self
            .order
            .iter()
            .map(|&t| {
                let value = match kind {
                    Some(ColumnKind::Field(i)) => self.cells[t][i].read(cx).value().to_lowercase(),
                    Some(ColumnKind::Tag(ix)) => match &self.tag_cells[t][ix] {
                        TagCell::Edit(cell) => cell.read(cx).value().to_lowercase(),
                        TagCell::Fixed(size) => size.to_lowercase(),
                    },
                    Some(ColumnKind::File) | None => self.names[t].read(cx).value().to_lowercase(),
                };
                (t, value)
            })
            .collect();
        if numeric {
            keyed.sort_by_key(|(_, value)| leading_number(value));
        } else {
            keyed.sort_by(|a, b| a.1.cmp(&b.1));
        }
        if matches!(sort, ColumnSort::Descending) {
            keyed.reverse();
        }
        self.order = keyed.into_iter().map(|(t, _)| t).collect();
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let rows = self.order.len();
        let track = self.order[row_ix];
        let stars = rating_style() != RatingStyle::Numeric;
        let kind = self.kind(col_ix);
        match kind {
            Some(ColumnKind::File) => return self.file_cell(track).into_any_element(),
            None => return div().into_any_element(),
            Some(ColumnKind::Field(i)) if stars && FIELDS[i].0 == Field::Rating => {
                return div()
                    .h_full()
                    .flex()
                    .items_center()
                    .child(rating_field(&self.cells[track][i], cx))
                    .into_any_element();
            }
            Some(ColumnKind::Tag(ix)) => {
                if let TagCell::Fixed(size) = &self.tag_cells[track][ix] {
                    return div()
                        .h_full()
                        .flex()
                        .items_center()
                        .truncate()
                        .text_color(palette::text_muted())
                        .child(size.clone())
                        .into_any_element();
                }
            }
            _ => {}
        }
        let kind = kind.expect("the empty kinds returned above");
        let Some(cell) = self.cell(kind, track) else {
            return div().into_any_element();
        };

        let stops = self.tab_stops(stars);
        let total = rows * stops.len();
        let at = |pos: usize| {
            let (col, row) = (pos / rows, pos % rows);
            self.cell(stops[col], self.order[row])
                .unwrap_or_else(|| cell.clone())
                .read(cx)
                .focus_handle(cx)
        };
        let step = |from: usize, dir: i64| (from as i64 + dir).rem_euclid(total as i64) as usize;
        let pos = stops.iter().position(|stop| *stop == kind).unwrap_or(0) * rows + row_ix;
        let next = at(step(pos, 1));
        let prev = at(step(pos, -1));

        div()
            .key_context("TagField")
            .on_action({
                let cell = cell.clone();
                move |_: &FieldTab, window, cx| accept_then_focus(&cell, &next, window, cx)
            })
            .on_action({
                let cell = cell.clone();
                move |_: &FieldTabPrev, window, cx| accept_then_focus(&cell, &prev, window, cx)
            })
            .child(Input::new(&cell).small().appearance(false))
            .into_any_element()
    }
}

fn build_additional(
    reads: &[FileRead],
    shown: &HashSet<String>,
    window: &mut Window,
    cx: &mut Context<TagEditor>,
) -> AdditionalTags {
    let mut gathered: Vec<(String, Vec<UnknownValue>, Vec<usize>)> = Vec::new();
    let mut failed = 0;
    for (ix, read) in reads.iter().enumerate() {
        let FileRead::Read { unknown, .. } = read else {
            continue;
        };
        let Ok(rows) = unknown else {
            failed += 1;
            continue;
        };
        for (key, value) in rows {
            match gathered.iter_mut().find(|(k, _, _)| k == key) {
                Some((_, values, files)) => {
                    values.push(value.clone());
                    if files.last() != Some(&ix) {
                        files.push(ix);
                    }
                }
                None => gathered.push((key.clone(), vec![value.clone()], vec![ix])),
            }
        }
    }

    let pinned = pinned_tags(shown, |key| gathered.iter().any(|(k, _, _)| k == key));
    gathered.extend(pinned.into_iter().map(|key| (key, Vec::new(), Vec::new())));
    gathered.sort_by(|a, b| b.2.len().cmp(&a.2.len()).then_with(|| a.0.cmp(&b.0)));
    let rows = gathered
        .into_iter()
        .map(|(key, values, files)| {
            let agreed = values.windows(2).all(|pair| pair[0] == pair[1]);
            let label: SharedString = one_line(&key).into();
            let files = files.len();
            if values.iter().any(|v| matches!(v, UnknownValue::Binary(_))) {
                let size = if agreed {
                    one_line(&values[0].display())
                } else {
                    rox_i18n::t!("tags-editor-multiple-values").to_string()
                };
                return AdditionalRow {
                    key,
                    label,
                    key_input: None,
                    initial: SharedString::default(),
                    input: None,
                    binary: Some(size.into()),
                    files,
                    removed: false,
                    mixed: false,
                };
            }
            let (value, placeholder) = if agreed {
                let value = values.first().map(UnknownValue::display);
                (value.unwrap_or_default(), SharedString::default())
            } else {
                (String::new(), rox_i18n::t!("tags-editor-multiple-values"))
            };
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(value)
            });
            let initial = input.read(cx).value().clone();
            AdditionalRow {
                key,
                label,
                key_input: None,
                initial,
                input: Some(input),
                binary: None,
                files,
                removed: false,
                mixed: !agreed,
            }
        })
        .collect::<Vec<_>>();
    AdditionalTags {
        columns: rows.len(),
        rows,
        failed,
        files: reads.len(),
    }
}

fn one_line(value: &str) -> String {
    const LIMIT: usize = 240;
    let flat: String = value
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= LIMIT {
        return flat;
    }
    let cut: String = flat.chars().take(LIMIT).collect();
    format!("{cut}...")
}

fn leading_number(value: &str) -> u32 {
    let digits: String = value
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().unwrap_or(0)
}

impl unsaved::Draft for TagEditor {
    fn unsaved(&self, cx: &App) -> bool {
        !self.saving && !self.saved && !self.edits(cx).is_empty()
    }

    fn leaving(&mut self) -> &mut Leaving {
        &mut self.leaving
    }

    fn save_and_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save(window, cx);
    }

    fn before_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.persist_frame(window, cx);
    }
}

impl Render for TagEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refresh_lookup(cx);
        let page: gpui::AnyElement = if self.table {
            div()
                .size_full()
                .flex()
                .flex_col()
                .p(tokens::SPACE_MD)
                .child(self.tags_section(cx).flex_1().min_h_0())
                .children(
                    self.additional_section(cx)
                        .map(|section| section.flex_none().mt(SECTION_GAP)),
                )
                .into_any_element()
        } else {
            div()
                .id("tag-editor-page")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .p(tokens::SPACE_MD)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(SECTION_GAP)
                        .child(self.tags_section(cx))
                        .children(self.additional_section(cx)),
                )
                .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .children(self.backdrop.layer(&self.now_art, window, cx))
            .child(
                div().flex_1().min_h_0().flex().flex_row().child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .relative()
                        .bg(palette::bg_elevated())
                        .child(page)
                        .when(!self.table, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .child(Scrollbar::vertical(&self.scroll)),
                            )
                        }),
                ),
            )
            .child(self.footer(cx))
            .children(unsaved::prompt(self, window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CellGrid, ColumnKind, FIELDS, LABEL_MIN_W, LEAD, OPT_IN_COLUMNS, TagColumn, TagIntent,
        baseline_value, can_be_column, change_for, column_keys, column_kind, column_rank,
        column_shown, column_slot, default_widths, field_owning, file_tag_key, fills_sort_field,
        first_form_input, fold_cell, fold_tag_intents, form_fields, grid_columns, in_saved_order,
        label_column_w, opt_in_column, pinned_tags, placed_widths, remember_tag, shared_value,
        sheet_composer, sort_columns_to_show, sort_field, tag_change_for, tag_key_of, title_case,
    };
    use super::{ColumnGroup, TEXT_LABELS, TextTag, column_group, respell_tags};
    use super::{armed_fields, in_form, on_rail};
    use rox_library::writer::{Field, UnknownValue};
    use std::collections::{BTreeMap, HashSet};

    fn baseline(pairs: &[(Field, &str)]) -> Vec<(Field, String)> {
        pairs
            .iter()
            .map(|(field, value)| (field.clone(), (*value).to_string()))
            .collect()
    }

    fn tags(pairs: &[(&str, &str)]) -> Vec<(String, UnknownValue)> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), UnknownValue::Text((*value).to_string())))
            .collect()
    }

    fn tag_columns(keys: &[&str]) -> Vec<TagColumn> {
        keys.iter()
            .map(|key| TagColumn {
                key: (*key).to_string(),
                name: (*key).to_string().into(),
                text: true,
            })
            .collect()
    }

    fn set(keys: &[&str]) -> HashSet<String> {
        keys.iter().map(|key| (*key).to_string()).collect()
    }

    #[test]
    fn sort_fields_follow_their_base_field() {
        let pairs: Vec<(&Field, &Field)> = FIELDS
            .windows(2)
            .filter(|w| {
                matches!(
                    w[1].0,
                    Field::TitleSort
                        | Field::ArtistSort
                        | Field::AlbumArtistSort
                        | Field::AlbumSort
                )
            })
            .map(|w| (&w[0].0, &w[1].0))
            .collect();
        assert!(pairs.len() == 4);
        for (base, sort) in pairs {
            let expected = match sort {
                Field::TitleSort => Field::Title,
                Field::ArtistSort => Field::Artist,
                Field::AlbumArtistSort => Field::AlbumArtist,
                _ => Field::Album,
            };
            assert!(base == &expected);
        }
        let per_track = |field: &Field| FIELDS.iter().find(|(f, _, _)| f == field).unwrap().2;
        assert!(per_track(&Field::TitleSort));
        assert!(!per_track(&Field::ArtistSort));
        assert!(!per_track(&Field::AlbumArtistSort));
        assert!(!per_track(&Field::AlbumSort));
    }

    #[test]
    fn a_half_tagged_batch_reads_mixed_and_arms_both_files() {
        let tagged = baseline(&[
            (Field::Artist, "米津玄師"),
            (Field::ArtistSort, "Yonezu, Kenshi"),
        ]);
        let untagged = baseline(&[(Field::Artist, "米津玄師")]);
        let baselines = vec![tagged.clone(), untagged.clone()];

        let (value, mixed) = shared_value(&Field::ArtistSort, &baselines);
        assert!(mixed);
        assert!(value.is_empty());
        let (value, mixed) = shared_value(&Field::Artist, &baselines);
        assert!(!mixed);
        assert!(value == "米津玄師");

        let armed = "Yonezu Kenshi".to_string();
        for base in [&tagged, &untagged] {
            let change = change_for(&Field::ArtistSort, armed.clone(), base)
                .expect("an armed field writes to every file it doesn't already match");
            assert!(change.field == Field::ArtistSort);
            assert!(change.value.as_deref() == Some("Yonezu Kenshi"));
        }
    }

    #[test]
    fn an_untouched_sort_field_writes_nothing() {
        let tagged = baseline(&[(Field::AlbumSort, "Lemon")]);
        let untagged = baseline(&[(Field::Album, "レモン")]);

        assert!(change_for(&Field::AlbumSort, "Lemon".into(), &tagged).is_none());
        assert!(change_for(&Field::AlbumSort, String::new(), &untagged).is_none());
        assert!(baseline_value(&untagged, &Field::AlbumSort).is_empty());

        let cleared = change_for(&Field::AlbumSort, String::new(), &tagged)
            .expect("emptying a carried tag drops it");
        assert!(cleared.value.is_none());
    }

    #[test]
    fn a_column_resolves_to_one_kind() {
        let tags = tag_columns(&["MOOD", "ISRC"]);
        assert!(column_kind("file", &tags) == Some(ColumnKind::File));
        assert!(column_kind("album artist", &tags) == Some(ColumnKind::Field(4)));
        assert!(column_kind("tag:MOOD", &tags) == Some(ColumnKind::Tag(0)));
        assert!(column_kind("tag:ISRC", &tags) == Some(ColumnKind::Tag(1)));
        assert!(column_kind("tag:GONE", &tags).is_none());
        assert!(column_kind("nonsense", &tags).is_none());
        let shadow = tag_columns(&["album"]);
        assert!(column_kind("tag:album", &shadow) == Some(ColumnKind::Tag(0)));
        assert!(column_kind("album", &shadow) == Some(ColumnKind::Field(6)));
    }

    #[test]
    fn tag_columns_rank_after_the_fields() {
        let tags = tag_columns(&["MOOD", "ISRC"]);
        assert!(column_rank("file", &tags) == Some(0));
        assert!(column_rank("title", &tags) == Some(LEAD));
        assert!(column_rank("tag:MOOD", &tags) == Some(LEAD + FIELDS.len()));
        assert!(column_rank("tag:ISRC", &tags) == Some(LEAD + FIELDS.len() + 1));
    }

    fn grid_of(columns: Vec<super::Column>, tags: Vec<TagColumn>) -> CellGrid {
        CellGrid {
            columns,
            cells: Vec::new(),
            tags,
            tag_cells: Vec::new(),
            names: Vec::new(),
            order: Vec::new(),
            editor: gpui::WeakEntity::new_invalid(),
            lookup: false,
        }
    }

    fn keys(columns: &[super::Column]) -> Vec<String> {
        columns.iter().map(|c| c.key.to_string()).collect()
    }

    #[test]
    fn a_moved_column_takes_its_cells_and_its_width_along() {
        let tags = tag_columns(&["MOOD"]);
        let columns = grid_columns(&[], &BTreeMap::new(), &tags, &set(&[]), &set(&["tag:MOOD"]));
        let mut grid = grid_of(columns, tags);
        let before: Vec<(String, gpui::Pixels, Option<ColumnKind>)> = (0..grid.columns.len())
            .map(|ix| {
                let column = &grid.columns[ix];
                (column.key.to_string(), column.width, grid.kind(ix))
            })
            .collect();
        let last = grid.columns.len() - 1;
        let year = grid.columns.iter().position(|c| c.key.as_ref() == "year");

        grid.shift_column(year.unwrap(), 0);
        grid.shift_column(last, 1);
        assert_eq!(
            keys(&grid.columns)[..4],
            ["year", "tag:MOOD", "file", "title"]
        );

        for (ix, column) in grid.columns.iter().enumerate() {
            let was = before
                .iter()
                .find(|(key, _, _)| *key == column.key.as_ref());
            let (_, width, kind) = was.expect("no column is lost");
            assert!(
                column.width == *width && grid.kind(ix) == *kind,
                "{}",
                column.key
            );
        }

        // Tab walks the columns as they stand, and the first stop is the leftmost cell.
        let stops = grid.tab_stops(true);
        assert!(
            stops[..3]
                == [
                    ColumnKind::Field(9),
                    ColumnKind::Tag(0),
                    ColumnKind::Field(0)
                ]
        );

        let order = keys(&grid.columns);
        grid.shift_column(0, last + 1);
        assert_eq!(
            keys(&grid.columns),
            order,
            "a place past the end moves nothing"
        );
    }

    #[test]
    fn a_saved_order_comes_back() {
        let tags = tag_columns(&["MOOD", "ISRC"]);
        let shown = set(&["tag:MOOD", "tag:ISRC"]);
        let fresh = || grid_columns(&[], &BTreeMap::new(), &tags, &set(&[]), &shown);

        let mut grid = grid_of(fresh(), tags.clone());
        grid.shift_column(4, 0);
        grid.shift_column(grid.columns.len() - 1, 2);
        let dragged = keys(&grid.columns);
        assert!(dragged != keys(&fresh()));

        let restored = in_saved_order(fresh(), &dragged, &tags);
        assert_eq!(keys(&restored), dragged);

        // A saved state with no order in it opens the columns as they rank.
        let restored = in_saved_order(fresh(), &[], &tags);
        assert_eq!(keys(&restored), keys(&fresh()));
    }

    #[test]
    fn a_saved_order_holds_through_other_files_tags() {
        let order: Vec<String> = ["tag:Mood", "tag:GONE", "title", "file"]
            .map(str::to_owned)
            .into();
        let tags = tag_columns(&["ISRC", "MOOD"]);
        let shown = set(&["tag:MOOD", "tag:ISRC"]);
        let hidden: HashSet<String> = column_keys()
            .filter(|key| !["title", "file"].contains(key))
            .map(str::to_owned)
            .collect();
        let columns = grid_columns(&[], &BTreeMap::new(), &tags, &hidden, &shown);

        // The unnamed ISRC goes after the title, the nearest column that ranks before it.
        let restored = in_saved_order(columns, &order, &tags);
        assert_eq!(keys(&restored), ["tag:MOOD", "title", "tag:ISRC", "file"]);
    }

    #[test]
    fn a_column_switched_on_goes_after_the_one_it_follows() {
        let tags = tag_columns(&["MOOD"]);
        let mut grid = grid_of(
            grid_columns(&[], &BTreeMap::new(), &tags, &set(&[]), &set(&[])),
            tags,
        );
        let at = |grid: &CellGrid, key: &str| column_slot(&grid.columns, key, &grid.tags);
        let of =
            |grid: &CellGrid, key: &str| grid.columns.iter().position(|c| c.key.as_ref() == key);
        assert_eq!(at(&grid, "album sort"), of(&grid, "genre"));
        assert_eq!(at(&grid, "tag:MOOD"), Some(grid.columns.len()));

        grid.shift_column(of(&grid, "album").unwrap(), 0);
        assert_eq!(at(&grid, "album sort"), Some(1));

        assert_eq!(at(&grid, "file"), Some(0), "nothing ranks before the file");
        assert_eq!(at(&grid, "tag:GONE"), None);
    }

    #[test]
    fn sort_and_tag_columns_start_off() {
        let (hidden, shown) = (set(&[]), set(&[]));
        for (_, label, _) in FIELDS.iter() {
            let asked = OPT_IN_COLUMNS.contains(label) || super::TEXT_LABELS.contains(label);
            assert!(column_shown(label, &hidden, &shown) != asked, "{label}");
        }
        assert!(column_shown("file", &hidden, &shown));
        assert!(!column_shown("tag:MOOD", &hidden, &shown));

        let shown = set(&["album sort", "tag:MOOD"]);
        let hidden = set(&["genre"]);
        assert!(column_shown("album sort", &hidden, &shown));
        assert!(column_shown("tag:MOOD", &hidden, &shown));
        assert!(!column_shown("title sort", &hidden, &shown));
        assert!(!column_shown("genre", &hidden, &shown));
    }

    /// The form's fields and the rail's, for one track whose shared values are `filled`.
    fn form_and_rail(filled: &[gpui::SharedString], added: &[usize]) -> (Vec<usize>, Vec<usize>) {
        let mixed = vec![false; FIELDS.len()];
        form_fields(false)
            .into_iter()
            .partition(|&i| in_form(i, filled, &mixed, "", added.contains(&i)))
    }

    fn text_ix(tag: rox_library::text_tags::TextTag) -> usize {
        FIELDS
            .iter()
            .position(|(field, _, _)| *field == rox_library::writer::Field::Text(tag))
            .unwrap()
    }

    #[test]
    fn a_track_with_none_of_the_text_tags_has_all_but_grouping_on_the_rail() {
        use rox_library::text_tags::TextTag;

        let filled = vec![gpui::SharedString::default(); FIELDS.len()];
        let (form, rail) = form_and_rail(&filled, &[]);

        let rail_tags: Vec<usize> = TextTag::SHOWN
            .into_iter()
            .filter(|&tag| tag != TextTag::Grouping)
            .map(text_ix)
            .collect();
        assert_eq!(rail, rail_tags, "in the form's own order");
        assert!(form.contains(&text_ix(TextTag::Grouping)));
        assert!(form.iter().all(|&i| !on_rail(i)));
        assert!(
            form.iter()
                .any(|&i| FIELDS[i].0 == rox_library::writer::Field::OriginalDate),
            "the fields from before the rail always show"
        );
    }

    #[test]
    fn a_track_with_some_shows_those_and_an_added_one() {
        use rox_library::text_tags::TextTag;

        let mut filled = vec![gpui::SharedString::default(); FIELDS.len()];
        filled[text_ix(TextTag::Label)] = "Polar".into();
        filled[text_ix(TextTag::Conductor)] = "Ola Lund".into();

        let (form, rail) = form_and_rail(&filled, &[text_ix(TextTag::Work)]);
        for tag in [TextTag::Label, TextTag::Conductor, TextTag::Work] {
            assert!(form.contains(&text_ix(tag)), "{tag:?} is in the form");
        }
        assert_eq!(rail.len(), TextTag::SHOWN.len() - 4);
    }

    #[test]
    fn a_track_with_all_of_them_has_no_rail() {
        use rox_library::text_tags::TextTag;

        let mut filled = vec![gpui::SharedString::default(); FIELDS.len()];
        for tag in TextTag::SHOWN {
            filled[text_ix(tag)] = "x".into();
        }

        assert!(form_and_rail(&filled, &[]).1.is_empty());
    }

    #[test]
    fn a_mixed_or_filled_in_field_is_in_the_form() {
        use rox_library::text_tags::TextTag;

        let i = text_ix(TextTag::Media);
        let filled = vec![gpui::SharedString::default(); FIELDS.len()];
        let mut mixed = vec![false; FIELDS.len()];

        assert!(!in_form(i, &filled, &mixed, "", false));
        assert!(
            in_form(i, &filled, &mixed, "CD", false),
            "a lookup filled it"
        );

        mixed[i] = true;
        assert!(
            in_form(i, &filled, &mixed, "", false),
            "one of the tracks has it"
        );
    }

    #[test]
    fn an_added_field_left_empty_saves_nothing_and_a_cleared_one_removes() {
        use rox_library::text_tags::TextTag;

        let mut filled = vec![gpui::SharedString::default(); FIELDS.len()];
        let mut values = vec![String::new(); FIELDS.len()];
        let cleared = vec![false; FIELDS.len()];
        assert!(armed_fields(&values, &filled, &cleared, true).is_empty());

        let label = text_ix(TextTag::Label);
        filled[label] = "Polar".into();
        assert_eq!(
            armed_fields(&values, &filled, &cleared, true),
            [(label, String::new())],
            "emptying a field with a value writes the removal"
        );

        values[label] = "Polar".into();
        let work = text_ix(TextTag::Work);
        values[work] = "Suite".into();
        assert_eq!(
            armed_fields(&values, &filled, &cleared, true),
            [(work, "Suite".to_string())]
        );
    }

    #[test]
    fn each_shown_text_tag_is_an_opt_in_editor_column_with_its_keys() {
        use rox_library::text_tags::TextTag;

        for tag in TextTag::SHOWN {
            let (_, label, per_track) = FIELDS
                .iter()
                .find(|(field, _, _)| *field == Field::Text(tag))
                .unwrap_or_else(|| panic!("{tag:?} has a row"));
            assert!(!per_track);
            assert!(opt_in_column(label), "{tag:?} shows only when asked for");
            assert!(field_owning(label) == Some(*label));
            assert!(tag_key_of(label).is_none(), "{label} isn't a custom tag");
        }

        assert!(field_owning("TPUB") == Some("label"));
        assert!(field_owning("GRP1") == Some("grouping"));
        assert!(field_owning("MusicBrainz Album Type") == Some("release type"));
    }

    #[test]
    fn widths_from_before_the_text_tags_keep_their_slots() {
        let defaults = default_widths();
        let old: Vec<f32> = column_keys()
            .filter(|key| !super::TEXT_LABELS.contains(key))
            .enumerate()
            .map(|(i, _)| 100. + i as f32)
            .collect();

        let placed = placed_widths(&old).expect("a layout from before the text tags");
        let mut taken = old.iter();
        for (i, key) in column_keys().enumerate() {
            match super::TEXT_LABELS.contains(&key) {
                true => assert!(placed[i] == defaults[i], "{key}"),
                false => assert!(placed[i] == *taken.next().unwrap(), "{key}"),
            }
        }
    }

    #[test]
    fn widths_from_before_the_sort_columns_are_placed() {
        let defaults = default_widths();
        let added = |key: &str| {
            sort_field(key)
                || key == "composer"
                || key == "original date"
                || super::TEXT_LABELS.contains(&key)
        };
        let old: Vec<f32> = column_keys()
            .filter(|key| !added(key))
            .enumerate()
            .map(|(i, _)| 100. + i as f32)
            .collect();
        assert!(old.len() + OPT_IN_COLUMNS.len() + 2 + super::TEXT_LABELS.len() == defaults.len());

        let placed = placed_widths(&old).expect("the old layout is one this build knows");
        assert!(placed.len() == defaults.len());
        let mut taken = old.iter();
        for (i, key) in column_keys().enumerate() {
            if added(key) {
                assert!(placed[i] == defaults[i], "{key}");
            } else {
                assert!(
                    placed[i] == *taken.next().expect("one old slot per kept column"),
                    "{key}"
                );
            }
        }
        assert!(placed_widths(&defaults).as_deref() == Some(defaults.as_slice()));
        assert!(placed_widths(&[]).is_none());
        assert!(placed_widths(&old[..old.len() - 1]).is_none());

        let shown = set(&["title sort"]);
        let hidden = set(&[]);
        let columns = grid_columns(&old, &BTreeMap::new(), &[], &hidden, &shown);
        let width = |key: &str| -> f32 {
            columns
                .iter()
                .find(|column| column.key.as_ref() == key)
                .map(|column| column.width.into())
                .expect("the column is shown")
        };
        assert!(width("file") == old[0]);
        assert!(width("title") == old[1]);
        assert!(width("title sort") == defaults[2]);
        assert!(width("artist") == old[2]);
    }

    #[test]
    fn widths_from_before_the_composer_column_keep_their_slots() {
        let defaults = default_widths();
        for (before, missing) in [
            ("original date", &["original date"][..]),
            ("composer", &["original date", "composer"][..]),
        ] {
            // The text tags came after both, so neither build had them.
            let missing = |key: &str| missing.contains(&key) || super::TEXT_LABELS.contains(&key);
            let old: Vec<f32> = column_keys()
                .filter(|key| !missing(key))
                .enumerate()
                .map(|(i, _)| 100. + i as f32)
                .collect();

            let placed = placed_widths(&old)
                .unwrap_or_else(|| panic!("a layout from the build before {before}"));
            let mut taken = old.iter();
            for (i, key) in column_keys().enumerate() {
                match missing(key) {
                    true => assert!(placed[i] == defaults[i], "{key}"),
                    false => assert!(placed[i] == *taken.next().unwrap(), "{key}"),
                }
            }
            assert!(taken.next().is_none());
        }
    }

    #[test]
    fn composer_mixes_clears_and_edits_like_any_field() {
        let one = baseline(&[(Field::Title, "A"), (Field::Composer, "Bach")]);
        let two = baseline(&[(Field::Title, "B"), (Field::Composer, "Telemann")]);
        let same = baseline(&[(Field::Title, "C"), (Field::Composer, "Bach")]);

        let (value, mixed) = shared_value(&Field::Composer, &[one.clone(), two]);
        assert!(mixed && value.is_empty());
        let (value, mixed) = shared_value(&Field::Composer, &[one.clone(), same]);
        assert!(!mixed && value.as_ref() == "Bach");

        assert!(change_for(&Field::Composer, "Bach".into(), &one).is_none());
        let cleared = change_for(&Field::Composer, String::new(), &one).unwrap();
        assert!(cleared.field == Field::Composer && cleared.value.is_none());
        let edited = change_for(&Field::Composer, "Hildegard".into(), &one).unwrap();
        assert!(edited.value.as_deref() == Some("Hildegard"));

        assert!(tag_key_of("Composer").is_none(), "the field owns its key");
        assert!(tag_key_of("SONGWRITER").as_deref() == Some("SONGWRITER"));
    }

    #[test]
    fn a_songwriter_row_writes_a_cue_tracks_composer_and_a_files_own_tag() {
        let row = |key: &str| rox_library::writer::Change {
            field: Field::Unknown(key.to_string()),
            value: Some("Writer".into()),
        };

        assert!(sheet_composer(row("songwriter"), 2).field == Field::Composer);
        assert!(sheet_composer(row("COMPOSER"), 2).field == Field::Composer);
        assert!(sheet_composer(row("MOOD"), 2).field == Field::Unknown("MOOD".into()));
        assert!(
            sheet_composer(row("SONGWRITER"), 0).field == Field::Unknown("SONGWRITER".into()),
            "a tagged file keeps its custom tag"
        );
    }

    #[test]
    fn a_cue_track_reads_one_composer_and_no_extra_rows() {
        let tmp = tempfile::tempdir().unwrap();
        let image = tmp.path().join("album.wav");
        std::fs::write(&image, b"not really audio").unwrap();
        let sheet = [
            "TITLE \"Album\"",
            "SONGWRITER \"Sheet Writer\"",
            "FILE \"album.wav\" WAVE",
            "  TRACK 01 AUDIO",
            "    INDEX 01 00:00:00",
            "  TRACK 02 AUDIO",
            "    SONGWRITER \"Track Writer\"",
            "    INDEX 01 00:00:10",
        ];
        std::fs::write(tmp.path().join("album.cue"), sheet.join("\n") + "\n").unwrap();

        for (sub, expected) in [(1, "Sheet Writer"), (2, "Track Writer")] {
            let super::FileRead::Read { fields, unknown } = super::cue_read(&image, sub) else {
                panic!("a cue track always reads");
            };
            let fields = fields.unwrap();
            let composers: Vec<&str> = fields
                .iter()
                .filter(|(field, _)| *field == Field::Composer)
                .map(|(_, value)| value.as_str())
                .collect();
            assert!(composers == [expected], "{composers:?}");
            assert!(unknown.unwrap().is_empty());
        }
    }

    #[test]
    fn tag_widths_are_kept_by_key_not_by_slot() {
        let saved = default_widths();
        let mut widths = BTreeMap::new();
        widths.insert("MOOD".to_string(), 300.);
        let shown = set(&["tag:MOOD", "tag:ISRC"]);
        let hidden = set(&[]);

        let both = grid_columns(
            &saved,
            &widths,
            &tag_columns(&["MOOD", "ISRC"]),
            &hidden,
            &shown,
        );
        let width = |columns: &[super::Column], key: &str| -> f32 {
            columns
                .iter()
                .find(|column| column.key.as_ref() == key)
                .map(|column| column.width.into())
                .expect("the column is shown")
        };
        assert!(width(&both, "tag:MOOD") == 300.);
        assert!(width(&both, "tag:ISRC") == super::TAG_WIDTH);
        let one = grid_columns(&saved, &widths, &tag_columns(&["ISRC"]), &hidden, &shown);
        assert!(one.iter().all(|column| column.key.as_ref() != "tag:MOOD"));
        assert!(width(&one, "tag:ISRC") == super::TAG_WIDTH);
        for columns in [&both, &one] {
            assert!(width(columns, "file") == saved[0]);
            assert!(width(columns, "title") == saved[LEAD]);
        }
    }

    #[test]
    fn a_column_goes_under_the_group_the_other_choosers_give_it() {
        assert_eq!(column_group("title"), ColumnGroup::Basics);
        assert_eq!(column_group("file"), ColumnGroup::Basics);
        assert_eq!(column_group("album artist sort"), ColumnGroup::SortNames);
        assert_eq!(column_group("original date"), ColumnGroup::Release);
        assert_eq!(column_group("composer"), ColumnGroup::Classical);

        // Every text tag's column sits where the tag does everywhere else.
        for (tag, label) in TextTag::SHOWN.into_iter().zip(TEXT_LABELS.iter()) {
            assert_eq!(column_group(label), ColumnGroup::of_text(tag), "{label}");
        }
    }

    #[test]
    fn a_named_row_becomes_a_column_unless_its_name_is_taken() {
        let keys = vec![
            Some("ISRC".to_string()),
            Some("MOOD".to_string()),
            None,
            Some("ISRC".to_string()),
        ];

        assert!(can_be_column("MOOD", 1, &keys));
        assert!(!can_be_column("ISRC", 3, &keys), "a row already holds it");
        assert!(!can_be_column("DATE", 1, &keys), "the year field owns it");
    }

    #[test]
    fn a_shown_tag_no_file_carries_is_still_a_column() {
        let shown = set(&["tag:MOOD", "tag:ISRC", "album sort"]);
        let pinned = pinned_tags(&shown, |key| key == "ISRC");
        assert!(pinned == ["MOOD"]);

        let tags = tag_columns(&["ISRC", "MOOD"]);
        let columns = grid_columns(&[], &BTreeMap::new(), &tags, &set(&[]), &shown);
        assert!(columns.iter().any(|c| c.key.as_ref() == "tag:MOOD"));

        let unasked = pinned_tags(&set(&["album sort"]), |_| false);
        assert!(unasked.is_empty());
    }

    #[test]
    fn a_shown_tag_matches_a_files_key_by_exact_case() {
        let pinned = pinned_tags(&set(&["tag:Mood"]), |key| key == "MOOD");
        assert!(pinned == ["Mood"]);
    }

    #[test]
    fn a_remembered_tag_takes_the_spelling_the_files_hold() {
        let mut shown = set(&["tag:Language", "tag:Mood", "tag:Context", "album sort"]);
        respell_tags(&mut shown, &["LANGUAGE", "Mood", "MOOD"]);

        // Mood is carried as spelled, and nothing carries Context.
        let expected = set(&["tag:LANGUAGE", "tag:Mood", "tag:Context", "album sort"]);
        assert!(shown == expected);
    }

    #[test]
    fn a_shown_tag_a_field_owns_waits_for_a_file_that_spells_it() {
        let shown = set(&["tag:DATE", "tag: MOOD ", "tag:"]);
        assert!(pinned_tags(&shown, |_| false).is_empty());
    }

    #[test]
    fn a_tag_added_by_name_is_remembered_until_its_empty_row_is_removed() {
        let mut shown = set(&[]);
        remember_tag(&mut shown, "MOOD", true, 3, true);
        assert!(shown.is_empty(), "a new row removed before the save");

        remember_tag(&mut shown, "MOOD", true, 3, false);
        assert!(shown == set(&["tag:MOOD"]));

        remember_tag(&mut shown, "ISRC", false, 2, false);
        assert!(
            shown == set(&["tag:MOOD"]),
            "a tag off a file isn't asked for"
        );

        remember_tag(&mut shown, "MOOD", false, 2, true);
        assert!(
            shown == set(&["tag:MOOD"]),
            "the files lose it, the column stays"
        );

        remember_tag(&mut shown, "MOOD", false, 0, true);
        assert!(shown.is_empty());
    }

    #[test]
    fn a_value_in_a_pinned_column_writes_to_its_track_only() {
        let bare = tags(&[]);
        assert!(tag_change_for("MOOD", &TagIntent::Set(String::new()), &bare).is_none());

        let change = tag_change_for("MOOD", &TagIntent::Set("calm".into()), &bare)
            .expect("a value on a file without the tag writes it");
        assert!(change.field == Field::Unknown("MOOD".to_string()));
        assert!(change.value.as_deref() == Some("calm"));
    }

    #[test]
    fn keys_a_field_owns_are_refused() {
        for key in [
            "TITLE",
            "title",
            "TIT2",
            "TRACKNUMBER",
            "AlbumArtist",
            "TSOP",
        ] {
            assert!(tag_key_of(key).is_none(), "{key}");
        }
        assert!(tag_key_of("  MOOD  ") == Some("MOOD".to_string()));
        assert!(tag_key_of("REPLAYGAIN_TRACK_GAIN").is_some());
        assert!(tag_key_of("").is_none());
        assert!(tag_key_of("   ").is_none());
    }

    #[test]
    fn a_file_spells_its_own_key() {
        for key in ["ALBUMARTISTSORT", "DATE", " MOOD "] {
            assert!(tag_key_of(key) != Some(key.to_string()), "{key}");
            assert!(file_tag_key(key) == Some(key.to_string()), "{key}");
        }
        assert!(file_tag_key("").is_none());

        let file = tags(&[(" MOOD ", "calm")]);
        let key = file_tag_key(" MOOD ").expect("a key off a file");
        let change = tag_change_for(&key, &TagIntent::Drop, &file).expect("the row removes");
        assert!(change.field == Field::Unknown(" MOOD ".to_string()));
        assert!(change.value.is_none());
        assert!(tag_change_for("MOOD", &TagIntent::Drop, &file).is_none());
    }

    #[test]
    fn an_authored_key_writes_once_per_file() {
        let files = [tags(&[("MOOD", "calm")]), tags(&[])];
        let key = tag_key_of("ISRC").expect("a key no field owns");
        let intent = TagIntent::Set("USRC17607839".to_string());
        for file in &files {
            let changes = fold_tag_intents(vec![(key.clone(), intent.clone())]);
            assert!(changes.len() == 1);
            let change = tag_change_for(&changes[0].0, &changes[0].1, file)
                .expect("a key the file doesn't spell that way is a change");
            assert!(change.field == Field::Unknown("ISRC".to_string()));
            assert!(change.value.as_deref() == Some("USRC17607839"));
        }
    }

    #[test]
    fn two_rows_on_one_key_fold_into_one() {
        let read = ("MOOD".to_string(), TagIntent::Keep);
        let authored = ("MOOD".to_string(), TagIntent::Set("restless".to_string()));
        let folded = fold_tag_intents(vec![read.clone(), authored.clone()]);
        assert!(folded == vec![("MOOD".to_string(), TagIntent::Set("restless".to_string()))]);

        let folded = fold_tag_intents(vec![authored, read]);
        assert!(folded.len() == 1);
        assert!(folded[0].1 == TagIntent::Set("restless".to_string()));

        let file = tags(&[("MOOD", "calm")]);
        let changes: Vec<_> = folded
            .iter()
            .filter_map(|(key, intent)| tag_change_for(key, intent, &file))
            .collect();
        assert!(changes.len() == 1);
    }

    #[test]
    fn an_untouched_tag_row_writes_nothing() {
        let carrier = tags(&[("MOOD", "calm")]);
        let bystander = tags(&[("ISRC", "USRC17607839")]);

        assert!(tag_change_for("MOOD", &TagIntent::Keep, &carrier).is_none());
        assert!(tag_change_for("MOOD", &TagIntent::Drop, &bystander).is_none());
        assert!(tag_change_for("MOOD", &TagIntent::Set("calm".into()), &carrier).is_none());
        assert!(tag_change_for("MOOD", &TagIntent::Set(String::new()), &bystander).is_none());

        let dropped = tag_change_for("MOOD", &TagIntent::Drop, &carrier)
            .expect("an armed removal drops the key from its carriers");
        assert!(dropped.value.is_none());
        let emptied = tag_change_for("MOOD", &TagIntent::Set(String::new()), &carrier)
            .expect("an emptied value drops the tag, like a field's");
        assert!(emptied.value.is_none());
    }

    #[test]
    fn a_drifted_form_folds_into_untouched_cells_only() {
        let folded = fold_cell("Lemon", "Lemon", "Lemon", Some("レモン"));
        assert!(folded == Some("レモン".into()));
        assert!(fold_cell("Kenshi", "Lemon", "Lemon", Some("レモン")).is_none());
        assert!(fold_cell("", "", "Lemon", None) == Some("Lemon".into()));

        assert!(fold_cell("レモン", "レモン", "Lemon", None) == Some("Lemon".into()));
    }

    #[test]
    fn every_field_label_reads_as_a_label() {
        for (_, label, _) in FIELDS.iter() {
            let cased = title_case(label);
            assert!(!cased.contains("  "), "{cased}");
            assert!(
                cased.split(' ').count() == label.split(' ').count(),
                "{cased}"
            );
            for word in cased.split(' ') {
                let first = word.chars().next().expect("a label has no empty words");
                assert!(!first.is_lowercase(), "{cased}");
            }
            assert!(cased.to_lowercase() == *label, "{cased}");
        }
        assert!(title_case("album artist sort") == "Album Artist Sort");
    }

    #[test]
    fn the_sort_toggle_folds_away_four_rows() {
        let all = form_fields(true);
        assert!(all == (0..FIELDS.len()).collect::<Vec<_>>());

        let folded = form_fields(false);
        let dropped: Vec<&str> = (0..FIELDS.len())
            .filter(|i| !folded.contains(i))
            .map(|i| FIELDS[i].1)
            .collect();
        assert!(dropped == OPT_IN_COLUMNS, "{dropped:?}");
        assert!(folded.iter().all(|i| !sort_field(FIELDS[*i].1)));
    }

    #[test]
    fn a_filled_sort_name_opens_the_rows() {
        let named = [
            (Field::Artist, "米津玄師".to_string()),
            (Field::ArtistSort, "Yonezu, Kenshi".to_string()),
        ];
        assert!(fills_sort_field(&named));

        let plain = [(Field::Artist, "米津玄師".to_string())];
        assert!(!fills_sort_field(&plain));
        let blank = [(Field::AlbumArtistSort, "   ".to_string())];
        assert!(!fills_sort_field(&blank));
    }

    #[test]
    fn a_filled_sort_name_opens_its_column() {
        let filled = [
            (Field::Artist, "米津玄師".to_string()),
            (Field::ArtistSort, "Yonezu, Kenshi".to_string()),
            (Field::AlbumSort, String::new()),
        ];
        assert!(sort_columns_to_show(&filled, &set(&[])) == vec!["artist sort"]);
        assert!(sort_columns_to_show(&filled, &set(&["artist sort"])).is_empty());
        let both = [
            (Field::TitleSort, "Lemon".to_string()),
            (Field::AlbumArtistSort, "Yonezu, Kenshi".to_string()),
        ];
        assert!(sort_columns_to_show(&both, &set(&[])) == vec!["title sort", "album artist sort"]);
        let plain = [(Field::Album, "レモン".to_string())];
        assert!(sort_columns_to_show(&plain, &set(&[])).is_empty());
    }

    #[test]
    fn the_label_column_fits_its_widest_label() {
        let widest = |rows: &[usize]| {
            rows.iter()
                .map(|i| title_case(FIELDS[*i].1).chars().count())
                .max()
                .unwrap_or(0)
        };
        for rows in [form_fields(true), form_fields(false)] {
            let w = label_column_w(&rows);
            assert!(w >= LABEL_MIN_W);
            assert!(w >= widest(&rows) as f32 * super::LABEL_CHAR_W);
        }
        assert!(label_column_w(&form_fields(true)) > label_column_w(&form_fields(false)));
        assert!(label_column_w(&[]) == LABEL_MIN_W);
    }

    #[test]
    fn the_form_focuses_a_field_it_draws() {
        assert_eq!(FIELDS[first_form_input(false, false)].0, Field::Artist);
        assert_eq!(FIELDS[first_form_input(true, false)].0, Field::Artist);
        assert_eq!(FIELDS[first_form_input(false, true)].0, Field::Title);
    }
}
