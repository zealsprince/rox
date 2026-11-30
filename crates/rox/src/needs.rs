//! What a look, an object or a render target names and doesn't have here,
//! worded for the line that shows it, with the one thing that gets it.
//!
//! A required id is named from the package when it's installed and from
//! the catalog's index when it isn't, and never from anywhere else: the
//! index in memory is the only source, so a line never fetches. What it
//! offers stays the normal path. Find in Catalog opens the Catalog on the
//! entry, whose Install runs the download, the hash check and the store
//! step any install takes. Switch On raises the package's enable card, and
//! only that card's Switch On approves or switches anything on. Nothing
//! here chains one package's consent to another's.

use gpui::{App, Global, SharedString, Window};
use rox_net::sources::catalog::Kind;
use rox_services::plugins as host;
use rox_services::renderers::{self, Refused};

use crate::catalog::{self, Listed};

/// What the line offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    /// Open the Catalog on this id.
    Catalog(String),
    /// Raise this package's enable card on its settings page.
    SwitchOn(String),
    /// Open a settings page, for what only that page can say or fix.
    Page(&'static str),
}

/// One thing needed and not ready here.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Need {
    pub(crate) id: String,
    pub(crate) words: SharedString,
    pub(crate) act: Option<Act>,
}

/// How a required package stands here.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Here {
    Ready,
    Missing,
    Off,
    NotRunning,
    Broken,
    /// A renderer whose declared programs aren't found.
    NoProgram,
}

const PLUGINS_PAGE: &str = "settings-page-plugins";

/// Its record's switch. A plugin switched on that isn't running waits on
/// Enable Plugins or failed to start, and its page says which.
fn switched_on(id: &str) -> bool {
    rox_core::settings::Settings::load()
        .accounts
        .plugins
        .iter()
        .any(|record| record.id == id && record.enabled)
}

/// `id` as a look or an object names it, with `renderer` true when a render
/// target or the backdrop names it. None when it's ready.
pub(crate) fn need(id: &str, renderer: bool) -> Option<Need> {
    let installed = host::loaded().into_iter().find(|folder| folder.id == id);
    let renderer = installed.as_ref().map_or(renderer, host::is_renderer);

    let here = match renderer {
        true => match renderers::refusal(id) {
            None | Some(Refused::Stopped | Refused::Start(_) | Refused::Size) => Here::Ready,
            Some(Refused::Missing) => Here::Missing,
            Some(Refused::Off | Refused::NotApproved | Refused::Tier) => Here::Off,
            Some(Refused::Broken(_) | Refused::NotRenderer) => Here::Broken,
            Some(Refused::NoProgram(_)) => Here::NoProgram,
        },
        false => match &installed {
            _ if host::is_running(id) => Here::Ready,
            None => Here::Missing,
            Some(folder) if !folder.runs() => Here::Broken,
            Some(_) if switched_on(id) => Here::NotRunning,
            Some(_) => Here::Off,
        },
    };

    let name = installed
        .as_ref()
        .and_then(|folder| folder.manifest.as_ref())
        .map(|manifest| manifest.name.clone());
    let listed = match here {
        Here::Missing => catalog::listed(id),
        _ => Listed::NoIndex,
    };

    worded(id, renderer, here, name.as_deref(), listed)
}

