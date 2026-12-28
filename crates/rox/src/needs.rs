//! Only a package's own enable card approves; nothing here chains one consent to another.

use gpui::{App, Global, SharedString, Window};
use rox_net::sources::addons::{self as wire, Kind as Listing};
use rox_plugins::Kind;
use rox_services::plugins as host;
use rox_services::renderers::{self, Refused};

use crate::addons::{self, Listed};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    /// The `<kind>/<id>`, and the key of the listing whose entry named it.
    Addons(String, Option<String>),
    SwitchOn(Kind, String),
    Page(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Need {
    pub(crate) name: String,
    pub(crate) words: SharedString,
    pub(crate) act: Option<Act>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Here {
    Ready,
    Missing,
    Off,
    NotRunning,
    Broken,
    NoProgram,
}

pub(crate) const PLUGINS_PAGE: &str = "settings-page-plugins";

fn switched_on(kind: Kind, id: &str) -> bool {
    rox_core::settings::Settings::load()
        .accounts
        .plugins
        .iter()
        .any(|record| record.is(kind, id) && record.enabled)
}

fn listing(kind: Kind) -> Listing {
    match kind {
        Kind::Plugin => Listing::Plugin,
        Kind::Renderer => Listing::Renderer,
    }
}

/// `from` is the key of the listing the package asking came from, which names a missing one
/// first.
pub(crate) fn need(kind: Kind, id: &str, from: Option<&str>) -> Option<Need> {
    let installed = host::loaded()
        .into_iter()
        .find(|folder| folder.is(kind, id));

    let here = match kind {
        Kind::Renderer => match renderers::refusal(id) {
            None | Some(Refused::Stopped | Refused::Start(_) | Refused::Size) => Here::Ready,
            Some(Refused::Missing) => Here::Missing,
            Some(Refused::Off | Refused::NotApproved | Refused::Tier) => Here::Off,
            Some(Refused::Broken(_) | Refused::NotRenderer) => Here::Broken,
            Some(Refused::NoProgram(_)) => Here::NoProgram,
        },
        Kind::Plugin => match &installed {
            _ if host::is_running(id) => Here::Ready,
            None => Here::Missing,
            Some(folder) if !folder.runs() => Here::Broken,
            Some(_) if switched_on(kind, id) => Here::NotRunning,
            Some(_) => Here::Off,
        },
    };

    let name = installed
        .as_ref()
        .and_then(|folder| folder.manifest.as_ref())
        .map(|manifest| manifest.name.clone());
    let listed = match here {
        Here::Missing => addons::listed(listing(kind), id, from),
        _ => Listed::NoIndex,
    };

    worded(kind, id, here, name.as_deref(), listed)
}

fn worded(kind: Kind, id: &str, here: Here, name: Option<&str>, listed: Listed) -> Option<Need> {
    let written = kind.name(id);
    let page = match kind {
        Kind::Renderer => crate::panels::canvas::RENDERERS_PAGE,
        Kind::Plugin => PLUGINS_PAGE,
    };
    let named = |key: &str, name: &str, kind: Listing| {
        let name = rox_package::text::plain(name, NAME_MAX, false);
        let name = match name.is_empty() {
            true => id.to_string(),
            false => name,
        };
        rox_i18n::t!(
            key,
            name = name,
            kind = crate::addons_window::kind_label(kind).to_string()
        )
    };
    let local = |key: &str| named(key, name.unwrap_or(id), listing(kind));

    let (words, act) = match here {
        Here::Ready => return None,
        Here::Missing => match listed {
            Listed::Entry(summary, from) => (
                not_installed("need-missing", kind, id, Some(&summary.name)),
                Some(Act::Addons(summary.key(), Some(from))),
            ),
            Listed::Unlisted => (not_installed("need-unlisted", kind, id, None), None),
            Listed::NoIndex => (
                not_installed("need-unknown", kind, id, None),
                Some(Act::Addons(written.clone(), None)),
            ),
        },
        Here::Off => (local("need-off"), Some(Act::SwitchOn(kind, id.to_string()))),
        Here::NotRunning => (local("need-not-running"), Some(Act::Page(page))),
        Here::Broken => (local("need-broken"), Some(Act::Page(page))),
        Here::NoProgram => (local("need-no-program"), Some(Act::Page(page))),
    };

    Some(Need {
        name: written,
        words,
        act,
    })
}

/// The package's name where rox knows it, else its bare id, with its kind as a word: never the
/// `<kind>/<id>` that keys it.
fn not_installed(key: &str, kind: Kind, id: &str, name: Option<&str>) -> SharedString {
    let name = name
        .map(|name| rox_package::text::plain(name, NAME_MAX, false))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| id.to_string());

    rox_i18n::t!(key, name = name, kind = kind.noun())
}

pub(crate) fn missing(id: &str) -> Need {
    let listed = addons::listed(Listing::Renderer, id, None);
    let need = worded(Kind::Renderer, id, Here::Missing, None, listed);

    need.unwrap_or_else(|| Need {
        name: Kind::Renderer.name(id),
        words: not_installed("need-unknown", Kind::Renderer, id, None),
        act: None,
    })
}

const NAME_MAX: usize = 80;

pub(crate) fn needs(requires: &[String], from: Option<&str>) -> Vec<Need> {
    requires
        .iter()
        .filter_map(|name| rox_plugins::kind::parse_name(name))
        .filter(|(_, id)| wire::is_slug(id))
        .filter_map(|(kind, id)| need(kind, id, from))
        .collect()
}

impl Act {
    pub(crate) fn words(&self) -> (SharedString, &'static str) {
        use rox_design::assets::icons;

        match self {
            Act::Addons(..) => (rox_i18n::t!("need-find"), icons::DOWNLOAD),
            Act::SwitchOn(..) => (rox_i18n::t!("canvas-target-switch-on"), icons::POWER),
            Act::Page(page) if *page == PLUGINS_PAGE => {
                (rox_i18n::t!("need-open-plugins"), icons::SETTINGS)
            }
            Act::Page(_) => (rox_i18n::t!("canvas-target-open-settings"), icons::SETTINGS),
        }
    }

    pub(crate) fn run(&self, window: &mut Window, cx: &mut App) {
        match self {
            Act::Addons(name, from) => crate::addons_window::open_listed(name, from.clone(), cx),
            Act::SwitchOn(kind, id) => switch_on(*kind, id, window, cx),
            Act::Page(page) => rox_panel_api::panel_settings::open_app_page(page, window, cx),
        }
    }
}

#[derive(Default)]
struct RequestedCard(Option<(Kind, String)>);

impl Global for RequestedCard {}

pub(crate) fn switch_on(kind: Kind, id: &str, window: &mut Window, cx: &mut App) {
    let page = match kind {
        Kind::Renderer => crate::panels::canvas::RENDERERS_PAGE,
        Kind::Plugin => PLUGINS_PAGE,
    };

    cx.set_global(RequestedCard(Some((kind, id.to_string()))));
    rox_panel_api::panel_settings::open_app_page(page, window, cx);
}

pub(crate) fn requested_card(cx: &mut App) -> Option<(Kind, String)> {
    cx.default_global::<RequestedCard>().0.take()
}

pub(crate) fn for_addons(name: &str, from: &str) -> Option<Need> {
    let (kind, id) = wire::parse_name(name)?;

    need(kind.package()?, id, Some(from))
}

pub(crate) fn row(need: &Need) -> gpui::AnyElement {
    use gpui::{IntoElement as _, ParentElement as _, Styled as _, div};
    use rox_design::{palette, tokens};

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(need.words.clone()),
        )
        .children(need.act.as_ref().map(|act| button(act, &need.name)))
        .into_any_element()
}

