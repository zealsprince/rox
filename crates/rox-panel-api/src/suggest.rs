use std::collections::HashSet;
use std::rc::Rc;

use gpui::{App, Context, Entity, SharedString, Task, Window};
use gpui_component::input::{CompletionProvider, InputState, Rope, RopeExt as _};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionResponse, CompletionTextEdit, TextEdit,
};

use rox_library::extra_tags::CustomTag;
use rox_library::projection::{
    Projection, QUERY_FIELDS, QueryField, SymTable, counts_days, pinned,
};
use rox_library::writer::Field;
use rox_services::catalog::Library;

use crate::query::syntax::{empty_label, field_label};

const CAP: usize = 20;

/// The menu's own fallback lands mid-char on short and non-ascii labels and trips gpui's char
/// boundary assert.
fn matched_prefix_len(label: &str, typed: &str) -> usize {
    if typed.is_empty() {
        return 0;
    }
    let mut lower = String::new();
    for (i, c) in label.char_indices() {
        lower.extend(c.to_lowercase());
        if lower.len() >= typed.len() {
            return if lower.starts_with(typed) {
                i + c.len_utf8()
            } else {
                0
            };
        }
        if !typed.starts_with(&lower) {
            return 0;
        }
    }
    0
}

fn ranked<'a>(table: &'a SymTable, typed: &str) -> Vec<&'a String> {
    let mut prefixed = Vec::new();
    let mut contained = Vec::new();
    for (sym, (value, lower)) in table.strings.iter().zip(&table.lower).enumerate() {
        if value.is_empty() || table.is_joined(sym as u32) {
            continue;
        }
        if lower.starts_with(typed) {
            prefixed.push(value);
            if prefixed.len() >= CAP {
                break;
            }
        } else if contained.len() < CAP && lower.contains(typed) {
            contained.push(value);
        }
    }
    prefixed.extend(contained);
    prefixed.truncate(CAP);
    prefixed
}

fn ranked_values<'a>(
    values: Vec<&'a String>,
    lower: impl Fn(&str) -> String,
    typed: &str,
) -> Vec<&'a String> {
    let mut prefixed = Vec::new();
    let mut contained = Vec::new();
    for value in values {
        let folded = lower(value);
        if folded.starts_with(typed) {
            prefixed.push(value);
        } else if folded.contains(typed) {
            contained.push(value);
        }
    }
    prefixed.extend(contained);
    prefixed.truncate(CAP);
    prefixed
}

/// The folders, as their full paths, that `typed` is the start or a part of, each cut after the
/// name `typed` reaches into. A folder that only holds other folders is offered that way too,
/// and a separator at the end moves on to what's inside. `typed` is folded.
fn whole_folders(table: &SymTable, typed: &str) -> Vec<String> {
    let mut prefixed = Vec::new();
    let mut contained = Vec::new();
    let mut seen = HashSet::new();

    for (folder, lower) in table.strings.iter().zip(&table.lower) {
        let Some(at) = lower.find(typed) else {
            continue;
        };

        let separator = |c: char| c == '/' || (c == '\\' && !folder.starts_with('/'));
        // The slash a path starts with comes before its first name.
        let names = lower[..at + typed.len()]
            .matches(separator)
            .count()
            .max(folder.starts_with('/').into());
        let end = folder
            .match_indices(separator)
            .nth(names)
            .map_or(folder.len(), |(end, _)| end);
        let cut = &folder[..end];

        let whole = !cut.is_empty() && !cut.ends_with(separator);
        if !whole || rox_library::fold::fold(cut) == typed || !seen.insert(cut) {
            continue;
        }

        if at == 0 {
            prefixed.push(cut.to_string());
            if prefixed.len() >= CAP {
                break;
            }
        } else if contained.len() < CAP {
            contained.push(cut.to_string());
        }
    }

    prefixed.sort();
    contained.sort();
    prefixed.extend(contained);
    prefixed.truncate(CAP);
    prefixed
}

/// The values as items replacing `span`, in quotes where a query needs them.
fn value_items(
    values: Vec<String>,
    typed: &str,
    span: lsp_types::Range,
    in_query: bool,
) -> Vec<CompletionItem> {
    values
        .into_iter()
        .map(|value| {
            let new_text = if in_query && value.chars().any(char::is_whitespace) {
                format!("\"{value}\"")
            } else {
                value.clone()
            };

            CompletionItem {
                filter_text: Some(value[..matched_prefix_len(&value, typed)].to_string()),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                    range: span,
                    new_text,
                })),
                label: value,
                ..Default::default()
            }
        })
        .collect()
}