/// [`need`]'s words from what it found, with no state of its own read.
/// `name` is the installed package's, and `listed` what the catalog says of
/// one that isn't installed.
fn worded(
    id: &str,
    renderer: bool,
    here: Here,
    name: Option<&str>,
    listed: Listed,
) -> Option<Need> {
    let (page, kind) = match renderer {
        true => (crate::panels::canvas::RENDERERS_PAGE, Kind::Renderer),
        false => (PLUGINS_PAGE, Kind::Plugin),
    };
    let named = |key: &str, name: &str, kind: Kind| {
        let name = rox_package::text::plain(name, NAME_MAX, false);
        let name = match name.is_empty() {
            true => id.to_string(),
            false => name,
        };
        rox_i18n::t!(
            key,
            name = name,
            kind = crate::catalog_window::kind_label(kind).to_string()
        )
    };
    let local = |key: &str| named(key, name.unwrap_or(id), kind);

    let (words, act) = match here {
        Here::Ready => return None,
        Here::Missing => match listed {
            Listed::Entry(summary) => (
                named("need-missing", &summary.name, summary.kind),
                Some(Act::Catalog(id.to_string())),
            ),
            Listed::Unlisted => (rox_i18n::t!("need-unlisted", id = id), None),
            Listed::NoIndex => (
                rox_i18n::t!("need-unknown", id = id),
                Some(Act::Catalog(id.to_string())),
            ),
        },
        Here::Off => (local("need-off"), Some(Act::SwitchOn(id.to_string()))),
        Here::NotRunning => (local("need-not-running"), Some(Act::Page(page))),
        Here::Broken => (local("need-broken"), Some(Act::Page(page))),
        Here::NoProgram => (local("need-no-program"), Some(Act::Page(page))),
    };

    Some(Need {
        id: id.to_string(),
        words,
        act,
    })
}

/// What a missing renderer's stopped line says, from the catalog in use.
pub(crate) fn missing(id: &str) -> Need {
    let need = worded(id, true, Here::Missing, None, catalog::listed(id));

    need.unwrap_or_else(|| Need {
        id: id.to_string(),
        words: rox_i18n::t!("need-unknown", id = id),
        act: None,
    })
}

/// A catalog name past this is cut, as the Catalog window cuts it.
const NAME_MAX: usize = 80;

/// Every id a look or an object names that isn't ready, in its order.
/// `renderers` are the ids its render targets and backdrop name.
pub(crate) fn needs(
    requires: &[String],
    renderers: &std::collections::BTreeSet<String>,
) -> Vec<Need> {
    requires
        .iter()
        .filter_map(|id| need(id, renderers.contains(id)))
        .collect()
}

impl Act {
    /// The button's words and icon.
    pub(crate) fn words(&self) -> (SharedString, &'static str) {
        use rox_design::assets::icons;

        match self {
            Act::Catalog(_) => (rox_i18n::t!("need-find"), icons::DOWNLOAD),
            Act::SwitchOn(_) => (rox_i18n::t!("canvas-target-switch-on"), icons::POWER),
            Act::Page(page) if *page == PLUGINS_PAGE => {
                (rox_i18n::t!("need-open-plugins"), icons::SETTINGS)
            }
            Act::Page(_) => (rox_i18n::t!("canvas-target-open-settings"), icons::SETTINGS),
        }
    }

    /// Opens what the button says. None of these approves anything.
    pub(crate) fn run(&self, window: &mut Window, cx: &mut App) {
        match self {
            Act::Catalog(id) => crate::catalog_window::open_package(id, cx),
            Act::SwitchOn(id) => switch_on(id, window, cx),
            Act::Page(page) => rox_panel_api::panel_settings::open_app_page(page, window, cx),
        }
    }
}

/// The package a settings page opened for a Switch On should raise the card
/// for. Taken once, when the page opens.
#[derive(Default)]
struct RequestedCard(Option<String>);

impl Global for RequestedCard {}

/// Opens the settings page that lists `id` with its enable card up. The
/// card's own Switch On is still the only yes.
pub(crate) fn switch_on(id: &str, window: &mut Window, cx: &mut App) {
    let renderer = host::loaded()
        .iter()
        .find(|folder| folder.id == id)
        .is_some_and(host::is_renderer);
    let page = match renderer {
        true => crate::panels::canvas::RENDERERS_PAGE,
        false => PLUGINS_PAGE,
    };

    cx.set_global(RequestedCard(Some(id.to_string())));
    rox_panel_api::panel_settings::open_app_page(page, window, cx);
}

