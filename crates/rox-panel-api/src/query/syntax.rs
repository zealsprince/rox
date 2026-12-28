//! The search language in words: what each field is called, and the sheet of examples a box
//! that takes a query can show.

use gpui::{
    App, Div, Entity, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*, px, svg,
};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::projection::QueryField;

use super::search::SearchBox;

const EXAMPLES: &[&str] = &[
    "quick-play-syntax-free",
    "quick-play-syntax-field",
    "quick-play-syntax-folder",
    "quick-play-syntax-folder-whole",
    "quick-play-syntax-numeric",
    "quick-play-syntax-length",
    "quick-play-syntax-recent",
    "quick-play-syntax-stale",
    "quick-play-syntax-year",
    "quick-play-syntax-custom",
    "quick-play-syntax-absent",
    "quick-play-syntax-lyrics",
    "quick-play-syntax-exclude",
];

pub fn field_label(field: QueryField) -> SharedString {
    match field {
        QueryField::Title => rox_i18n::t!("tags-field-title"),
        QueryField::Artist => rox_i18n::t!("filter-field-artist"),
        QueryField::AlbumArtist => rox_i18n::t!("filter-field-album-artist"),
        QueryField::Album => rox_i18n::t!("filter-field-album"),
        QueryField::Genre => rox_i18n::t!("filter-field-genre"),
        QueryField::Year => rox_i18n::t!("filter-field-year"),
        QueryField::OriginalYear => rox_i18n::t!("head-piece-original-year"),
        QueryField::Folder => rox_i18n::t!("filter-field-folder"),
        QueryField::Codec => rox_i18n::t!("metadata-field-codec"),
        QueryField::Source => rox_i18n::t!("filter-field-source"),
        QueryField::Comment => rox_i18n::t!("filter-field-comment"),
        QueryField::Composer => rox_i18n::t!("tags-field-composer"),
        QueryField::Rating => rox_i18n::t!("order-key-rating"),
        QueryField::Plays => rox_i18n::t!("order-key-plays"),
        QueryField::LastPlayed => rox_i18n::t!("order-key-last-played"),
        QueryField::Added => rox_i18n::t!("order-key-added"),
        QueryField::Modified => rox_i18n::t!("order-key-modified"),
        QueryField::Intake => rox_i18n::t!("order-key-intake"),
        QueryField::Lyrics => rox_i18n::t!("tags-field-lyrics"),
        QueryField::TrackNo => rox_i18n::t!("order-key-track-number"),
        QueryField::DiscNo => rox_i18n::t!("tags-field-disc"),
        QueryField::Length => rox_i18n::t!("order-key-length"),
        QueryField::Bitrate => rox_i18n::t!("metadata-field-bitrate"),
        QueryField::SampleRate => rox_i18n::t!("metadata-field-sample-rate"),
        QueryField::BitDepth => rox_i18n::t!("metadata-field-bit-depth"),
        QueryField::Bpm => rox_i18n::t!("columns-bpm"),
        QueryField::FileName => rox_i18n::t!("order-key-file-name"),
        QueryField::Text(tag) => crate::order::text_label(tag),
        QueryField::Custom(tag) => tag.label().into(),
    }
}

/// What a track with no value in `field` is said to have there.
pub fn empty_label(field: QueryField) -> SharedString {
    match field {
        QueryField::LastPlayed | QueryField::Plays => rox_i18n::t!("smart-playlist-op-never"),

        QueryField::Lyrics => rox_i18n::t!("smart-playlist-op-no"),

        _ => rox_i18n::t!("smart-playlist-op-empty"),
    }
}

/// The button that opens and closes the sheet.
pub fn syntax_button(
    on: bool,
    on_press: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex_none()
        .p(px(2.))
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .when(on, |d| d.bg(palette::bg_control_active()))
        .when(!on, |d| d.hover(|d| d.bg(palette::bg_control())))
        .on_mouse_down(MouseButton::Left, on_press)
        .child(svg().path(icons::INFO).size(px(13.)).text_color(if on {
            palette::text()
        } else {
            palette::text_muted()
        }))
}

/// Examples of the language, each added to `search` by a click.
pub fn syntax_sheet(search: &Entity<SearchBox>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .text_xs()
        .text_color(palette::text_muted())
        .child(rox_i18n::t!("quick-play-syntax-title"))
        .children(EXAMPLES.iter().map(|key| {
            let example = rox_i18n::t!(&format!("{key}.example"));

            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, {
                    let (search, example) = (search.clone(), example.clone());
                    move |_, window, cx| {
                        search.update(cx, |search, cx| search.append_term(&example, window, cx));
                    }
                })
                .child(
                    div()
                        .flex_none()
                        .px(tokens::SPACE_XS)
                        .rounded(tokens::RADIUS)
                        .bg(palette::bg_control())
                        .text_color(palette::text())
                        .child(example),
                )
                .child(div().flex_1().min_w_0().child(rox_i18n::t!(*key)))
        }))
}

#[cfg(test)]
mod tests {
    use rox_library::projection::{rules_of, slip};

    use super::*;

    #[test]
    fn every_example_is_a_query_the_language_takes() {
        for key in EXAMPLES {
            let example = rox_i18n::t!(&format!("{key}.example"));

            assert_eq!(slip(&example), None, "{example}");
            assert!(rules_of(&example).is_ok(), "{example}");
        }
    }
}
