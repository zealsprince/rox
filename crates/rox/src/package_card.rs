//! The parts every card about a package is drawn from: the head that names it, the panel that
//! holds what its author wrote and showed, and the rows where rox says what will happen. The
//! apply, place and consent cards are all built from these, so they read as one design.
//!
//! A package's words and pictures reach a card only through [`AuthorsView`], which sets them on
//! a surface of their own under rox's label, so they can't pass for rox's (ADR 35).

use gpui::{
    AnyElement, App, Div, FontWeight, Rgba, SharedString, Window, div, prelude::*, px, svg,
};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::ui::{self as settings_ui, Seg, chord, kbd_line};
use rox_plugins::shown::{DESCRIPTION_MAX, plain};

use crate::workspaces::ApplyCard;

pub(crate) const WIDTH: f32 = 440.;

const TILE: f32 = 40.;
const ICON: f32 = 14.;

const DESCRIPTION_FOLD: usize = 240;
const DESCRIPTION_LINES: usize = 4;
const DESCRIPTION_OPEN_H: f32 = 160.;

pub(crate) struct Head {
    pub(crate) icon: &'static str,
    pub(crate) kind: SharedString,
    pub(crate) name: SharedString,
    pub(crate) byline: Option<SharedString>,
    pub(crate) purpose: Option<SharedString>,
}

pub(crate) fn head(head: Head) -> Div {
    let accent = palette::accent();

    let tile = div()
        .flex_none()
        .size(px(TILE))
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(accent, 0x24))
        .flex()
        .items_center()
        .justify_center()
        .child(svg().path(head.icon).size(px(20.)).text_color(accent));

    let words = div()
        .min_w_0()
        .flex_1()
        .flex()
        .flex_col()
        .child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(head.kind),
        )
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text_bright())
                .child(head.name),
        )
        .children(head.byline.map(|byline| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(byline)
        }))
        .children(head.purpose.map(|purpose| {
            div()
                .pt(tokens::SPACE_XS)
                .text_xs()
                .text_color(palette::text())
                .child(purpose)
        }));

    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_MD)
        .child(tile)
        .child(words)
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

        let description = description.map(|text| {
            let folds =
                text.chars().count() > DESCRIPTION_FOLD || text.lines().count() > DESCRIPTION_LINES;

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

            let text: SharedString = match folds && !shown {
                true => folded(&text).into(),
                false => text,
            };

            div()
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
                        .child(rox_i18n::t!("catalog-notes")),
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

/// gpui's clamp measures the ellipsis against unwrapped width and drops the line it lands on.
fn folded(text: &str) -> String {
    let head = text
        .lines()
        .take(DESCRIPTION_LINES)
        .collect::<Vec<_>>()
        .join("\n");
    let head = plain(&head, DESCRIPTION_MAX, true);

    let kept: String = head.chars().take(DESCRIPTION_FOLD).collect();
    let cut = match head.chars().count() > DESCRIPTION_FOLD {
        true => match kept.rfind(char::is_whitespace) {
            Some(at) if at > kept.len() / 2 => &kept[..at],
            _ => kept.as_str(),
        },
        false => kept.as_str(),
    };

    format!("{}...", cut.trim_end().trim_end_matches("..."))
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
    pub(crate) lead: SharedString,
    pub(crate) version: Option<SharedString>,
    pub(crate) notes: Option<SharedString>,
    /// The main window offers each need's button; the Settings window names them.
    pub(crate) acts: bool,
}

fn apply_head(card: &ApplyCard) -> Head {
    Head {
        icon: icons::APP_WINDOW,
        kind: crate::catalog_window::kind_label(rox_net::sources::catalog::Kind::Workspace),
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

    rows.extend(text.version.map(|version| line(icons::REFRESH_CW, version)));
    rows.push(lead(text.lead));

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

    let approval = split.then(|| match shaders.is_some() {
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
                .children(approval.map(aside)),
        )),
        None => rows.extend(approval.map(|approval| line(icons::WAND_SPARKLES, approval))),
    }

    body(
        apply_head(card),
        apply_authors(card, text.notes),
        format!("apply-{}", card.name),
        rows,
    )
}

fn place_head(card: &crate::objects::PlaceCard) -> Head {
    Head {
        icon: icons::LAYERS,
        kind: crate::catalog_window::kind_label(rox_net::sources::catalog::Kind::Object),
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

    #[test]
    fn a_folded_description_always_ends_in_an_ellipsis() {
        let long = "word ".repeat(80);
        let cut = folded(long.trim());
        assert!(cut.ends_with("..."), "{cut}");
        assert!(cut.chars().count() <= DESCRIPTION_FOLD + 3, "{cut}");

        let lines = "one\ntwo\nthree\nfour\nfive";
        assert_eq!(folded(lines), "one\ntwo\nthree\nfour...");

        let words = format!("{} tail", "a".repeat(DESCRIPTION_FOLD - 3));
        assert_eq!(
            folded(&words),
            format!("{}...", "a".repeat(DESCRIPTION_FOLD - 3))
        );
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
        ApplyCard::of(&bundle)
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
                    lead: rox_i18n::t!("workspace-apply-body"),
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
                    lead: rox_i18n::t!("settings-confirm-apply-body"),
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
            place_body(&crate::objects::PlaceCard::of("pane", &bundle)).into_any_element()
        });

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