/// Cleared as it's read.
pub(crate) fn requested_card(cx: &mut App) -> Option<String> {
    cx.default_global::<RequestedCard>().0.take()
}

/// The Catalog's Needs row reads these too, with `renderer` from the
/// index's kind when nothing is installed under the id.
pub(crate) fn for_catalog(id: &str, listed_kind: Option<Kind>) -> Option<Need> {
    need(id, listed_kind == Some(Kind::Renderer))
}

/// A need as a confirm draws it: the words, muted like the card's other
/// lines, and its button beside them.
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
        .children(need.act.as_ref().map(|act| button(act, &need.id)))
        .into_any_element()
}

/// The button for what a need offers.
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
        let ext = rox_net::sources::catalog::Kind::ext(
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

        Listed::Entry(Box::new(summary))
    }

    #[test]
    fn a_ready_package_needs_nothing() {
        assert_eq!(
            worded("bars", true, Here::Ready, None, Listed::NoIndex),
            None
        );
    }

    #[test]
    fn a_missing_package_is_named_from_the_catalog_and_found_there() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let need = worded(
            "roxr-bars",
            true,
            Here::Missing,
            None,
            listed("roxr-bars", "Bars", "renderer"),
        )
        .unwrap();
        assert_eq!(
            need.words,
            rox_i18n::t!(
                "need-missing",
                name = "Bars",
                kind = rox_i18n::t!("catalog-kind-renderer").to_string()
            )
        );
        assert!(!need.words.contains("roxr-bars"), "{}", need.words);
        assert_eq!(need.act, Some(Act::Catalog("roxr-bars".into())));

        // The catalog's kind, not the look's guess, names it.
        let need = worded(
            "tones",
            true,
            Here::Missing,
            None,
            listed("tones", "Tones", "plugin"),
        )
        .unwrap();
        assert!(
            need.words
                .contains(rox_i18n::t!("catalog-kind-plugin").as_ref())
        );
    }

    #[test]
    fn an_id_the_catalog_doesnt_list_says_so_and_offers_nothing() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let need = worded("gone", true, Here::Missing, None, Listed::Unlisted).unwrap();
        assert_eq!(need.words, rox_i18n::t!("need-unlisted", id = "gone"));
        assert_eq!(need.act, None);

        // With no index read yet, offline included, the Catalog is still
        // the place to look.
        let need = worded("gone", true, Here::Missing, None, Listed::NoIndex).unwrap();
        assert_eq!(need.words, rox_i18n::t!("need-unknown", id = "gone"));
        assert_eq!(need.act, Some(Act::Catalog("gone".into())));
    }

    #[test]
    fn an_installed_package_thats_off_raises_its_own_card() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let need = worded("bars", true, Here::Off, Some("Bars"), Listed::NoIndex).unwrap();
        assert!(need.words.contains("Bars"), "{}", need.words);
        assert_eq!(need.act, Some(Act::SwitchOn("bars".into())));

        // What only a page can say goes to that page.
        let renderer = worded("bars", true, Here::NoProgram, Some("Bars"), Listed::NoIndex);
        assert_eq!(
            renderer.unwrap().act,
            Some(Act::Page(crate::panels::canvas::RENDERERS_PAGE))
        );
        let plugin = worded(
            "tones",
            false,
            Here::NotRunning,
            Some("Tones"),
            Listed::NoIndex,
        );
        assert_eq!(plugin.unwrap().act, Some(Act::Page(PLUGINS_PAGE)));
    }

    #[test]
    fn a_name_from_the_catalog_is_plain_text() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let need = worded(
            "bars",
            true,
            Here::Missing,
            None,
            listed("bars", "Bars\u{202E}\nfake line", "renderer"),
        )
        .unwrap();
        assert!(!need.words.contains('\u{202E}') && !need.words.contains('\n'));
    }
}
