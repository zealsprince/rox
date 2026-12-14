//! The panels an app arranges others in hold children the dock never sees, so the app tells the
//! dock how to look inside one and how to bring a held panel up.

use std::sync::Arc;

use gpui::{App, Global, Window};

use crate::PanelView;

/// Lists what `panel` holds, empty for a panel that holds none.
pub type HeldIn = fn(&Arc<dyn PanelView>, &App) -> Vec<Arc<dyn PanelView>>;

/// Brings `child` up inside `host`, such as a slide moving to it.
pub type Reveal = fn(&Arc<dyn PanelView>, &Arc<dyn PanelView>, &mut Window, &mut App);

#[derive(Clone, Copy)]
struct Arranged {
    held_in: HeldIn,
    reveal: Reveal,
}

impl Global for Arranged {}

/// Lets a search by name look inside arrangements and bring what it finds into view.
pub fn on_arranged(cx: &mut App, held_in: HeldIn, reveal: Reveal) {
    cx.set_global(Arranged { held_in, reveal });
}

/// Arrangements nest a few deep; this only stops a cycle from spinning.
const DEEPEST: usize = 16;

/// The way down from `panel` to a held panel named `name`: each arrangement's child in turn,
/// the found panel last. A child named `name` wins over one held deeper.
pub(crate) fn path_to(
    panel: &Arc<dyn PanelView>,
    name: &str,
    cx: &App,
) -> Option<Vec<Arc<dyn PanelView>>> {
    let arranged = *cx.try_global::<Arranged>()?;
    walk(arranged, panel, name, 0, cx)
}

fn walk(
    arranged: Arranged,
    panel: &Arc<dyn PanelView>,
    name: &str,
    depth: usize,
    cx: &App,
) -> Option<Vec<Arc<dyn PanelView>>> {
    if depth >= DEEPEST {
        return None;
    }

    let held = (arranged.held_in)(panel, cx);
    if let Some(found) = held.iter().find(|child| child.panel_name(cx) == name) {
        return Some(vec![found.clone()]);
    }

    held.iter().find_map(|child| {
        let mut path = walk(arranged, child, name, depth + 1, cx)?;
        path.insert(0, child.clone());
        Some(path)
    })
}