fn ranked_years(years: &[u16], typed: &str) -> Vec<String> {
    let mut prefixed = Vec::new();
    let mut contained = Vec::new();
    for &year in years {
        let value = year.to_string();
        if value.starts_with(typed) {
            prefixed.push(value);
            if prefixed.len() >= CAP {
                break;
            }
        } else if contained.len() < CAP && value.contains(typed) {
            contained.push(value);
        }
    }
    prefixed.extend(contained);
    prefixed.truncate(CAP);
    prefixed
}

pub fn provider(
    library: &Entity<Library>,
    field: &Field,
    cx: &App,
) -> Option<Rc<dyn CompletionProvider>> {
    if !matches!(
        field,
        Field::Artist | Field::AlbumArtist | Field::Album | Field::Genre
    ) {
        return None;
    }
    library.read(cx).projection()?;
    Some(Rc::new(FieldSuggestions {
        library: library.clone(),
        field: field.clone(),
    }))
}

/// Holds the catalog, never the projection: a kept `Arc<Projection>` stops a sync patching the
/// library in place.
struct FieldSuggestions {
    library: Entity<Library>,
    field: Field,
}

impl FieldSuggestions {
    fn table<'a>(&self, projection: &'a Projection) -> &'a SymTable {
        match self.field {
            Field::Artist => &projection.artists,
            Field::AlbumArtist => &projection.album_artists,
            Field::Album => &projection.albums,
            _ => projection.genre_terms(),
        }
    }
}

