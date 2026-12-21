//! The parts every card about a package is drawn from: the head that names it, the panel that
//! holds what its author wrote and showed, and the rows where rox says what will happen. The
//! apply, place and consent cards are all built from these, so they read as one design.
//!
//! A package's words and pictures reach a card only through [`AuthorsView`], which sets them on
//! a surface of their own under rox's label, so they can't pass for rox's.

use gpui::{
    AnyElement, App, Div, FontWeight, Rgba, SharedString, Window, canvas, div, prelude::*, px,
    rems, svg,
};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::ui::{self as settings_ui, Seg, chord, kbd_line};
use rox_plugins::shown::{DESCRIPTION_MAX, plain};

use crate::workspaces::{ApplyCard, IconPair};

pub(crate) const WIDTH: f32 = 440.;

const SMALL_LINE: f32 = 1.125;
const NAME_LINE: f32 = 1.75;
const ICON: f32 = 14.;

const FOLD_LINES: usize = 4;
const FOLD_HIDES_AT_LEAST: usize = 3;
const FOLD_GUESS_CHARS: usize = 64;
const DESCRIPTION_OPEN_H: f32 = 160.;

const ICON_PAIRS_SHOWN: usize = 8;
const ICON_PAIR_W: f32 = 92.;

pub(crate) struct Head {
    pub(crate) icon: &'static str,
    pub(crate) kind: SharedString,
    pub(crate) name: SharedString,
    pub(crate) byline: Option<SharedString>,
    pub(crate) purpose: Option<SharedString>,
}

pub(crate) fn head(head: Head) -> Div {
    let accent = palette::accent();

    // The lines carry set heights so the tile can be exactly as tall as the block beside it.
    let (side, icon) = match head.byline.is_some() {
        true => (SMALL_LINE * 2. + NAME_LINE, 1.5),
        false => (SMALL_LINE + NAME_LINE, 1.25),
    };

    let tile = div()
        .flex_none()
        .size(rems(side))
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(accent, 0x24))
        .flex()
        .items_center()
        .justify_center()
        .child(svg().path(head.icon).size(rems(icon)).text_color(accent));

    let words = div()
        .min_w_0()
        .flex_1()
        .flex()
        .flex_col()
        .child(
            div()
                .text_xs()
                .line_height(rems(SMALL_LINE))
                .text_color(palette::text_muted())
                .child(head.kind),
        )
        .child(
            div()
                .text_lg()
                .line_height(rems(NAME_LINE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text_bright())
                .child(head.name),
        )
        .children(head.byline.map(|byline| {
            div()
                .text_xs()
                .line_height(rems(SMALL_LINE))
                .text_color(palette::text_muted())
                .child(byline)
        }));

    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .flex()
                .flex_row()
                .items_start()
                .gap(tokens::SPACE_MD)
                .child(tile)
                .child(words),
        )
        .children(head.purpose.map(|purpose| {
            div()
                .debug_selector(|| "package-card-purpose".into())
                .text_xs()
                .text_color(palette::text())
                .child(purpose)
        }))
}

/// What a package says and shows about itself, already cleaned where it was read.
pub(crate) struct Authors {
    pub(crate) previews: Option<crate::previews::Set>,
    pub(crate) description: Option<SharedString>,
    pub(crate) notes: Option<SharedString>,
}

impl Authors {
    pub(crate) fn of(
        previews: Option<crate::previews::Set>,
        description: Option<SharedString>,
        notes: Option<SharedString>,
    ) -> Option<Authors> {
        let description = description.filter(|text| !text.trim().is_empty());
        let notes = notes.filter(|text| !text.trim().is_empty());

        (previews.is_some() || description.is_some() || notes.is_some()).then_some(Authors {
            previews,
            description,
            notes,
        })
    }

    pub(crate) fn label() -> SharedString {
        rox_i18n::t!("package-card-from-author")
    }
}

fn surface() -> Rgba {
    palette::mix(palette::bg_menu_opaque(), palette::bg_root_opaque(), 0.6)
}

#[derive(IntoElement)]
pub(crate) struct AuthorsView {
    authors: Authors,
    key: SharedString,
}

impl AuthorsView {
    pub(crate) fn new(authors: Authors, key: impl Into<SharedString>) -> AuthorsView {
        AuthorsView {
            authors,
            key: key.into(),
        }
    }
}