/// Brings each step of `path` up in the one before it, from the outside in.
pub(crate) fn reveal_path(path: &[Arc<dyn PanelView>], window: &mut Window, cx: &mut App) {
    let Some(arranged) = cx.try_global::<Arranged>().copied() else {
        return;
    };

    for pair in path.windows(2) {
        (arranged.reveal)(&pair[0], &pair[1], window, cx);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::{
        AppContext as _, Axis, Context, Entity, EntityId, EventEmitter, FocusHandle, Focusable,
        IntoElement, Render, TestAppContext, div,
    };

    use super::*;
    use crate::{DockArea, DockItem, Panel, PanelEvent};

    /// A leaf, or an arrangement standing in for one of the app's, by the name it carries.
    struct Held {
        name: &'static str,
        kids: Vec<Arc<dyn PanelView>>,
        focus: FocusHandle,
    }

    impl EventEmitter<PanelEvent> for Held {}

    impl Focusable for Held {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Render for Held {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    impl Panel for Held {
        fn panel_name(&self) -> &'static str {
            self.name
        }
    }

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    thread_local! {
        static REVEALED: RefCell<Vec<(EntityId, EntityId)>> = const { RefCell::new(Vec::new()) };
    }

    fn held(name: &'static str, kids: Vec<Arc<dyn PanelView>>, cx: &mut App) -> Arc<dyn PanelView> {
        Arc::new(cx.new(|cx| Held {
            name,
            kids,
            focus: cx.focus_handle(),
        }))
    }

    fn install(cx: &mut App) {
        on_arranged(
            cx,
            |panel, cx| {
                panel
                    .view()
                    .downcast::<Held>()
                    .map(|held| held.read(cx).kids.clone())
                    .unwrap_or_default()
            },
            |host, child, _, _| {
                REVEALED.with(|revealed| {
                    revealed
                        .borrow_mut()
                        .push((host.view().entity_id(), child.view().entity_id()))
                });
            },
        );
    }

    /// A dock of one tab group per entry, side by side.
    fn area(
        groups: Vec<Vec<Arc<dyn PanelView>>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<DockArea> {
        let area = cx.new(|cx| DockArea::new("area", None, window, cx));
        let weak = area.downgrade();
        let items = groups
            .into_iter()
            .map(|panels| DockItem::tabs(panels, &weak, window, cx))
            .collect();
        let center = DockItem::split(Axis::Horizontal, items, &weak, window, cx);
        area.update(cx, |area, cx| area.set_center(center, window, cx));
        area
    }

    fn id(panel: &Arc<dyn PanelView>) -> EntityId {
        panel.view().entity_id()
    }

    #[gpui::test]
    fn a_name_search_finds_a_panel_inside_a_navigation_a_slide_and_nested_ones(
        cx: &mut TestAppContext,
    ) {
        let window = cx.add_window(|_, _| Host);
        window
            .update(cx, |_, window, cx| {
                install(cx);

                let queue = held("queue", vec![], cx);
                let navigation = held(
                    "navigation",
                    vec![held("library", vec![], cx), queue.clone()],
                    cx,
                );
                let dock = area(
                    vec![vec![held("volume", vec![], cx), navigation.clone()]],
                    window,
                    cx,
                );
                let found = dock
                    .read(cx)
                    .panel_named("queue", cx)
                    .expect("in the navigation");
                assert_eq!(id(&found), id(&queue));

                let search = held("search", vec![], cx);
                let slide = held(
                    "slide",
                    vec![held("lyrics", vec![], cx), search.clone()],
                    cx,
                );
                let dock = area(vec![vec![slide]], window, cx);
                let found = dock
                    .read(cx)
                    .panel_named("search", cx)
                    .expect("in the slide");
                assert_eq!(id(&found), id(&search));

                let deep = held("history", vec![], cx);
                let inner = held("slide", vec![deep.clone()], cx);
                let group = held("group", vec![held("volume", vec![], cx), inner], cx);
                let outer = held("navigation", vec![group], cx);
                let dock = area(vec![vec![outer]], window, cx);
                let found = dock
                    .read(cx)
                    .panel_named("history", cx)
                    .expect("three deep");
                assert_eq!(id(&found), id(&deep));

                assert!(dock.read(cx).panel_named("milkdrop", cx).is_none());
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_panel_in_a_tab_group_wins_over_one_held_in_an_earlier_group(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        window
            .update(cx, |_, window, cx| {
                install(cx);

                let held_queue = held("queue", vec![], cx);
                let navigation = held("navigation", vec![held_queue], cx);
                let docked = held("queue", vec![], cx);
                let dock = area(vec![vec![navigation], vec![docked.clone()]], window, cx);

                let found = dock.read(cx).panel_named("queue", cx).expect("found");
                assert_eq!(
                    id(&found),
                    id(&docked),
                    "the search as it ran before arrangements"
                );
            })
            .unwrap();
    }

    #[gpui::test]
    fn focusing_a_held_panel_brings_each_host_up_from_the_outside_in(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        window
            .update(cx, |_, window, cx| {
                install(cx);
                REVEALED.with(|revealed| revealed.borrow_mut().clear());

                let queue = held("queue", vec![], cx);
                let slide = held("slide", vec![held("volume", vec![], cx), queue.clone()], cx);
                let navigation = held(
                    "navigation",
                    vec![held("library", vec![], cx), slide.clone()],
                    cx,
                );
                let dock = area(
                    vec![vec![held("volume", vec![], cx), navigation.clone()]],
                    window,
                    cx,
                );

                let focused =
                    dock.update(cx, |dock, cx| dock.focus_panel_named("queue", window, cx));
                assert!(focused);

                let revealed = REVEALED.with(|revealed| revealed.borrow().clone());
                assert_eq!(
                    revealed,
                    [(id(&navigation), id(&slide)), (id(&slide), id(&queue))]
                );
                assert!(
                    queue.focus_handle(cx).is_focused(window),
                    "the found panel takes focus"
                );
            })
            .unwrap();
    }

    #[gpui::test]
    fn without_the_hook_a_search_sees_only_tab_groups(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        window
            .update(cx, |_, window, cx| {
                let navigation = held("navigation", vec![held("queue", vec![], cx)], cx);
                let dock = area(vec![vec![navigation]], window, cx);
                assert!(dock.read(cx).panel_named("queue", cx).is_none());
                assert!(dock.read(cx).panel_named("navigation", cx).is_some());
            })
            .unwrap();
    }
}