impl CompletionProvider for FieldSuggestions {
    fn completions(
        &self,
        text: &Rope,
        _offset: usize,
        _trigger: CompletionContext,
        _window: &mut Window,
        cx: &mut Context<InputState>,
    ) -> Task<anyhow::Result<CompletionResponse>> {
        let catalog = self.library.read(cx);
        let Some(projection) = catalog.projection() else {
            return Task::ready(Ok(CompletionResponse::Array(Vec::new())));
        };
        let full = text.to_string();

        let holds_list = matches!(
            self.field,
            Field::Genre | Field::Artist | Field::AlbumArtist
        );
        let seg_start = if holds_list {
            full.rfind(';').map_or(0, |i| {
                let seg = &full[i + 1..];
                i + 1 + (seg.len() - seg.trim_start().len())
            })
        } else {
            0
        };
        let typed = full[seg_start..].to_lowercase();

        if typed.is_empty() && seg_start == 0 {
            return Task::ready(Ok(CompletionResponse::Array(Vec::new())));
        }
        let span = lsp_types::Range::new(
            text.offset_to_position(seg_start),
            text.offset_to_position(text.len()),
        );
        let items = ranked(self.table(projection), &typed)
            .into_iter()
            .map(|value| CompletionItem {
                label: value.clone(),
                filter_text: Some(value[..matched_prefix_len(value, &typed)].to_string()),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                    range: span,
                    new_text: value.clone(),
                })),
                ..Default::default()
            })
            .collect();
        Task::ready(Ok(CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(
        &self,
        _offset: usize,
        _new_text: &str,
        _cx: &mut Context<InputState>,
    ) -> bool {
        true
    }
}

pub fn query_provider(library: &Entity<Library>, cx: &App) -> Option<Rc<dyn CompletionProvider>> {
    let projection = library.read(cx).projection()?;
    Some(Rc::new(QuerySuggestions {
        library: library.clone(),
        years: Years::of(projection),
    }))
}

/// Completes a box that holds one field's value and nothing else.
pub fn value_provider(
    library: &Entity<Library>,
    field: QueryField,
    cx: &App,
) -> Option<Rc<dyn CompletionProvider>> {
    if field.numeric() || matches!(field, QueryField::Title | QueryField::FileName) {
        return None;
    }

    let projection = library.read(cx).projection()?;
    Some(Rc::new(ValueSuggestions {
        library: library.clone(),
        field,
        years: Years::of(projection),
    }))
}

/// Completes a box that holds one folder's full path.
pub fn folder_provider(library: &Entity<Library>) -> Rc<dyn CompletionProvider> {
    Rc::new(FolderSuggestions {
        library: library.clone(),
    })
}

struct Years {
    released: Vec<u16>,
    original: Vec<u16>,
}

impl Years {
    fn of(projection: &Projection) -> Years {
        Years {
            released: projection.distinct_years(),
            original: projection.distinct_original_years(),
        }
    }
}

struct QuerySuggestions {
    library: Entity<Library>,
    years: Years,
}

struct FolderSuggestions {
    library: Entity<Library>,
}

struct ValueSuggestions {
    library: Entity<Library>,
    field: QueryField,
    years: Years,
}

/// The library's own values of `field` that `typed` could be the start or a part of.
fn field_values(
    projection: &Projection,
    years: &Years,
    field: QueryField,
    typed: &str,
) -> Vec<String> {
    if let Some(tag) = field.extra() {
        let mut values: Vec<String> = projection
            .extras()
            .get(tag)
            .map(|column| column.values().map(str::to_string).collect())
            .unwrap_or_default();
        values.sort_unstable();
        values.dedup();

        return ranked_values(values.iter().collect(), rox_library::fold::fold, typed)
            .into_iter()
            .cloned()
            .collect();
    }

    let table = match field {
        QueryField::Artist => &projection.artists,
        QueryField::AlbumArtist => &projection.album_artists,
        QueryField::Album => &projection.albums,
        QueryField::Genre => projection.genre_terms(),
        QueryField::Folder => &projection.folders,
        QueryField::Codec => &projection.codecs,
        QueryField::Comment => &projection.comments,
        QueryField::Composer => &projection.composers,
        QueryField::Text(tag) => projection.text_table(tag),

        QueryField::Source => {
            let names: Vec<String> = projection
                .browse_sources()
                .map(rox_library::cue::source_label)
                .collect();

            return ranked_values(names.iter().collect(), |name| name.to_lowercase(), typed)
                .into_iter()
                .cloned()
                .collect();
        }

        QueryField::Year => return ranked_years(&years.released, typed),

        QueryField::OriginalYear => return ranked_years(&years.original, typed),

        // A custom tag is an extra one, answered above.
        QueryField::Custom(_)
        | QueryField::TrackNo
        | QueryField::DiscNo
        | QueryField::Length
        | QueryField::Bitrate
        | QueryField::SampleRate
        | QueryField::BitDepth
        | QueryField::Bpm
        | QueryField::FileName
        | QueryField::Title
        | QueryField::Rating
        | QueryField::Plays
        | QueryField::LastPlayed
        | QueryField::Added
        | QueryField::Modified
        | QueryField::Intake
        | QueryField::Lyrics => return Vec::new(),
    };

    ranked(table, typed).into_iter().cloned().collect()
}

/// Tokens split on whitespace outside double quotes, same as the projection's parser.
fn token_at(text: &str, offset: usize) -> Option<(usize, usize)> {
    let mut start = None;
    let mut in_quotes = false;
    for (i, c) in text.char_indices() {
        match c {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if let Some(s) = start.take()
                    && (s..=i).contains(&offset)
                {
                    return Some((s, i));
                }
                continue;
            }
            _ => {}
        }
        start.get_or_insert(i);
    }
    let s = start?;
    (s <= offset).then_some((s, text.len()))
}

fn field_term(raw: &str) -> Option<(QueryField, usize)> {
    let (field, value) = pinned(raw.strip_prefix('-').unwrap_or(raw))?;
    Some((field, raw.len() - value.len()))
}

/// The term for tracks with lyrics, which have no text to pin.
const HAS_LYRICS: &str = "has:lyrics";

fn field_completions(typed: &str) -> Option<Vec<String>> {
    let (hyphen, name) = match typed.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", typed),
    };
    if name.len() < 2 {
        return None;
    }
    let offers_lyrics = hyphen.is_empty()
        && name != HAS_LYRICS
        && (HAS_LYRICS.starts_with(name) || "lyrics".starts_with(name));

    Some(
        QUERY_FIELDS
            .iter()
            .filter(|(field, _)| field.starts_with(name))
            .flat_map(|(field, kind)| {
                let absence = (!hyphen.is_empty() && kind.absence()).then(|| format!("-{field}"));
                let pin = (*kind != QueryField::Lyrics).then(|| format!("{hyphen}{field}:"));
                [pin, absence]
            })
            .flatten()
            .chain(offers_lyrics.then(|| HAS_LYRICS.to_string()))
            .chain("tag:".starts_with(name).then(|| format!("{hyphen}tag:")))
            .collect(),
    )
}