impl RenderOnce for AuthorsView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Authors {
            previews,
            description,
            notes,
        } = self.authors;

        let open = window.use_keyed_state(
            SharedString::from(format!("package-card-open-{}", self.key)),
            cx,
            |_, _| false,
        );
        let shown = *open.read(cx);

        let label = div()
            .debug_selector(|| "package-card-authors-label".into())
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .text_xs()
            .text_color(palette::text_muted())
            .child(
                svg()
                    .path(icons::USER)
                    .size(px(12.))
                    .flex_none()
                    .text_color(palette::text_muted()),
            )
            .child(Authors::label());

        let measured = window.use_keyed_state(
            SharedString::from(format!("package-card-fold-{}", self.key)),
            cx,
            |_, _| None::<(f32, SharedString, Vec<usize>)>,
        );

        let description = description.map(|text| {
            let text: SharedString = plain(&text, DESCRIPTION_MAX, true).into();
            let fold = match measured.read(cx) {
                Some((_, of, starts)) if *of == text => fold_at(&text, starts),
                _ => fold_at(&text, &guessed_starts(&text)),
            };
            let folds = fold.is_some();

            let probe = {
                let text = text.clone();
                let measured = measured.clone();
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(0.))
                    .text_xs()
                    .child(
                        canvas(
                            move |bounds, window, cx| {
                                let width = f32::from(bounds.size.width);
                                let known = measured
                                    .read(cx)
                                    .as_ref()
                                    .is_some_and(|(w, of, _)| *w == width && *of == text);
                                if known || width <= 0. {
                                    return;
                                }

                                let starts = line_starts(&text, bounds.size.width, window);
                                let text = text.clone();
                                cx.defer(move |cx| {
                                    measured.update(cx, |measured, cx| {
                                        *measured = Some((width, text, starts));
                                        cx.notify();
                                    });
                                });
                            },
                            |_, _, _, _| {},
                        )
                        .size_full(),
                    )
            };

            let toggle = folds.then(|| {
                settings_ui::small_button(
                    match shown {
                        true => rox_i18n::t!("settings-plugins-card-less"),
                        false => rox_i18n::t!("settings-plugins-card-more"),
                    },
                    match shown {
                        true => icons::CHEVRON_UP,
                        false => icons::CHEVRON_DOWN,
                    },
                    false,
                    move |_, _, cx| {
                        open.update(cx, |open, cx| {
                            *open = !*open;
                            cx.notify();
                        })
                    },
                )
                .keyed("package-card-description")
            });

            let text: SharedString = match fold.filter(|_| !shown) {
                Some(fold) => fold.of(&text).into(),
                None => text,
            };

            div()
                .relative()
                .flex()
                .flex_col()
                .items_start()
                .gap(tokens::SPACE_XS)
                .child(
                    div()
                        .id("package-card-description-text")
                        .debug_selector(|| "package-card-description".into())
                        .w_full()
                        .text_xs()
                        .text_color(palette::text())
                        .when(folds && shown, |d| {
                            d.max_h(px(DESCRIPTION_OPEN_H)).overflow_y_scroll()
                        })
                        .child(text),
                )
                .children(toggle)
                .child(probe)
        });

        let notes = notes.map(|notes| {
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("addons-notes")),
                )
                .child(
                    div()
                        .id("package-card-notes")
                        .debug_selector(|| "package-card-notes".into())
                        .w_full()
                        .max_h(px(DESCRIPTION_OPEN_H))
                        .overflow_y_scroll()
                        .text_xs()
                        .text_color(palette::text())
                        .child(notes),
                )
        });

        // One picture sits beside the words instead of leaving a row of empty space after it.
        let beside = previews.as_ref().is_some_and(|set| set.len() == 1) && description.is_some();
        let strip = crate::previews::Strip::new(previews);
        let (shown, strip, description) = match beside {
            true => (
                Some(
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(tokens::SPACE_MD)
                        .child(
                            div()
                                .flex_none()
                                .w(px(crate::previews::STRIP_W))
                                .children(strip),
                        )
                        .child(div().flex_1().min_w_0().children(description)),
                ),
                None,
                None,
            ),
            false => (None, strip, description),
        };

        div()
            .debug_selector(|| "package-card-authors".into())
            .flex_none()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_MD)
            .rounded(tokens::RADIUS)
            .bg(surface())
            .border_1()
            .border_color(palette::border())
            .child(label)
            .children(shown)
            .children(strip)
            .children(description)
            .children(notes)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Fold {
    cut: usize,
    dots: bool,
}

