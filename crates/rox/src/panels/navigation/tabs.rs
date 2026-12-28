//! The view commands on a window without a Navigation: `show_view` and a jump also take the name
//! of a panel held in a tab, a drawer, a popover or a slide, and bring it up. A renamed panel goes
//! by its name and any other by its kind, so a command keeps working in every language.
//!
//! Pickers and lit buttons are drawn from inside a panel, where walking the window would read
//! that panel mid-update and panic. They read a list kept here, taken again after each change to
//! the layout.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{AnyWindowHandle, App, Entity, EntityId, Global, SharedString, Window};
use rox_dock::{DockArea, PanelView, StackPanel, TabPanel};
use rox_panel_api::windows::WorkspaceWindows;

use super::NavigationPanel;
use super::steer;
use crate::composite;
use crate::panel_catalog;

/// Kinds that hold nothing to look at, left out of a picker.
const FILLERS: [&str; 2] = ["spacer", "window controls"];

/// One step down from the window to a panel.
#[derive(Clone)]
enum Step {
    Tab(Entity<TabPanel>, Arc<dyn PanelView>),
    Held(Arc<dyn PanelView>, Arc<dyn PanelView>),
}

impl Step {
    /// Whether this step's panel is the one showing, or None where every one of them shows.
    fn up(&self, cx: &App) -> Option<bool> {
        match self {
            Step::Tab(tabs, panel) => {
                let tabs = tabs.read(cx);
                (tabs.panels().len() > 1).then(|| {
                    tabs.active_panel(cx)
                        .is_some_and(|active| active.view() == panel.view())
                })
            }

            Step::Held(host, child) => composite::shows(host, child, cx),
        }
    }

    fn bring_up(&self, window: &mut Window, cx: &mut App) {
        if self.up(cx) != Some(false) {
            return;
        }

        match self {
            Step::Tab(tabs, panel) => {
                tabs.update(cx, |tabs, cx| tabs.focus_panel(panel, window, cx));
            }

            Step::Held(host, child) => composite::reveal(host, child, window, cx),
        }
    }
}

/// A panel in the window, by what a command can call it.
#[derive(Clone, Debug, PartialEq)]
struct Tab {
    title: Option<SharedString>,
    kind: &'static str,
    /// It's on screen.
    up: bool,
    /// Something can be in front of it, so there's a point in bringing it up.
    covers: bool,
    /// A Navigation's view holds it, and that view has a name of its own.
    in_view: bool,
}

impl Tab {
    fn name(&self) -> SharedString {
        self.title
            .clone()
            .unwrap_or_else(|| SharedString::from(self.kind))
    }

    /// How well `name` fits, best first. A panel that can be covered wins over one that's always
    /// on screen.
    fn fit(&self, name: &str) -> Option<(u8, bool)> {
        let fit = match &self.title {
            Some(title) if title.as_ref() == name => 0,
            None if self.kind == name => 1,
            _ if self.kind == name => 2,
            _ => return None,
        };
        Some((fit, !self.covers))
    }

    fn listed(&self) -> bool {
        let plain = self.title.is_none()
            && (composite::arranges(self.kind) || FILLERS.contains(&self.kind));
        self.covers && !self.in_view && !plain
    }
}

struct Found {
    tab: Tab,
    steps: Vec<Step>,
    panel: Arc<dyn PanelView>,
}

/// Every panel of the window with the way down to it, in the order the docks hold them.
fn found(window: AnyWindowHandle, cx: &App) -> Vec<Found> {
    let Some(workspace) = crate::workspace::workspace_for_handle(window, cx)
        .and_then(|workspace| workspace.upgrade())
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let dock = workspace.read(cx).dock().clone();
    through_dock(&dock, &[], false, &mut out, cx);
    out
}

fn through_dock(
    dock: &Entity<DockArea>,
    steps: &[Step],
    in_view: bool,
    out: &mut Vec<Found>,
    cx: &App,
) {
    let root = dock.read(cx).items().view();
    through_node(&root, steps, in_view, out, cx);
}

