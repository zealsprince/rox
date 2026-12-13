use super::*;

use rox_design::assets::{builtin_icons, icon_path, replacement_path};

use crate::icons_window::refusal_text;
use crate::workspaces::IconPair;

/// What the section draws for each replaced icon. One that fell back draws its built-in on both
/// sides, since that's what rox shows, and says why.
fn replaced_pairs(
    replaced: &BTreeMap<String, String>,
    drawn: impl Fn(&str) -> Option<SharedString>,
    broken: impl Fn(&str) -> Option<SharedString>,
) -> (Vec<IconPair>, Vec<SharedString>) {
    let mut pairs = Vec::new();
    let mut notes = Vec::new();

    for name in replaced.keys() {
        let replacement = drawn(name).unwrap_or_else(|| icon_path(name).into());
        pairs.push(IconPair {
            name: name.clone().into(),
            replacement,
        });

        if let Some(why) = broken(name) {
            notes.push(format!("{name}: {why}").into());
        }
    }

    (pairs, notes)
}

impl SettingsWindow {
    pub(super) fn icons_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let replaced = Settings::load().look.bundle.icons;
        let (pairs, notes) = replaced_pairs(&replaced, replacement_path, |name| {
            crate::workspace_icons::broken(name)
                .map(|broken| refusal_text(&broken.refusal, &broken.file))
        });

        let controls = small_button(
            rox_i18n::t!("settings-workspace-icons-edit"),
            icons::IMAGE,
            false,
            cx.listener(|_, _, _, cx| crate::icons_window::open(&cx.entity(), cx)),
        )
        .keyed("workspace-icons-edit")
        .into_any_element();

        Section::new(
            q,
            icons::IMAGE,
            rox_i18n::t!("settings-workspace-section-icons"),
            Some(controls),
            |rows| {
                rows.custom(
                    &["icon", "icons", "svg", "symbol", "skin", "replace"],
                    || {
                        let hint = |text: SharedString| {
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(text)
                        };

                        let list = div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_XS)
                            .child(hint(rox_i18n::t!("settings-workspace-icons-hint")))
                            .when(!rox_design::assets::workspace_icons(), |list| {
                                list.child(hint(rox_i18n::t!("settings-workspace-icons-off")))
                            });

                        if pairs.is_empty() {
                            return list
                                .child(hint(rox_i18n::t!("settings-workspace-icons-none-replaced")))
                                .into_any_element();
                        }

                        list.child(builtin_icons(crate::package_card::IconPairs {
                            pairs,
                            key: "settings-workspace-icons".into(),
                        }))
                        .children(
                            notes.into_iter().map(|why| {
                                div().text_xs().text_color(palette::tone_bad()).child(why)
                            }),
                        )
                        .into_any_element()
                    },
                )
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_section_pairs_each_replaced_icon_and_says_why_one_fell_back() {
        let replaced = BTreeMap::from([
            ("menu".to_string(), "menu-shape".to_string()),
            ("play".to_string(), "disc".to_string()),
        ]);

        let (pairs, notes) = replaced_pairs(
            &replaced,
            |name| (name == "play").then(|| "replaced/play.svg".into()),
            |name| (name == "menu").then(|| "menu-shape.svg doesn't read as an SVG".into()),
        );

        let drawn: Vec<(&str, &str)> = pairs
            .iter()
            .map(|pair| (pair.name.as_ref(), pair.replacement.as_ref()))
            .collect();
        assert_eq!(
            drawn,
            [
                ("menu", icon_path("menu").as_str()),
                ("play", "replaced/play.svg"),
            ],
            "the one that fell back draws its built-in"
        );
        assert_eq!(notes, ["menu: menu-shape.svg doesn't read as an SVG"]);

        let (pairs, notes) = replaced_pairs(&BTreeMap::new(), |_| None, |_| None);
        assert!(pairs.is_empty() && notes.is_empty());
    }
}