/// The custom tags `typed` could be naming, once it has got as far as `tag:`. `typed` has no
/// quotes and is in lower case.
fn custom_completions(tags: &[CustomTag], typed: &str) -> Option<Vec<String>> {
    let (hyphen, name) = match typed.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", typed),
    };
    let asked = name.strip_prefix("tag:")?;

    Some(
        tags.iter()
            .filter(|tag| rox_library::fold::fold(tag.label()).contains(asked))
            .take(CAP)
            .flat_map(|tag| {
                let absence = (!hyphen.is_empty()).then(|| format!("-{}", tag.name()));
                [Some(format!("{hyphen}{}:", tag.name())), absence]
            })
            .flatten()
            .collect(),
    )
}

fn criteria_completions(typed: &str) -> Option<Vec<String>> {
    if typed.len() < 2 {
        return None;
    }
    Some(
        rox_services::plugin_criteria::FIELDS
            .iter()
            .filter(|field| field.starts_with(typed))
            .map(|field| format!("{field}:"))
            .collect(),
    )
}

fn term_items(
    terms: Vec<String>,
    typed: &str,
    span: lsp_types::Range,
    detail: impl Fn(&str) -> Option<String>,
) -> Vec<CompletionItem> {
    terms
        .into_iter()
        .map(|term| CompletionItem {
            // A quoted tag name doesn't start with what was typed.
            filter_text: Some(if term.starts_with(typed) {
                typed.to_string()
            } else {
                String::new()
            }),
            detail: detail(&term),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                range: span,
                new_text: term.clone(),
            })),
            label: term,
            ..Default::default()
        })
        .collect()
}

/// What a completed field term means: the field's name, or that it has no value.
fn term_detail(term: &str) -> Option<String> {
    let name = term.trim_start_matches('-').trim_end_matches(':');
    if name == "tag" {
        return Some(rox_i18n::t!("column-group-custom").to_string());
    }

    if term == HAS_LYRICS {
        return Some(format!(
            "{}: {}",
            field_label(QueryField::Lyrics),
            rox_i18n::t!("smart-playlist-op-yes")
        ));
    }

    let label = field_label(QueryField::named(name)?);
    if term.ends_with(':') {
        return Some(label.to_string());
    }

    Some(format!(
        "{label}: {}",
        empty_label(QueryField::named(name)?)
    ))
}

/// A comparison to offer after a number field's colon.
#[derive(Debug, PartialEq)]
struct Hint {
    text: String,
    /// Whether the text stands for the whole term, its field included.
    whole: bool,
    detail: Option<String>,
}

impl Hint {
    fn value(text: String, detail: impl Into<Option<SharedString>>) -> Hint {
        Hint {
            text,
            whole: false,
            detail: detail.into().map(|detail| detail.to_string()),
        }
    }

    fn whole(text: String, detail: SharedString) -> Hint {
        Hint {
            text,
            whole: true,
            detail: Some(detail.to_string()),
        }
    }
}

/// The comparisons for `field` that go with what's typed after its colon. `negated` is a term
/// that starts with a hyphen, where every comparison means its opposite.
fn number_hints(field: QueryField, negated: bool, typed: &str) -> Vec<Hint> {
    let dated = counts_days(field);
    let hints = if dated {
        day_hints(field, negated, typed)
    } else {
        count_hints(field, negated)
    };

    hints
        .into_iter()
        .filter(|hint| hint.text != typed && (dated || hint.text.starts_with(typed)))
        .collect()
}

fn count_hints(field: QueryField, negated: bool) -> Vec<Hint> {
    let hints = match field {
        QueryField::Rating => vec![
            (">=4", rox_i18n::t!("quick-play-hint-stars-up", count = 4)),
            (">=3", rox_i18n::t!("quick-play-hint-stars-up", count = 3)),
            ("5", rox_i18n::t!("quick-play-hint-stars", count = 5)),
            ("0", rox_i18n::t!("quick-play-hint-unrated")),
        ],

        QueryField::Plays => vec![
            ("0", rox_i18n::t!("quick-play-hint-unplayed")),
            (">0", rox_i18n::t!("quick-play-hint-played")),
            (
                ">10",
                rox_i18n::t!("quick-play-hint-played-more", count = 10),
            ),
        ],

        _ => Vec::new(),
    };

    hints
        .into_iter()
        .map(|(text, detail)| Hint::value(text.to_string(), (!negated).then_some(detail)))
        .collect()
}