impl Fold {
    fn of(self, text: &str) -> String {
        let head = text[..self.cut].trim_end();
        match self.dots {
            true => format!("{}...", head.trim_end_matches("...")),
            false => head.to_string(),
        }
    }
}

/// Where a description folds, given the byte each drawn line starts at, or None to show it whole.
/// gpui's own clamp measures the ellipsis against unwrapped width and drops the line it lands on.
fn fold_at(text: &str, starts: &[usize]) -> Option<Fold> {
    if starts.len() < FOLD_LINES + FOLD_HIDES_AT_LEAST {
        return None;
    }

    let end = starts[FOLD_LINES];
    let shown = &text[..end];

    // A sentence or paragraph that ends on the last two lines reads whole without dots.
    let tail = starts[FOLD_LINES - 2];
    let ends = shown[tail..].char_indices().rfind(|&(at, c)| {
        let next = shown[tail + at + c.len_utf8()..].chars().next();
        c == '\n' || (matches!(c, '.' | '!' | '?') && next.is_none_or(char::is_whitespace))
    });
    if let Some((at, c)) = ends {
        let cut = tail + at + if c == '\n' { 0 } else { c.len_utf8() };
        return Some(Fold { cut, dots: false });
    }

    // Leave the last word of the line room for the dots, so they don't wrap onto a fifth line.
    let last = starts[FOLD_LINES - 1];
    let line = shown[last..].trim_end();
    let mut cut = line.len();
    while line.len() - cut < "...".len() + 1 {
        match line[..cut].trim_end().rfind(char::is_whitespace) {
            Some(at) if at > 0 => cut = at,
            _ => break,
        }
    }
    let cut = match cut {
        0 => end,
        _ => last + cut,
    };
    Some(Fold { cut, dots: true })
}

fn guessed_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];
    let mut offset = 0;

    for line in text.split('\n') {
        if offset > 0 {
            starts.push(offset);
        }

        let mut from = 0;
        while line.len() - from > FOLD_GUESS_CHARS {
            let window = line[from..].char_indices().nth(FOLD_GUESS_CHARS);
            let limit = window.map(|(at, _)| from + at).unwrap_or(line.len());
            let at = line[from..limit]
                .rfind(' ')
                .map(|at| from + at + 1)
                .filter(|&at| at > from)
                .unwrap_or(limit);
            starts.push(offset + at);
            from = at;
        }

        offset += line.len() + 1;
    }

    starts
}

fn line_starts(text: &str, width: gpui::Pixels, window: &mut Window) -> Vec<usize> {
    let style = window.text_style();
    let size = style.font_size.to_pixels(window.rem_size());
    let mut wrapper = window.text_system().line_wrapper(style.font(), size);

    let mut starts = vec![0];
    let mut offset = 0;
    for line in text.split('\n') {
        if offset > 0 {
            starts.push(offset);
        }
        let fragments = [gpui::LineFragment::text(line)];
        starts.extend(
            wrapper
                .wrap_line(&fragments, width)
                .map(|boundary| offset + boundary.ix),
        );
        offset += line.len() + 1;
    }

    starts
}

// ── What rox says ──

fn says(rows: impl IntoIterator<Item = AnyElement>) -> Div {
    div()
        .debug_selector(|| "package-card-says".into())
        .flex_none()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .children(rows)
}

fn said(icon: &'static str, body: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(tokens::SPACE_SM)
        .child(
            svg()
                .path(icon)
                .size(px(ICON))
                .mt(px(2.))
                .flex_none()
                .text_color(palette::text_muted()),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(body),
        )
        .into_any_element()
}

fn lead(text: SharedString) -> AnyElement {
    said(
        icons::INFO,
        div()
            .debug_selector(|| "package-card-lead".into())
            .text_sm()
            .text_color(palette::text_bright())
            .child(text),
    )
}

fn line(icon: &'static str, text: SharedString) -> AnyElement {
    said(icon, words(text))
}

fn words(text: SharedString) -> Div {
    div().text_xs().text_color(palette::text()).child(text)
}

fn aside(text: SharedString) -> Div {
    div()
        .text_xs()
        .text_color(palette::text_muted())
        .child(text)
}