fn through_node(
    node: &Arc<dyn PanelView>,
    steps: &[Step],
    in_view: bool,
    out: &mut Vec<Found>,
    cx: &App,
) {
    let view = node.view();
    if let Ok(stack) = view.clone().downcast::<StackPanel>() {
        for child in stack.read(cx).panels() {
            through_node(child, steps, in_view, out, cx);
        }
        return;
    }

    if let Ok(tabs) = view.downcast::<TabPanel>() {
        for panel in tabs.read(cx).panels() {
            let step = Step::Tab(tabs.clone(), panel.clone());
            through_panel(panel, steps, step, in_view, out, cx);
        }
    }
}

fn through_panel(
    panel: &Arc<dyn PanelView>,
    steps: &[Step],
    step: Step,
    in_view: bool,
    out: &mut Vec<Found>,
    cx: &App,
) {
    let mut steps = steps.to_vec();
    steps.push(step);

    let shown: Vec<bool> = steps.iter().filter_map(|step| step.up(cx)).collect();
    let title = panel
        .tab_name(cx)
        .filter(|title| !title.as_ref().trim().is_empty());
    out.push(Found {
        tab: Tab {
            title,
            kind: panel.panel_name(cx),
            up: shown.iter().all(|up| *up),
            covers: !shown.is_empty(),
            in_view,
        },
        steps: steps.clone(),
        panel: panel.clone(),
    });

    let in_view = in_view || panel.view().downcast::<NavigationPanel>().is_ok();
    for (_, dock) in composite::hosted_docks(panel, cx).into_iter().flatten() {
        through_dock(&dock, &steps, in_view, out, cx);
    }
    for child in composite::hosted_children(panel, cx)
        .into_iter()
        .flatten()
        .flatten()
    {
        let step = Step::Held(panel.clone(), child.clone());
        through_panel(&child, &steps, step, in_view, out, cx);
    }
}

/// What came up, for a jump to land in.
pub(super) struct Raised {
    pub(super) panel: Arc<dyn PanelView>,
    /// It was behind something until now.
    pub(super) opening: bool,
}

/// Brings up the panel that goes by `name`. None when the window has no such panel.
pub(super) fn raise(name: &str, window: &mut Window, cx: &mut App) -> Option<Raised> {
    let found = found(window.window_handle(), cx)
        .into_iter()
        .filter_map(|found| Some((found.tab.fit(name)?, found)))
        .min_by_key(|(fit, _)| *fit)
        .map(|(_, found)| found)?;

    bring_up(&found, window, cx);

    Some(Raised {
        opening: !found.tab.up,
        panel: found.panel,
    })
}

/// Brings up the first panel `wanted` takes, one on screen before one behind something. False when
/// the window has none.
pub(crate) fn raise_where(
    wanted: impl Fn(&Arc<dyn PanelView>, &App) -> bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let found = found(window.window_handle(), cx)
        .into_iter()
        .filter(|found| wanted(&found.panel, cx))
        .min_by_key(|found| !found.tab.up);
    let Some(found) = found else {
        return false;
    };

    bring_up(&found, window, cx);
    true
}

fn bring_up(found: &Found, window: &mut Window, cx: &mut App) {
    for step in &found.steps {
        step.bring_up(window, cx);
    }
    refresh(cx);
}

/// A name a view command can take.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Named {
    pub(crate) name: String,
    pub(crate) label: SharedString,
    /// Offered in a picker. The others only stand for a command that already names them.
    pub(crate) offered: bool,
}

impl Named {
    pub(crate) fn view(name: String) -> Named {
        Named {
            label: SharedString::from(name.clone()),
            name,
            offered: true,
        }
    }
}

/// What a view command's argument reads as: a panel kind in the user's language, anything else
/// as it is.
pub(crate) fn label(name: &str) -> SharedString {
    match panel_catalog::def_for(name) {
        Some(def) => rox_i18n::t!(def.label),
        None => SharedString::from(name.to_string()),
    }
}

// ── The list pickers and buttons read ──

#[derive(Default)]
struct Tabs(HashMap<AnyWindowHandle, Vec<Tab>>);

impl Global for Tabs {}