pub(crate) fn button(act: &Act, id: &str) -> gpui::AnyElement {
    use gpui::IntoElement as _;

    let (label, icon) = act.words();
    let act = act.clone();

    rox_panel_kit::ui::small_button(label, icon, false, move |_, window, cx| act.run(window, cx))
        .keyed(SharedString::from(format!("need-{id}")))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(id: &str, name: &str, kind: &str) -> Listed {
        let ext = rox_net::sources::addons::Kind::ext(
            serde_json::from_value(serde_json::json!(kind)).unwrap(),
        )
        .unwrap_or("zip");
        let summary = serde_json::from_value(serde_json::json!({
            "id": id,
            "kind": kind,
            "name": name,
            "author": "someone",
            "summary": "One line.",
            "latest": {
                "version": "1",
                "file": format!("files/{id}.{ext}"),
                "bytes": 10,
                "sha256": "0".repeat(64),
                "min_rox": "2.0.0",
            },
        }))
        .unwrap();

        Listed::Entry(Box::new(summary), String::new())
    }

    #[test]
    fn a_ready_package_needs_nothing() {
        assert_eq!(
            worded(Kind::Renderer, "bars", Here::Ready, None, Listed::NoIndex),
            None
        );
    }

    #[test]
    fn a_missing_package_is_named_from_addons_and_found_there() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let need = worded(
            Kind::Renderer,
            "roxr-bars",
            Here::Missing,
            None,
            listed("roxr-bars", "Bars", "renderer"),
        )
        .unwrap();
        assert_eq!(need.words, "The renderer Bars isn't installed");
        assert_eq!(
            need.act,
            Some(Act::Addons(
                "renderer/roxr-bars".into(),
                Some(String::new())
            ))
        );

        let need = worded(
            Kind::Plugin,
            "tones",
            Here::Missing,
            None,
            listed("tones", "Tones", "plugin"),
        )
        .unwrap();
        assert_eq!(need.words, "The plugin Tones isn't installed");
    }

    #[test]
    fn an_id_addons_doesnt_list_says_so_and_offers_nothing() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let need = worded(
            Kind::Renderer,
            "gone",
            Here::Missing,
            None,
            Listed::Unlisted,
        )
        .unwrap();
        assert_eq!(
            need.words,
            "The renderer gone isn't installed, and Add-ons doesn't list it"
        );
        assert_eq!(need.act, None);

        let need = worded(
            Kind::Renderer,
            "zealsprince-aero",
            Here::Missing,
            None,
            Listed::NoIndex,
        )
        .unwrap();
        assert_eq!(need.words, "The renderer zealsprince-aero isn't installed");
        assert_eq!(
            need.act,
            Some(Act::Addons("renderer/zealsprince-aero".into(), None))
        );

        let plugin = worded(Kind::Plugin, "gone", Here::Missing, None, Listed::NoIndex).unwrap();
        assert_eq!(plugin.words, "The plugin gone isn't installed");
    }

    #[test]
    fn a_missing_package_reads_as_a_sentence_in_every_language() {
        let lines = |locale: &str| {
            rox_i18n::pin_thread_locale(locale);
            let found = listed("aero", "Aero", "renderer");
            [
                worded(Kind::Renderer, "aero", Here::Missing, None, found),
                worded(Kind::Plugin, "aero", Here::Missing, None, Listed::Unlisted),
                worded(Kind::Renderer, "aero", Here::Missing, None, Listed::NoIndex),
            ]
            .map(|need| need.unwrap().words.to_string())
        };
        let source = lines(rox_i18n::SOURCE_LOCALE);

        for locale in rox_i18n::LOCALES
            .iter()
            .map(|locale| locale.id)
            .filter(|id| *id != rox_i18n::SOURCE_LOCALE)
        {
            for (line, english) in lines(locale).iter().zip(&source) {
                assert!(
                    !line.contains('/') && !line.contains("need-"),
                    "{locale}: {line}"
                );
                assert_ne!(line, english, "{locale} reads the English");
            }
        }
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    }

    #[test]
    fn an_installed_package_thats_off_raises_its_own_card() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let need = worded(
            Kind::Renderer,
            "bars",
            Here::Off,
            Some("Bars"),
            Listed::NoIndex,
        )
        .unwrap();
        assert!(need.words.contains("Bars"), "{}", need.words);
        assert_eq!(need.act, Some(Act::SwitchOn(Kind::Renderer, "bars".into())));

        let renderer = worded(
            Kind::Renderer,
            "bars",
            Here::NoProgram,
            Some("Bars"),
            Listed::NoIndex,
        );
        assert_eq!(
            renderer.unwrap().act,
            Some(Act::Page(crate::panels::canvas::RENDERERS_PAGE))
        );
        let plugin = worded(
            Kind::Plugin,
            "tones",
            Here::NotRunning,
            Some("Tones"),
            Listed::NoIndex,
        );
        assert_eq!(plugin.unwrap().act, Some(Act::Page(PLUGINS_PAGE)));
    }

    #[test]
    fn a_plugin_and_a_renderer_sharing_an_id_are_two_needs() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let plugin = worded(Kind::Plugin, "aero", Here::Off, None, Listed::NoIndex).unwrap();
        let renderer = worded(Kind::Renderer, "aero", Here::Off, None, Listed::NoIndex).unwrap();
        assert_eq!(plugin.name, "plugin/aero");
        assert_eq!(renderer.name, "renderer/aero");
        assert_eq!(plugin.act, Some(Act::SwitchOn(Kind::Plugin, "aero".into())));
        assert_eq!(
            renderer.act,
            Some(Act::SwitchOn(Kind::Renderer, "aero".into()))
        );

        let found = worded(
            Kind::Renderer,
            "aero",
            Here::Missing,
            None,
            listed("aero", "Aero", "renderer"),
        )
        .unwrap();
        assert_eq!(
            found.act,
            Some(Act::Addons("renderer/aero".into(), Some(String::new())))
        );
    }

    #[test]
    fn only_a_plugin_or_a_renderer_named_by_kind_is_needed() {
        assert!(
            needs(
                &[
                    "aero".into(),
                    "workspace/aero".into(),
                    "renderer/Bad Id".into()
                ],
                None
            )
            .is_empty()
        );
        assert_eq!(for_addons("workspace/aero", ""), None);
        assert_eq!(for_addons("aero", ""), None);
    }

    #[test]
    fn a_name_from_addons_is_plain_text() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let need = worded(
            Kind::Renderer,
            "bars",
            Here::Missing,
            None,
            listed("bars", "Bars\u{202E}\nfake line", "renderer"),
        )
        .unwrap();
        assert!(!need.words.contains('\u{202E}') && !need.words.contains('\n'));
    }
}