// ── The apply and place cards ──

pub(crate) struct ApplyText {
    /// What applying does. None when the card is opened to read, which then says nothing about
    /// applying.
    pub(crate) lead: Option<SharedString>,
    pub(crate) version: Option<SharedString>,
    pub(crate) notes: Option<SharedString>,
    /// The main window offers each need's button; the Settings window names them.
    pub(crate) acts: bool,
}

fn apply_head(card: &ApplyCard) -> Head {
    Head {
        icon: icons::APP_WINDOW,
        kind: crate::addons_window::kind_label(rox_net::sources::addons::Kind::Workspace),
        name: crate::workspaces::display_title(&card.name).into(),
        byline: card.byline.clone(),
        purpose: None,
    }
}

fn apply_authors(card: &ApplyCard, notes: Option<SharedString>) -> Option<Authors> {
    Authors::of(card.previews.clone(), card.description.clone(), notes)
}

pub(crate) fn apply_body(card: &ApplyCard, text: ApplyText) -> Div {
    let shaders = card.shader_line();
    let split = card.splits_apply();
    let mut rows: Vec<AnyElement> = Vec::new();

    let applying = text.lead.is_some();
    rows.extend(text.version.map(|version| line(icons::REFRESH_CW, version)));
    rows.extend(text.lead.map(lead));

    match text.acts {
        true => rows.extend(
            card.needs
                .iter()
                .map(|need| said(icons::PLUG, crate::needs::row(need))),
        ),
        false => rows.extend(
            card.requires
                .iter()
                .map(|need| line(icons::PLUG, need.clone())),
        ),
    }
    rows.extend(card.heavy.clone().map(|heavy| line(icons::DOWNLOAD, heavy)));
    rows.extend(
        card.weight
            .iter()
            .map(|weight| line(icons::GAUGE, weight.clone())),
    );
    if !card.icons.is_empty() {
        rows.push(said(
            icons::IMAGE,
            IconPairs {
                pairs: card.icons.clone(),
                key: format!("apply-icons-{}", card.name).into(),
            },
        ));
    }

    rows.extend(card.screen_shader.clone().map(|screen| {
        said(
            icons::LAYERS,
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(words(screen))
                .child(
                    kbd_line([
                        Seg::Text(rox_i18n::t!("workspace-screen-shader-hint-before")),
                        Seg::Key(chord("Shift+X")),
                        Seg::Text(rox_i18n::t!("workspace-hint-or")),
                        Seg::Key(rox_i18n::t!("menu-window")),
                        Seg::Text(rox_i18n::t!("workspace-hint-then")),
                        Seg::Key(rox_i18n::t!("menu-overlay-shader")),
                    ])
                    .text_xs()
                    .text_color(palette::text_muted()),
                ),
        )
    }));

    let approval = (applying && split).then(|| match shaders.is_some() {
        true => rox_i18n::t!("workspace-apply-shaders-approve-body"),
        false => rox_i18n::t!("workspace-apply-shaders-plain-body"),
    });
    match shaders {
        Some(shaders) => rows.push(said(
            icons::WAND_SPARKLES,
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(words(shaders))
                .children(approval.map(|approval| aside(approval).debug_selector(approval_mark))),
        )),
        None => rows.extend(approval.map(|approval| {
            said(
                icons::WAND_SPARKLES,
                words(approval).debug_selector(approval_mark),
            )
        })),
    }

    body(
        apply_head(card),
        apply_authors(card, text.notes),
        format!("apply-{}", card.name),
        rows,
    )
}

fn approval_mark() -> String {
    "package-card-approval".into()
}

pub(crate) fn icons_line(count: usize) -> SharedString {
    rox_i18n::t!("workspace-apply-icons", count = count as u64)
}

/// Each built-in icon beside what the workspace draws in its place. Draw it inside a built-in
/// scope (the dialog card's, or `builtin_icons`), so the left one is always rox's own.
#[derive(IntoElement)]
pub(crate) struct IconPairs {
    pub(crate) pairs: Vec<IconPair>,
    pub(crate) key: SharedString,
}