/// Takes the lists again once nothing is being updated, and tells the buttons when one changed.
pub(crate) fn refresh(cx: &mut App) {
    cx.defer(|cx| {
        let open: Vec<AnyWindowHandle> = cx
            .try_global::<WorkspaceWindows>()
            .map(|windows| {
                windows
                    .open
                    .iter()
                    .filter(|w| w.workspace.is_upgradable())
                    .map(|w| w.handle)
                    .collect()
            })
            .unwrap_or_default();

        let lists: HashMap<AnyWindowHandle, Vec<Tab>> = open
            .into_iter()
            .map(|window| {
                let tabs = found(window, cx).into_iter().map(|found| found.tab);
                (window, tabs.collect())
            })
            .collect();
        if cx.try_global::<Tabs>().is_some_and(|tabs| tabs.0 == lists) {
            return;
        }

        cx.set_global(Tabs(lists));
        steer::views_changed(cx);
    });
}

fn held(window: AnyWindowHandle, cx: &App) -> &[Tab] {
    cx.try_global::<Tabs>()
        .and_then(|tabs| tabs.0.get(&window))
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// The names of the panels on screen, by title and by kind.
pub(super) fn showing(window: AnyWindowHandle, cx: &App) -> Vec<SharedString> {
    held(window, cx)
        .iter()
        .filter(|tab| tab.up)
        .flat_map(|tab| tab.title.clone().into_iter().chain([tab.kind.into()]))
        .collect()
}

/// The panels a view command can name in `window`, added to the `views` it has.
pub(super) fn add_names(window: AnyWindowHandle, views: &mut Vec<Named>, cx: &App) {
    add(held(window, cx), views);
}

fn add(tabs: &[Tab], names: &mut Vec<Named>) {
    for tab in tabs {
        let name = tab.name();
        let label = match tab.title {
            Some(_) => name.clone(),
            None => label(&name),
        };

        // Two that read the same are one choice, and a command picks the best fit itself.
        let taken = names
            .iter()
            .any(|held| held.offered && (held.label == label || held.name == name.as_ref()));
        names.push(Named {
            name: name.to_string(),
            label,
            offered: tab.listed() && !taken,
        });
    }
}

/// Panels a jump names are followed by id.
pub(super) fn ids(raised: &Raised, cx: &App) -> Vec<EntityId> {
    steer::panels_under(&raised.panel, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(title: Option<&str>, kind: &'static str) -> Tab {
        Tab {
            title: title.map(|title| title.to_string().into()),
            kind,
            up: false,
            covers: true,
            in_view: false,
        }
    }

    #[test]
    fn a_title_fits_before_a_kind_and_a_renamed_panel_still_answers_to_its_kind() {
        let fits = |tab: Tab| tab.fit("library");

        assert!(fits(tab(Some("library"), "queue")) < fits(tab(None, "library")));
        assert!(fits(tab(None, "library")) < fits(tab(Some("LIB"), "library")));
        assert!(fits(tab(Some("LIB"), "queue")).is_none());

        let always = Tab {
            covers: false,
            ..tab(None, "library")
        };
        assert!(fits(tab(None, "library")) < fits(always));
    }

    #[test]
    fn a_picker_offers_the_panels_something_can_cover_once_each() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let tabs = [
            tab(None, "library"),
            tab(None, "library"),
            tab(Some("Lyrics"), "lyrics"),
            tab(Some("Art"), "group"),
            tab(None, "group"),
            Tab {
                covers: false,
                ..tab(None, "volume")
            },
            Tab {
                in_view: true,
                ..tab(None, "queue")
            },
        ];
        let mut names = vec![Named::view("Lyrics".into())];
        add(&tabs, &mut names);

        let offered: Vec<(&str, &str)> = names
            .iter()
            .filter(|named| named.offered)
            .map(|named| (named.name.as_str(), named.label.as_ref()))
            .collect();
        assert_eq!(
            offered,
            [("Lyrics", "Lyrics"), ("library", "Library"), ("Art", "Art")]
        );
        assert!(names.iter().any(|named| named.name == "queue"));
    }
}