fn day_hints(field: QueryField, negated: bool, typed: &str) -> Vec<Hint> {
    // A finished term gets no menu, so the Enter after it goes to the window.
    if typed.ends_with('d') {
        return Vec::new();
    }

    let number = typed.trim_start_matches(['<', '>', '=']);
    let asked = number.parse::<u32>().ok();
    if asked.is_none() && !number.is_empty() {
        return Vec::new();
    }

    let sign = &typed[..typed.len() - number.len()];
    let played = field == QueryField::LastPlayed;
    let days = |usual: &[u32]| asked.map_or(usual.to_vec(), |days| vec![days]);

    let not_within = |days: u32| {
        if played {
            rox_i18n::t!("quick-play-hint-not-within-or-never", count = days)
        } else {
            rox_i18n::t!("quick-play-hint-not-within", count = days)
        }
    };

    if negated {
        if !matches!(sign, "" | "<") {
            return Vec::new();
        }

        return days(&[7, 30, 90, 365])
            .into_iter()
            .map(|days| Hint::value(format!("<{days}d"), not_within(days)))
            .collect();
    }

    let mut hints = Vec::new();
    if matches!(sign, "" | "<") {
        let within: &[u32] = if played { &[7, 30] } else { &[7, 30, 90, 365] };
        hints.extend(days(within).into_iter().map(|days| {
            let detail = rox_i18n::t!("quick-play-hint-within", count = days);
            Hint::value(format!("<{days}d"), detail)
        }));
        hints.extend(
            days(&[30])
                .into_iter()
                .map(|days| Hint::whole(format!("-{}:<{days}d", field.name()), not_within(days))),
        );
    }
    if matches!(sign, "" | ">") {
        hints.extend(days(&[90]).into_iter().map(|days| {
            let detail = rox_i18n::t!("quick-play-hint-older", count = days);
            Hint::value(format!(">{days}d"), detail)
        }));
    }
    if typed.is_empty() && played {
        let detail = rox_i18n::t!("quick-play-hint-unplayed");
        hints.push(Hint::whole(format!("-{}", field.name()), detail));
    }

    hints
}

/// Offers the sign that makes a folder term match one whole folder.
fn whole_folder_item(span: lsp_types::Range) -> CompletionItem {
    CompletionItem {
        label: "=".into(),
        detail: Some(rox_i18n::t!("quick-play-hint-folder").to_string()),
        filter_text: Some(String::new()),
        text_edit: Some(CompletionTextEdit::Edit(TextEdit {
            range: span,
            new_text: "=".into(),
        })),
        ..Default::default()
    }
}