impl RenderOnce for IconPairs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let open = window.use_keyed_state(self.key, cx, |_, _| false);
        let shown = *open.read(cx);

        let folds = self.pairs.len() > ICON_PAIRS_SHOWN;
        let drawn = match shown || !folds {
            true => self.pairs.len(),
            false => ICON_PAIRS_SHOWN,
        };

        let toggle = folds.then(|| {
            settings_ui::small_button(
                match shown {
                    true => rox_i18n::t!("settings-plugins-card-less"),
                    false => rox_i18n::t!("settings-plugins-card-more"),
                },
                match shown {
                    true => icons::CHEVRON_UP,
                    false => icons::CHEVRON_DOWN,
                },
                false,
                move |_, _, cx| {
                    open.update(cx, |open, cx| {
                        *open = !*open;
                        cx.notify();
                    })
                },
            )
            .keyed("package-card-icons")
        });

        let pair = |pair: &IconPair| {
            let glyph = |path: SharedString| {
                svg()
                    .path(path)
                    .size(px(ICON + 2.))
                    .flex_none()
                    .text_color(palette::text_bright())
            };

            div()
                .w(px(ICON_PAIR_W))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.))
                .py(tokens::SPACE_XS)
                .rounded(tokens::RADIUS)
                .bg(surface())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_XS)
                        .child(glyph(rox_design::assets::icon_path(&pair.name).into()))
                        .child(
                            svg()
                                .path(icons::ARROW_RIGHT)
                                .size(px(10.))
                                .text_color(palette::text_muted()),
                        )
                        .child(glyph(pair.replacement.clone())),
                )
                .child(
                    div()
                        .max_w_full()
                        .px(tokens::SPACE_XS)
                        .truncate()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(pair.name.clone()),
                )
        };

        div()
            .debug_selector(|| "package-card-icons".into())
            .flex()
            .flex_col()
            .items_start()
            .gap(tokens::SPACE_XS)
            .child(words(icons_line(self.pairs.len())))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(tokens::SPACE_XS)
                    .children(self.pairs.iter().take(drawn).map(pair)),
            )
            .children(toggle)
    }
}

fn place_head(card: &crate::objects::PlaceCard) -> Head {
    Head {
        icon: icons::LAYERS,
        kind: rox_i18n::t!("addons-kind-object"),
        name: card.title.clone().into(),
        byline: card.byline.clone(),
        purpose: None,
    }
}

fn place_authors(card: &crate::objects::PlaceCard) -> Option<Authors> {
    Authors::of(card.previews.clone(), card.description.clone(), None)
}

pub(crate) fn place_body(card: &crate::objects::PlaceCard) -> Div {
    let mut rows: Vec<AnyElement> = vec![lead(rox_i18n::t!("canvas-object-place-body"))];

    rows.extend(
        card.needs
            .iter()
            .map(|need| said(icons::PLUG, crate::needs::row(need))),
    );
    rows.extend(card.heavy.clone().map(|heavy| line(icons::DOWNLOAD, heavy)));
    rows.extend(
        card.weight
            .iter()
            .map(|weight| line(icons::GAUGE, weight.clone())),
    );
    rows.extend(card.shader_line().map(|shaders| {
        said(
            icons::WAND_SPARKLES,
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(words(shaders))
                .child(aside(rox_i18n::t!("canvas-object-shaders-body"))),
        )
    }));

    body(
        place_head(card),
        place_authors(card),
        format!("place-{}", card.name),
        rows,
    )
}

fn body(head_of: Head, authors: Option<Authors>, key: String, rows: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_MD + tokens::SPACE_XS)
        .child(head(head_of))
        .children(authors.map(|authors| AuthorsView::new(authors, key)))
        .child(says(rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drawn lines of `words` words of four letters each, a line of `per` words at a time.
    fn wrapped(words: usize, per: usize) -> (String, Vec<usize>) {
        let text = vec!["word"; words].join(" ");
        let starts = (0..words).step_by(per).map(|word| word * 5).collect();
        (text, starts)
    }

    #[test]
    fn a_description_just_past_the_fold_shows_whole() {
        let lines = FOLD_LINES + FOLD_HIDES_AT_LEAST - 1;
        let (text, starts) = wrapped(lines * 10, 10);
        assert_eq!(starts.len(), lines);
        assert_eq!(fold_at(&text, &starts), None);

        let short = "one\ntwo\nthree\nfour\nfive\nsix";
        assert_eq!(fold_at(short, &guessed_starts(short)), None);
    }

    #[test]
    fn a_long_description_folds_after_four_lines_on_a_word() {
        let (text, starts) = wrapped(200, 10);
        let fold = fold_at(&text, &starts).expect("folds");
        let shown = fold.of(&text);

        assert!(fold.dots && shown.ends_with("word..."), "{shown}");
        assert!(fold.cut <= starts[FOLD_LINES] && fold.cut > starts[FOLD_LINES - 1]);
        assert!(
            shown.len() < starts[FOLD_LINES] + 3,
            "the dots stay on the fourth line"
        );
    }

    #[test]
    fn a_fold_ends_on_a_sentence_when_one_closes_near_it() {
        let text = format!(
            "{} Ends here. {}",
            vec!["word"; 34].join(" "),
            vec!["more"; 60].join(" ")
        );
        let starts: Vec<usize> = (0..text.len()).step_by(50).collect();

        let fold = fold_at(&text, &starts).expect("folds");
        assert!(!fold.dots);
        assert!(fold.of(&text).ends_with("Ends here."), "{}", fold.of(&text));
    }

    #[test]
    fn the_folded_text_is_the_start_of_the_whole_cleaned_text() {
        let raw = format!(
            "  Glass \u{202e}over  hills.\n\n\n{}",
            "Long words here. ".repeat(40)
        );
        let text = plain(&raw, DESCRIPTION_MAX, true);

        for starts in [guessed_starts(&text), wrapped(400, 9).1] {
            let starts: Vec<usize> = starts.into_iter().filter(|&s| s < text.len()).collect();
            let Some(fold) = fold_at(&text, &starts) else {
                panic!("{text} doesn't fold");
            };
            let shown = fold.of(&text);
            assert!(text.starts_with(shown.trim_end_matches("...")), "{shown}");
        }
    }

    #[test]
    fn nothing_from_the_author_is_no_panel() {
        assert!(Authors::of(None, None, None).is_none());
        assert!(Authors::of(None, Some("  ".into()), Some("".into())).is_none());

        let words = Authors::of(None, Some("Pretty bars.".into()), None).unwrap();
        assert_eq!(
            words.description.as_ref().map(|t| t.as_ref()),
            Some("Pretty bars.")
        );
    }

    struct Host(Box<dyn Fn() -> AnyElement>);

    impl gpui::Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div().w(px(WIDTH)).child((self.0)())
        }
    }

    fn drawn(
        cx: &mut gpui::TestAppContext,
        body: impl Fn() -> AnyElement + 'static,
    ) -> &mut gpui::VisualTestContext {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let (_, cx) = cx.add_window_view(|_, _| Host(Box::new(body)));
        cx.update(|window, cx| window.draw(cx).clear());
        cx
    }

    fn inside(outer: gpui::Bounds<gpui::Pixels>, inner: gpui::Bounds<gpui::Pixels>) -> bool {
        outer.origin.x <= inner.origin.x
            && outer.origin.y <= inner.origin.y
            && inner.bottom_right().x <= outer.bottom_right().x
            && inner.bottom_right().y <= outer.bottom_right().y
    }

    /// The label and the words share the author's panel, and rox's rows sit outside it.
    fn marked(cx: &mut gpui::VisualTestContext, words: &'static str) {
        let panel = cx
            .debug_bounds("package-card-authors")
            .expect("the author's panel");
        let label = cx
            .debug_bounds("package-card-authors-label")
            .expect("its label");
        let text = cx.debug_bounds(words).expect("the author's words");
        let says = cx.debug_bounds("package-card-says").expect("rox's rows");

        assert!(inside(panel, label), "{label:?} outside {panel:?}");
        assert!(inside(panel, text), "{text:?} outside {panel:?}");
        assert!(label.origin.y < text.origin.y, "the label heads the words");
        assert!(!panel.intersects(&says), "{says:?} overlaps {panel:?}");
    }

    fn look(description: &str) -> ApplyCard {
        let mut bundle = rox_core::settings::WorkspaceBundle {
            name: "Morning".into(),
            ..Default::default()
        };
        bundle.meta.author = "someone".into();
        bundle.meta.description = description.into();
        ApplyCard::of_in(&std::env::temp_dir().join("rox-ws-nothing-saved"), &bundle)
    }

    #[gpui::test]
    fn the_apply_card_marks_the_description_and_notes_as_the_authors(
        cx: &mut gpui::TestAppContext,
    ) {
        let cx = drawn(cx, || {
            let spoof = rox_i18n::t!("workspace-apply-body").to_string();
            apply_body(
                &look(&spoof),
                ApplyText {
                    lead: Some(rox_i18n::t!("workspace-apply-body")),
                    version: None,
                    notes: Some("Fixed the sun.".into()),
                    acts: true,
                },
            )
            .into_any_element()
        });

        marked(cx, "package-card-description");
        marked(cx, "package-card-notes");
    }

    #[gpui::test]
    fn the_settings_apply_card_marks_the_description_too(cx: &mut gpui::TestAppContext) {
        let cx = drawn(cx, || {
            apply_body(
                &look("Glass over green hills."),
                ApplyText {
                    lead: Some(rox_i18n::t!("settings-confirm-apply-body")),
                    version: None,
                    notes: None,
                    acts: false,
                },
            )
            .into_any_element()
        });

        marked(cx, "package-card-description");
    }

    #[gpui::test]
    fn the_place_card_marks_the_description_as_the_authors(cx: &mut gpui::TestAppContext) {
        let cx = drawn(cx, || {
            let mut bundle = rox_core::settings::roxo::ObjectBundle {
                name: "Pane".into(),
                item: serde_json::json!({
                    "id": "a", "place": {}, "content": { "kind": "group", "items": [] }
                }),
                requires: vec!["renderer/nowhere".into()],
                ..Default::default()
            };
            bundle.meta.description = "Frosted glass with a gel button in each corner.".into();
            let needs = vec![crate::needs::Need {
                name: "nowhere".into(),
                words: "nowhere isn't installed".into(),
                act: None,
            }];
            let objects = std::env::temp_dir().join("rox-objects-nothing-saved");
            place_body(&crate::objects::PlaceCard::of_in(
                "pane", &bundle, &objects, needs,
            ))
            .into_any_element()
        });

        marked(cx, "package-card-description");
    }

    fn wearing_shaders() -> ApplyCard {
        ApplyCard {
            wears_shaders: true,
            ..look("Glass over green hills.")
        }
    }

    #[gpui::test]
    fn the_apply_card_says_what_applying_does(cx: &mut gpui::TestAppContext) {
        let cx = drawn(cx, || {
            apply_body(
                &wearing_shaders(),
                ApplyText {
                    lead: Some(rox_i18n::t!("settings-confirm-apply-body")),
                    version: None,
                    notes: None,
                    acts: false,
                },
            )
            .into_any_element()
        });

        assert!(cx.debug_bounds("package-card-lead").is_some());
        assert!(cx.debug_bounds("package-card-approval").is_some());
    }

    #[gpui::test]
    fn a_card_opened_to_read_says_nothing_about_applying(cx: &mut gpui::TestAppContext) {
        let cx = drawn(cx, || {
            apply_body(
                &wearing_shaders(),
                ApplyText {
                    lead: None,
                    version: None,
                    notes: None,
                    acts: false,
                },
            )
            .into_any_element()
        });

        assert!(cx.debug_bounds("package-card-lead").is_none());
        assert!(cx.debug_bounds("package-card-approval").is_none());
        marked(cx, "package-card-description");
    }

    #[test]
    fn a_card_routes_the_authors_words_through_the_panel_alone() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let card = look("Pretty bars.");

        let authors = apply_authors(&card, Some("Notes.".into())).expect("a panel");
        assert_eq!(
            authors.description.as_ref().map(|t| t.as_ref()),
            Some("Pretty bars.")
        );
        assert_eq!(authors.notes.as_ref().map(|t| t.as_ref()), Some("Notes."));

        let head = apply_head(&card);
        for said in [Some(&head.name), head.byline.as_ref(), Some(&head.kind)]
            .into_iter()
            .flatten()
        {
            assert!(!said.contains("Pretty bars"), "{said}");
        }
        assert!(apply_authors(&look(""), None).is_none());
    }

    #[test]
    fn the_authors_label_reads_in_every_language() {
        for locale in rox_i18n::LOCALES.iter().map(|locale| locale.id) {
            rox_i18n::pin_thread_locale(locale);
            let label = Authors::label();
            assert!(!label.trim().is_empty(), "{locale}");
            assert_ne!(label.as_ref(), "package-card-from-author", "{locale}");
        }
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    }
}