impl CompletionProvider for QuerySuggestions {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _trigger: CompletionContext,
        _window: &mut Window,
        cx: &mut Context<InputState>,
    ) -> Task<anyhow::Result<CompletionResponse>> {
        let none = || Task::ready(Ok(CompletionResponse::Array(Vec::new())));
        let catalog = self.library.read(cx);
        let Some(projection) = catalog.projection() else {
            return none();
        };
        let string = text.to_string();
        let Some((start, end)) = token_at(&string, offset.min(string.len())) else {
            return none();
        };
        let raw = &string[start..end];
        let strip = |s: &str| -> String {
            s.chars()
                .filter(|&c| c != '"')
                .collect::<String>()
                .to_lowercase()
        };
        let items = if let Some((field, value)) = field_term(raw) {
            let typed = strip(&raw[value..]);
            let span = lsp_types::Range::new(
                text.offset_to_position(start + value),
                text.offset_to_position(end),
            );
            if field.numeric() {
                let term_span = lsp_types::Range::new(
                    text.offset_to_position(start),
                    text.offset_to_position(end),
                );

                number_hints(field, raw.starts_with('-'), &typed)
                    .into_iter()
                    .map(|hint| CompletionItem {
                        filter_text: Some(
                            hint.text[..matched_prefix_len(&hint.text, &typed)].to_string(),
                        ),
                        detail: hint.detail,
                        text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                            range: if hint.whole { term_span } else { span },
                            new_text: hint.text.clone(),
                        })),
                        label: hint.text,
                        ..Default::default()
                    })
                    .collect()
            } else if field == QueryField::Folder && raw[value..].starts_with('=') {
                let typed = rox_library::fold::fold(&typed[1..]);
                let span = lsp_types::Range::new(
                    text.offset_to_position(start + value + 1),
                    text.offset_to_position(end),
                );

                value_items(
                    whole_folders(&projection.folders, &typed),
                    &typed,
                    span,
                    true,
                )
            } else {
                let values = field_values(projection, &self.years, field, &typed);
                let mut items = value_items(values, &typed, span, true);
                if field == QueryField::Folder && typed.is_empty() {
                    items.insert(0, whole_folder_item(span));
                }

                items
            }
        } else {
            let typed = strip(raw);
            let named = custom_completions(&projection.extras().custom(), &typed);
            if named.is_none() && raw.contains(':') && !typed.starts_with("has:") {
                return none();
            }
            let Some(terms) = named.or_else(|| field_completions(&typed)) else {
                return none();
            };
            let span =
                lsp_types::Range::new(text.offset_to_position(start), text.offset_to_position(end));
            term_items(terms, &typed, span, term_detail)
        };
        Task::ready(Ok(CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(
        &self,
        _offset: usize,
        _new_text: &str,
        _cx: &mut Context<InputState>,
    ) -> bool {
        true
    }
}

impl CompletionProvider for ValueSuggestions {
    fn completions(
        &self,
        text: &Rope,
        _offset: usize,
        _trigger: CompletionContext,
        _window: &mut Window,
        cx: &mut Context<InputState>,
    ) -> Task<anyhow::Result<CompletionResponse>> {
        let typed = text.to_string().to_lowercase();
        let items = match self.library.read(cx).projection() {
            Some(projection) if !typed.is_empty() => {
                let span = lsp_types::Range::new(
                    text.offset_to_position(0),
                    text.offset_to_position(text.len()),
                );
                let values = field_values(projection, &self.years, self.field, &typed);

                value_items(values, &typed, span, false)
            }

            _ => Vec::new(),
        };

        Task::ready(Ok(CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(
        &self,
        _offset: usize,
        _new_text: &str,
        _cx: &mut Context<InputState>,
    ) -> bool {
        true
    }
}

impl CompletionProvider for FolderSuggestions {
    fn completions(
        &self,
        text: &Rope,
        _offset: usize,
        _trigger: CompletionContext,
        _window: &mut Window,
        cx: &mut Context<InputState>,
    ) -> Task<anyhow::Result<CompletionResponse>> {
        let typed = rox_library::fold::fold(&text.to_string());
        let items = match self.library.read(cx).projection() {
            Some(projection) if !typed.is_empty() => {
                let span = lsp_types::Range::new(
                    text.offset_to_position(0),
                    text.offset_to_position(text.len()),
                );

                value_items(
                    whole_folders(&projection.folders, &typed),
                    &typed,
                    span,
                    false,
                )
            }

            _ => Vec::new(),
        };

        Task::ready(Ok(CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(
        &self,
        _offset: usize,
        _new_text: &str,
        _cx: &mut Context<InputState>,
    ) -> bool {
        true
    }
}

pub fn criteria_provider() -> Rc<dyn CompletionProvider> {
    Rc::new(CriteriaSuggestions)
}

struct CriteriaSuggestions;

impl CompletionProvider for CriteriaSuggestions {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _trigger: CompletionContext,
        _window: &mut Window,
        _cx: &mut Context<InputState>,
    ) -> Task<anyhow::Result<CompletionResponse>> {
        let string = text.to_string();
        let items = token_at(&string, offset.min(string.len()))
            .map(|(start, end)| (start, end, &string[start..end]))
            .filter(|(_, _, raw)| !raw.contains([':', '"']))
            .and_then(|(start, end, raw)| {
                let typed = raw.to_lowercase();
                let terms = criteria_completions(&typed)?;
                let span = lsp_types::Range::new(
                    text.offset_to_position(start),
                    text.offset_to_position(end),
                );
                Some(term_items(terms, &typed, span, |_| None))
            })
            .unwrap_or_default();

        Task::ready(Ok(CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(
        &self,
        _offset: usize,
        _new_text: &str,
        _cx: &mut Context<InputState>,
    ) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The menu's own fallback panics gpui on labels shorter than the typed token.
    #[test]
    fn matched_prefix_stays_inside_the_label() {
        assert_eq!(matched_prefix_len("Daft Punk", "daf"), 3);

        assert_eq!(matched_prefix_len("Exept", "chiyoko"), 0);
        assert_eq!(matched_prefix_len("Daft Punk", "punk"), 0);
        assert_eq!(matched_prefix_len("Ólafur Arnalds", "ól"), 3);
        assert_eq!(matched_prefix_len("Ólafur Arnalds", "x"), 0);
        assert_eq!(matched_prefix_len("Daft Punk", ""), 0);
    }

    #[test]
    fn years_rank_prefix_first() {
        let years = vec![2021u16, 2019, 2010, 1999, 1990];
        assert_eq!(
            ranked_years(&years, ""),
            vec!["2021", "2019", "2010", "1999", "1990"]
        );
        assert_eq!(ranked_years(&years, "20"), vec!["2021", "2019", "2010"]);

        assert_eq!(ranked_years(&years, "19"), vec!["1999", "1990", "2019"]);
    }

    #[test]
    fn tokens_resolve_and_classify_under_the_cursor() {
        let text = "stronger artist:daf";
        assert_eq!(token_at(text, 4), Some((0, 8)));
        assert_eq!(field_term("stronger"), None);
        assert_eq!(token_at(text, 19), Some((9, 19)));
        assert_eq!(field_term("artist:daf"), Some((QueryField::Artist, 7)));
        assert_eq!(field_term("artist:"), Some((QueryField::Artist, 7)));
        assert_eq!(token_at("artist:\"daft pu", 15), Some((0, 15)));
        assert_eq!(field_term("ac:dc"), None);
        assert_eq!(token_at("artist:x ", 9), None);

        assert_eq!(field_term("-artist:daf"), Some((QueryField::Artist, 8)));
        assert_eq!(field_term("-rating:>="), Some((QueryField::Rating, 8)));
        assert_eq!(field_term("-ac:dc"), None);
    }

    #[test]
    fn a_custom_tag_completes_by_any_part_of_its_name() {
        let tags = ["Mood", "Album Mood", "KEY"].map(|name| CustomTag::spelled(name).unwrap());

        assert_eq!(field_completions("ta").unwrap(), ["tag:"]);
        assert_eq!(
            custom_completions(&tags, "tag:mo").unwrap(),
            ["tag:mood:", "tag:\"album mood\":"]
        );
        assert_eq!(
            custom_completions(&tags, "-tag:key").unwrap(),
            ["-tag:key:", "-tag:key"]
        );
        assert!(custom_completions(&tags, "mood").is_none());

        let mood = field_term("-tag:mood:ca").unwrap();
        assert_eq!(mood, (QueryField::Custom(tags[0]), 10));
        assert_eq!(field_term("tag:mood"), None);
    }

    #[test]
    fn words_complete_to_field_terms() {
        assert_eq!(field_completions("arti").unwrap(), ["artist:", "artistid:"]);
        assert_eq!(field_completions("-labe").unwrap(), ["-label:", "-label"]);

        assert_eq!(field_completions("-fol").unwrap(), ["-folder:"]);
        assert_eq!(
            field_completions("al").unwrap(),
            ["albumartist:", "album:", "albumartistid:"]
        );
        assert_eq!(
            field_completions("comp").unwrap(),
            ["composer:", "composersort:"]
        );
        assert_eq!(
            field_completions("-comm").unwrap(),
            ["-comment:", "-comment"]
        );

        assert!(field_completions("a").is_none());
        assert!(field_completions("-a").is_none());
        assert!(field_completions("-").is_none());
        assert!(field_completions("-zzz").unwrap().is_empty());
    }

    fn texts(hints: Vec<Hint>) -> Vec<String> {
        hints.into_iter().map(|hint| hint.text).collect()
    }

    #[test]
    fn a_date_offers_the_exclusion_that_keeps_tracks_never_played() {
        let played = |typed| texts(number_hints(QueryField::LastPlayed, false, typed));

        assert_eq!(
            played(""),
            ["<7d", "<30d", "-lastplayed:<30d", ">90d", "-lastplayed"]
        );
        assert_eq!(played("200"), ["<200d", "-lastplayed:<200d", ">200d"]);
        assert_eq!(played("<200"), ["<200d", "-lastplayed:<200d"]);
        assert_eq!(played(">2"), [">2d"]);
        for typed in ["<200d", "last week", "<=7", ">=7"] {
            assert!(played(typed).is_empty(), "{typed}");
        }

        let hints = number_hints(QueryField::LastPlayed, false, "200");
        assert!(!hints[0].whole);
        assert!(hints[1].whole, "it replaces the field as well");
        assert!(hints[1].detail.as_ref().unwrap().contains("never"));
    }

    #[test]
    fn lyrics_complete_to_the_two_terms_that_find_them() {
        assert_eq!(
            field_completions("lyr").unwrap(),
            ["lyricist:", "has:lyrics"]
        );
        for typed in ["lyrics", "has", "has:", "has:ly"] {
            assert_eq!(field_completions(typed).unwrap(), ["has:lyrics"], "{typed}");
        }
        assert!(field_completions("has:lyrics").unwrap().is_empty());
        assert_eq!(field_completions("-lyrics").unwrap(), ["-lyrics"]);

        assert_eq!(term_detail("has:lyrics").as_deref(), Some("Lyrics: yes"));
        assert_eq!(term_detail("-lyrics").as_deref(), Some("Lyrics: no"));
    }

    #[test]
    fn a_hyphen_turns_every_date_hint_into_its_opposite() {
        let hints = number_hints(QueryField::Added, true, "");
        assert!(
            hints
                .iter()
                .all(|hint| hint.detail.as_ref().unwrap().starts_with("not in"))
        );
        assert_eq!(texts(hints), ["<7d", "<30d", "<90d", "<365d"]);
        assert!(number_hints(QueryField::Added, true, ">").is_empty());

        let rating = number_hints(QueryField::Rating, true, "");
        assert!(rating.iter().all(|hint| hint.detail.is_none()));
    }

    #[test]
    fn a_count_offers_only_what_the_typed_text_starts() {
        let rating = |typed| texts(number_hints(QueryField::Rating, false, typed));

        assert_eq!(rating(""), [">=4", ">=3", "5", "0"]);
        assert_eq!(rating(">="), [">=4", ">=3"]);
        assert!(rating(">=4").is_empty(), "nothing left to complete");
        assert!(rating("3").is_empty());
    }

    #[test]
    fn a_whole_folder_completes_one_name_at_a_time() {
        let table = |folders: &[&str]| SymTable {
            strings: folders.iter().map(|folder| folder.to_string()).collect(),
            lower: folders
                .iter()
                .map(|folder| rox_library::fold::fold(folder))
                .collect(),
            sort: Vec::new(),
            sort_lower: Vec::new(),
            elsewhere: Vec::new(),
            parts: Default::default(),
        };

        let slashed = table(&[
            "",
            "/srv/Music/Jazz",
            "/srv/Music/Jazz/Miles",
            "/srv/Music/Jazz Fusion",
            "/srv/Müsli/Straße",
        ]);
        let folders = |typed| whole_folders(&slashed, typed);

        assert_eq!(folders(""), ["/srv"]);
        assert_eq!(folders("/srv/mu"), ["/srv/Music", "/srv/Müsli"]);
        assert_eq!(
            folders("/srv/music/"),
            ["/srv/Music/Jazz", "/srv/Music/Jazz Fusion"]
        );
        assert_eq!(folders("/srv/music/jazz"), ["/srv/Music/Jazz Fusion"]);
        assert_eq!(folders("/srv/music/jazz/"), ["/srv/Music/Jazz/Miles"]);
        assert_eq!(folders("strass"), ["/srv/Müsli/Straße"]);
        assert_eq!(folders("jazz f"), ["/srv/Music/Jazz Fusion"]);

        let drives = table(&[r"D:\Music\Jazz", r"D:\Music\Air"]);
        assert_eq!(whole_folders(&drives, "d"), ["D:"]);
        assert_eq!(whole_folders(&drives, r"d:\"), [r"D:\Music"]);
        assert_eq!(
            whole_folders(&drives, r"d:\music\"),
            [r"D:\Music\Air", r"D:\Music\Jazz"]
        );
    }

    #[test]
    fn a_field_term_says_what_it_names() {
        assert_eq!(term_detail("lastplayed:").as_deref(), Some("Last played"));
        assert_eq!(
            term_detail("-lastplayed").as_deref(),
            Some("Last played: never")
        );
        assert_eq!(term_detail("-genre").as_deref(), Some("Genre: is empty"));
    }

    #[test]
    fn plugin_words_complete_to_criteria_fields_only() {
        assert_eq!(criteria_completions("ar").unwrap(), ["artist:"]);
        assert_eq!(criteria_completions("al").unwrap(), ["album:"]);

        assert!(criteria_completions("ge").unwrap().is_empty());
        assert!(criteria_completions("a").is_none());
    }
}
