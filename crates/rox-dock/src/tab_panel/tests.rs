use super::*;
use crate::{DockEvent, DockItem, register_panel};
use gpui::{AnyWeakEntity, Axis, point, size};

#[test]
fn a_move_is_flagged_only_while_it_runs() {
    assert!(!panel_moving());
    let inside = while_moving(|| while_moving(panel_moving) && panel_moving());
    assert!(inside, "set inside, nested or not");
    assert!(!panel_moving(), "cleared after");
}

fn bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
    Bounds {
        origin: point(px(x), px(y)),
        size: size(px(w), px(h)),
    }
}

#[test]
fn placement_center_merges_into_tabs() {
    let b = bounds(0., 0., 400., 400.);

    assert_eq!(TabPanel::placement_for(point(px(200.), px(200.)), b), None);
}

#[test]
fn placement_edges_pick_their_side() {
    let b = bounds(0., 0., 400., 400.);

    assert_eq!(
        TabPanel::placement_for(point(px(20.), px(200.)), b),
        Some(Placement::Left)
    );
    assert_eq!(
        TabPanel::placement_for(point(px(380.), px(200.)), b),
        Some(Placement::Right)
    );

    assert_eq!(
        TabPanel::placement_for(point(px(200.), px(5.)), b),
        Some(Placement::Top)
    );
    assert_eq!(
        TabPanel::placement_for(point(px(200.), px(395.)), b),
        Some(Placement::Bottom)
    );
}

#[test]
fn placement_band_is_capped_on_tall_panels() {
    let b = bounds(0., 0., 400., 2000.);
    let p = TabPanel::placement_for(point(px(200.), px(100.)), b);
    assert!(p == Some(Placement::Left) || p == Some(Placement::Right));

    assert_eq!(
        TabPanel::placement_for(point(px(200.), px(30.)), b),
        Some(Placement::Top)
    );
}

#[test]
fn placement_uses_a_quarter_band_on_short_panels() {
    let b = bounds(0., 0., 400., 120.);
    assert_eq!(
        TabPanel::placement_for(point(px(200.), px(10.)), b),
        Some(Placement::Top)
    );
}

#[test]
fn placement_degenerate_bounds_never_split() {
    assert_eq!(
        TabPanel::placement_for(point(px(0.), px(0.)), bounds(0., 0., 0., 0.)),
        None
    );
    assert_eq!(
        TabPanel::placement_for(point(px(0.), px(0.)), bounds(0., 0., 400., 0.)),
        None
    );
}

struct Leaf(FocusHandle);

impl EventEmitter<PanelEvent> for Leaf {}

impl Focusable for Leaf {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.0.clone()
    }
}

impl Render for Leaf {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Panel for Leaf {
    fn panel_name(&self) -> &'static str {
        "Leaf"
    }
}

struct Host;

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn area_of(
    leaves: usize,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<DockArea>, Entity<TabPanel>) {
    let (area, mut groups) = area_with(&[leaves], window, cx);
    (area, groups.remove(0))
}

fn area_with(
    counts: &[usize],
    window: &mut Window,
    cx: &mut App,
) -> (Entity<DockArea>, Vec<Entity<TabPanel>>) {
    let area = cx.new(|cx| DockArea::new("area", None, window, cx));
    let weak = area.downgrade();
    let mut items = Vec::new();
    let mut groups = Vec::new();

    for &leaves in counts {
        let panels = (0..leaves)
            .map(|_| Arc::new(cx.new(|cx| Leaf(cx.focus_handle()))) as Arc<dyn PanelView>)
            .collect();
        let tabs = DockItem::tabs(panels, &weak, window, cx);
        let DockItem::Tabs { view, .. } = &tabs else {
            unreachable!();
        };
        groups.push(view.clone());
        items.push(tabs);
    }

    let center = DockItem::split(Axis::Vertical, items, &weak, window, cx);
    area.update(cx, |area, cx| area.set_center(center, window, cx));
    (area, groups)
}

fn nest(area: &Entity<DockArea>, cx: &mut App) {
    let host = cx.new(|_| Host).entity_id();
    area.update(cx, |area, cx| area.set_nested(host, cx));
}

fn root_children(area: &Entity<DockArea>, cx: &App) -> Vec<Arc<dyn PanelView>> {
    let DockItem::Split { view, .. } = area.read(cx).items() else {
        unreachable!("the test areas have a split at the root");
    };
    view.read(cx).panels.to_vec()
}

fn holds(children: &[Arc<dyn PanelView>], group: &Entity<TabPanel>) -> bool {
    children
        .iter()
        .any(|child| child.view().entity_id() == group.entity_id())
}

#[gpui::test]
fn a_nested_area_keeps_its_last_group_when_the_last_tab_leaves(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (_areas, grid, from, to) = window
        .update(cx, |_, window, cx| {
            let (grid, from) = area_of(1, window, cx);
            nest(&grid, cx);
            let (other, to) = area_of(1, window, cx);
            ((grid.clone(), other), grid, from, to)
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, window, cx| {
            let panel = from.read(cx).panels[0].clone();
            let drag = DragPanel::new(panel, from.clone());
            to.update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx));
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, _, cx| {
            assert!(from.read(cx).panels.is_empty());
            assert!(from.read(cx).keeps_place(cx));
            assert!(holds(&root_children(&grid, cx), &from));
            assert_eq!(to.read(cx).panels.len(), 2);

            let dump = grid.read(cx).dump(cx);
            assert!(matches!(dump.center.info, PanelInfo::Stack { .. }));
            assert_eq!(dump.center.children.len(), 1);
            let group = &dump.center.children[0];
            assert!(matches!(group.info, PanelInfo::Tabs { .. }));
            assert!(group.children.is_empty());
        })
        .unwrap();
}

#[gpui::test]
fn a_tab_dropped_on_a_kept_group_fills_it_and_can_leave_again(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (_areas, grid, kept, other) = window
        .update(cx, |_, window, cx| {
            let (grid, kept) = area_of(0, window, cx);
            nest(&grid, cx);
            let (outside, other) = area_of(2, window, cx);
            ((grid.clone(), outside), grid, kept, other)
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, window, cx| {
            let panel = other.read(cx).panels[0].clone();
            let drag = DragPanel::new(panel, other.clone());
            kept.update(cx, |kept, cx| {
                kept.will_split_placement = Some(Placement::Left);
                kept.on_drop(&drag, None, true, window, cx);
            });
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, _, cx| {
            assert_eq!(kept.read(cx).panels.len(), 1);
            assert_eq!(root_children(&grid, cx).len(), 1);
            assert!(holds(&root_children(&grid, cx), &kept));
        })
        .unwrap();

    window
        .update(cx, |_, window, cx| {
            let panel = kept.read(cx).panels[0].clone();
            let drag = DragPanel::new(panel, kept.clone());
            other.update(cx, |other, cx| other.on_drop(&drag, None, true, window, cx));
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, _, cx| {
            assert!(kept.read(cx).keeps_place(cx));
            assert!(holds(&root_children(&grid, cx), &kept));
            assert_eq!(other.read(cx).panels.len(), 2);
        })
        .unwrap();
}

#[gpui::test]
fn a_nested_area_drops_an_emptied_group_that_has_a_sibling(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (grid, groups) = window
        .update(cx, |_, window, cx| {
            let (grid, groups) = area_with(&[1, 1], window, cx);
            nest(&grid, cx);
            (grid, groups)
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, window, cx| {
            let panel = groups[0].read(cx).panels[0].clone();
            let drag = DragPanel::new(panel, groups[0].clone());
            groups[1].update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx));
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, _, cx| {
            let children = root_children(&grid, cx);
            assert_eq!(children.len(), 1);
            assert!(holds(&children, &groups[1]));
            assert_eq!(groups[1].read(cx).panels.len(), 2);
        })
        .unwrap();
}

#[gpui::test]
fn a_window_area_still_drops_its_group_when_the_last_tab_closes(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (area, group) = window
        .update(cx, |_, window, cx| area_of(1, window, cx))
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, window, cx| {
            let panel = group.read(cx).panels[0].clone();
            group.update(cx, |group, cx| group.remove_panel(panel, window, cx));
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, _, cx| {
            assert!(!group.read(cx).keeps_place(cx));
            assert!(root_children(&area, cx).is_empty());
        })
        .unwrap();
}

#[gpui::test]
fn a_nested_area_docking_its_last_tab_at_its_edge_keeps_one_group(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (grid, group) = window
        .update(cx, |_, window, cx| {
            let (grid, group) = area_of(1, window, cx);
            nest(&grid, cx);
            (grid, group)
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, window, cx| {
            let panel = group.read(cx).panels[0].clone();
            let chip = cx.new(|_| DragPanel::new(panel.clone(), group.clone()));
            let drag = MiddleDrag {
                panel,
                source: group.downgrade(),
                chip,
                position: point(px(0.), px(0.)),
                button: MouseButton::Middle,
            };
            grid.update(cx, |grid, cx| {
                grid.dock_at_root(drag, Placement::Top, window, cx)
            });
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, _, cx| {
            let children = root_children(&grid, cx);
            assert_eq!(children.len(), 1);
            assert!(!holds(&children, &group));
        })
        .unwrap();
}

#[gpui::test]
fn an_empty_nested_dump_restores_to_a_group_that_keeps_its_place(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (_areas, restored) = window
        .update(cx, |_, window, cx| {
            let (saved, _) = area_of(0, window, cx);
            nest(&saved, cx);
            let dump = saved.read(cx).dump(cx);

            let restored = cx.new(|cx| DockArea::new("restored", None, window, cx));
            nest(&restored, cx);
            let center = dump.center.to_item(restored.downgrade(), window, cx);
            restored.update(cx, |area, cx| area.set_center(center, window, cx));
            ((saved, restored.clone()), restored)
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, _, cx| {
            let children = root_children(&restored, cx);
            assert_eq!(children.len(), 1);
            let group = children[0]
                .view()
                .downcast::<TabPanel>()
                .expect("the root holds a tab group");
            assert!(group.read(cx).keeps_place(cx));
        })
        .unwrap();
}

#[gpui::test]
fn a_tab_dropped_into_another_area_is_reported_by_both(cx: &mut gpui::TestAppContext) {
    use std::cell::RefCell;

    let window = cx.add_window(|_, _| Host);
    let seen: Rc<RefCell<Vec<&'static str>>> = Rc::default();

    let (_areas, from, to, _subscriptions) = window
        .update(cx, |_, window, cx| {
            let (a, from) = area_of(2, window, cx);
            let (b, to) = area_of(1, window, cx);
            let subscriptions = [(&a, "a"), (&b, "b")].map(|(area, name)| {
                let seen = seen.clone();
                cx.subscribe(area, move |_, _, event: &DockEvent, _| {
                    if matches!(event, DockEvent::LayoutChanged) {
                        seen.borrow_mut().push(name);
                    }
                })
            });
            ((a, b), from, to, subscriptions)
        })
        .unwrap();
    cx.run_until_parked();
    seen.borrow_mut().clear();

    window
        .update(cx, |_, window, cx| {
            let panel = from.read(cx).panels[1].clone();
            let drag = DragPanel::new(panel, from.clone());
            to.update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx));
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, _, cx| {
            assert_eq!(from.read(cx).panels.len(), 1);
            assert_eq!(to.read(cx).panels.len(), 2);
        })
        .unwrap();
    let seen = seen.borrow();
    assert!(
        seen.contains(&"a"),
        "the source area never reported: {seen:?}"
    );
    assert!(
        seen.contains(&"b"),
        "the target area never reported: {seen:?}"
    );
}

#[gpui::test]
fn a_panel_the_tree_was_built_with_is_dropped_when_it_closes(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (area, groups) = window
        .update(cx, |_, window, cx| area_with(&[2, 1], window, cx))
        .unwrap();
    cx.run_until_parked();
    let mut groups = groups.into_iter();
    let (from, to) = (groups.next().unwrap(), groups.next().unwrap());

    let (closed, moved) = window
        .update(cx, |_, window, cx| {
            let closed = from.read(cx).panels[0].clone();
            let weak = closed.view().downgrade();
            from.update(cx, |from, cx| from.remove_panel(closed, window, cx));
            (weak, from.read(cx).panels[0].view().downgrade())
        })
        .unwrap();
    cx.run_until_parked();
    assert!(closed.upgrade().is_none(), "a closed panel is still alive");

    window
        .update(cx, |_, window, cx| {
            let panel = from.read(cx).panels[0].clone();
            let drag = DragPanel::new(panel, from.clone());
            to.update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx));
        })
        .unwrap();
    let emptied = from.downgrade();
    drop(from);
    cx.run_until_parked();

    window
        .update(cx, |_, _, cx| {
            assert!(moved.upgrade().is_some());
            assert_eq!(to.read(cx).panels.len(), 2);
            assert_eq!(root_children(&area, cx).len(), 1);
        })
        .unwrap();
    assert!(
        emptied.upgrade().is_none(),
        "an emptied group is still alive"
    );
}

#[gpui::test]
fn a_restored_panel_is_dropped_when_it_closes(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (_areas, group) = window
        .update(cx, |_, window, cx| {
            register_panel(cx, "Leaf", |_, _, _, _, cx| {
                Box::new(cx.new(|cx| Leaf(cx.focus_handle())))
            });
            let (saved, _) = area_with(&[2, 1], window, cx);
            let dump = saved.read(cx).dump(cx);

            let restored = cx.new(|cx| DockArea::new("restored", None, window, cx));
            restored
                .update(cx, |area, cx| area.load(dump, window, cx))
                .unwrap();
            let group = root_children(&restored, cx)[0]
                .view()
                .downcast::<TabPanel>()
                .expect("the root holds tab groups");
            ((saved, restored), group)
        })
        .unwrap();
    cx.run_until_parked();

    let closed = window
        .update(cx, |_, window, cx| {
            assert_eq!(group.read(cx).panels.len(), 2);
            let closed = group.read(cx).panels[0].clone();
            let weak = closed.view().downgrade();
            group.update(cx, |group, cx| group.remove_panel(closed, window, cx));
            weak
        })
        .unwrap();
    cx.run_until_parked();
    assert!(
        closed.upgrade().is_none(),
        "a closed restored panel is still alive"
    );
}

struct Note(FocusHandle, u32);

impl EventEmitter<PanelEvent> for Note {}

impl Focusable for Note {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.0.clone()
    }
}

impl Render for Note {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Panel for Note {
    fn panel_name(&self) -> &'static str {
        "Note"
    }

    fn dump(&self, _: &App) -> PanelState {
        let mut state = PanelState::new(self);
        state.info = PanelInfo::panel(serde_json::json!(self.1));
        state
    }
}

fn note(n: u32, cx: &mut App) -> Arc<dyn PanelView> {
    Arc::new(cx.new(|cx| Note(cx.focus_handle(), n)))
}

fn note_of(panel: &Arc<dyn PanelView>, cx: &App) -> Option<u32> {
    let note = panel.view().downcast::<Note>().ok()?;
    Some(note.read(cx).1)
}

fn notes(group: &Entity<TabPanel>, cx: &App) -> Vec<Option<u32>> {
    group
        .read(cx)
        .panels
        .iter()
        .map(|panel| note_of(panel, cx))
        .collect()
}

type Log = std::rc::Rc<std::cell::RefCell<Vec<crate::Closed>>>;

fn record_closes(cx: &mut App) -> Log {
    register_panel(cx, "Note", |_, _, info, _, cx| {
        let n = match info {
            PanelInfo::Panel(value) => value.as_u64().unwrap_or(0) as u32,
            _ => 0,
        };
        Box::new(cx.new(|cx| Note(cx.focus_handle(), n)))
    });
    let log = Log::default();
    let sink = log.clone();
    crate::on_panel_closed(cx, move |closed, _| sink.borrow_mut().push(closed));
    log
}

fn note_area(
    counts: &[usize],
    window: &mut Window,
    cx: &mut App,
) -> (Entity<DockArea>, Vec<Entity<TabPanel>>) {
    let area = cx.new(|cx| DockArea::new("notes", None, window, cx));
    let weak = area.downgrade();
    let mut items = Vec::new();
    let mut groups = Vec::new();
    let mut n = 0;

    for &count in counts {
        let panels = (0..count)
            .map(|_| {
                n += 1;
                note(n, cx)
            })
            .collect();
        let tabs = DockItem::tabs(panels, &weak, window, cx);
        let DockItem::Tabs { view, .. } = &tabs else {
            unreachable!();
        };
        groups.push(view.clone());
        items.push(tabs);
    }

    let center = DockItem::split(Axis::Vertical, items, &weak, window, cx);
    area.update(cx, |area, cx| area.set_center(center, window, cx));
    (area, groups)
}

fn root_split(area: &Entity<DockArea>, cx: &App) -> Entity<StackPanel> {
    let DockItem::Split { view, .. } = area.read(cx).items() else {
        unreachable!("the test areas have a split at the root");
    };
    view.clone()
}

#[gpui::test]
fn a_closed_tab_comes_back_at_its_index_with_its_config(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (log, _area, group) = window
        .update(cx, |_, window, cx| {
            let log = record_closes(cx);
            let (area, mut groups) = note_area(&[3], window, cx);
            (log, area, groups.remove(0))
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, window, cx| {
            let middle = group.read(cx).panels[1].clone();
            group.update(cx, |group, cx| group.remove_panel(middle, window, cx));
        })
        .unwrap();
    cx.run_until_parked();

    let closed = log.borrow_mut().pop().expect("the close was recorded");
    assert_eq!(closed.panel_name(), "Note");

    window
        .update(cx, |_, window, cx| {
            assert_eq!(notes(&group, cx), [Some(1), Some(3)]);
            let placed = closed.restore(window, cx).ok();
            assert_eq!(placed, Some(crate::Placed::Exact));
            assert_eq!(notes(&group, cx), [Some(1), Some(2), Some(3)]);
            assert_eq!(
                group.read(cx).active_ix,
                1,
                "the restored tab is the shown one"
            );
        })
        .unwrap();
}

#[gpui::test]
fn the_close_panel_action_records_like_any_close(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (log, _area, group) = window
        .update(cx, |_, window, cx| {
            let log = record_closes(cx);
            let (area, mut groups) = note_area(&[2], window, cx);
            (log, area, groups.remove(0))
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, window, cx| {
            group.update(cx, |group, cx| {
                group.set_active_ix(0, window, cx);
                group.on_action_close_panel(&ClosePanel, window, cx)
            });
        })
        .unwrap();
    cx.run_until_parked();

    let closed = log
        .borrow_mut()
        .pop()
        .expect("the action's close was recorded");
    window
        .update(cx, |_, window, cx| {
            assert_eq!(notes(&group, cx), [Some(2)]);
            closed.restore(window, cx).ok();
            assert_eq!(notes(&group, cx), [Some(1), Some(2)]);
        })
        .unwrap();
}

#[gpui::test]
fn a_last_tab_brings_back_its_group_and_the_split_shares(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (log, area, groups) = window
        .update(cx, |_, window, cx| {
            let log = record_closes(cx);
            let (area, groups) = note_area(&[1, 1, 1], window, cx);
            (log, area, groups)
        })
        .unwrap();
    cx.run_until_parked();

    let shares = window
        .update(cx, |_, window, cx| {
            let split = root_split(&area, cx);
            let set = crate::resizable::Shares::of(&[px(100.), px(250.), px(400.)]);
            split.update(cx, |split, cx| split.restore_shares(&set, cx));
            let shares = split.read(cx).shares(cx);

            let only = groups[1].read(cx).panels[0].clone();
            groups[1].update(cx, |group, cx| group.remove_panel(only, window, cx));
            shares
        })
        .unwrap();
    cx.run_until_parked();

    let closed = log.borrow_mut().pop().expect("the close was recorded");
    window
        .update(cx, |_, window, cx| {
            assert_eq!(root_children(&area, cx).len(), 2, "the emptied group left");
            assert_eq!(closed.restore(window, cx).ok(), Some(crate::Placed::Exact));

            let children = root_children(&area, cx);
            assert_eq!(children.len(), 3);
            let back = children[1].view().downcast::<TabPanel>().unwrap();
            assert_eq!(notes(&back, cx), [Some(2)]);
            assert_eq!(root_split(&area, cx).read(cx).shares(cx), shares);
        })
        .unwrap();
}

#[gpui::test]
fn splits_that_emptied_with_the_panel_come_back_too(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (log, area, inner_group) = window
        .update(cx, |_, window, cx| {
            let log = record_closes(cx);
            let area = cx.new(|cx| DockArea::new("nested", None, window, cx));
            let weak = area.downgrade();
            let top = DockItem::tabs(vec![note(1, cx)], &weak, window, cx);
            let inner = DockItem::tabs(vec![note(2, cx)], &weak, window, cx);
            let DockItem::Tabs {
                view: inner_group, ..
            } = &inner
            else {
                unreachable!();
            };
            let inner_group = inner_group.clone();
            let row = DockItem::split(Axis::Horizontal, vec![inner], &weak, window, cx);
            let center = DockItem::split(Axis::Vertical, vec![top, row], &weak, window, cx);
            area.update(cx, |area, cx| area.set_center(center, window, cx));
            (log, area, inner_group)
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, window, cx| {
            let only = inner_group.read(cx).panels[0].clone();
            inner_group.update(cx, |group, cx| group.remove_panel(only, window, cx));
        })
        .unwrap();
    cx.run_until_parked();

    let closed = log.borrow_mut().pop().expect("the close was recorded");
    window
        .update(cx, |_, window, cx| {
            assert_eq!(
                root_children(&area, cx).len(),
                1,
                "the row went with its group"
            );
            assert_eq!(closed.restore(window, cx).ok(), Some(crate::Placed::Exact));
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, _, cx| {
            let children = root_children(&area, cx);
            assert_eq!(children.len(), 2);
            let row = children[1]
                .view()
                .downcast::<StackPanel>()
                .expect("a split");
            assert_eq!(row.read(cx).axis, Axis::Horizontal);
            let group = row.read(cx).panels[0]
                .view()
                .downcast::<TabPanel>()
                .unwrap();
            assert_eq!(notes(&group, cx), [Some(2)]);
        })
        .unwrap();
}

#[gpui::test]
fn a_restore_after_the_layout_changed_goes_near_or_hands_it_back(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (log, area, group) = window
        .update(cx, |_, window, cx| {
            let log = record_closes(cx);
            let (area, mut groups) = note_area(&[3], window, cx);
            (log, area, groups.remove(0))
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, window, cx| {
            for ix in [2, 0] {
                let panel = group.read(cx).panels[ix].clone();
                group.update(cx, |group, cx| group.remove_panel(panel, window, cx));
            }
        })
        .unwrap();
    cx.run_until_parked();

    let (first, second) = {
        let mut log = log.borrow_mut();
        (log.remove(0), log.remove(0))
    };
    window
        .update(cx, |_, window, cx| {
            assert_eq!(first.restore(window, cx).ok(), Some(crate::Placed::Nearby));
            assert_eq!(notes(&group, cx), [Some(2), Some(3)]);

            let center = DockItem::tabs(vec![note(9, cx)], &area.downgrade(), window, cx);
            area.update(cx, |area, cx| area.set_center(center, window, cx));

            match second.restore(window, cx) {
                Err(panel) => assert_eq!(note_of(&panel, cx), Some(1)),
                Ok(placed) => panic!("placed {placed:?} into a tree it no longer has"),
            }
        })
        .unwrap();
}

#[gpui::test]
fn moves_and_swaps_record_nothing(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let (log, _area, group) = window
        .update(cx, |_, window, cx| {
            let log = record_closes(cx);
            let (area, mut groups) = note_area(&[3], window, cx);
            (log, area, groups.remove(0))
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, window, cx| {
            let moved = group.read(cx).panels[0].clone();
            group.update(cx, |group, cx| group.move_panel_out(moved, window, cx));
            let swapped = group.read(cx).panels[0].clone();
            crate::unrecorded(|| {
                group.update(cx, |group, cx| group.remove_panel(swapped, window, cx))
            });
        })
        .unwrap();
    cx.run_until_parked();

    assert!(log.borrow().is_empty());
}

gpui::actions!(dock_test, [EscapeReached]);

fn in_flight(area: &Entity<DockArea>, from: &Entity<TabPanel>, button: MouseButton, cx: &mut App) {
    let panel = from.read(cx).panels[0].clone();
    let chip = cx.new(|_| DragPanel::new(panel.clone(), from.clone()));
    let drag = MiddleDrag {
        panel,
        source: from.downgrade(),
        chip,
        position: point(px(10.), px(10.)),
        button,
    };
    area.update(cx, |area, cx| area.start_middle_drag(drag, cx));
}

#[gpui::test]
fn escape_ends_a_middle_or_alt_drag_and_moves_nothing(cx: &mut gpui::TestAppContext) {
    let reached = Rc::new(Cell::new(0));
    cx.update(|cx| {
        crate::init(cx);
        cx.bind_keys([gpui::KeyBinding::new("escape", EscapeReached, None)]);
        let reached = reached.clone();
        cx.on_action(move |_: &EscapeReached, _| reached.set(reached.get() + 1));
    });

    let window = cx.add_window(|_, _| Host);
    let (log, area, groups) = window
        .update(cx, |_, window, cx| {
            let log = record_closes(cx);
            let (area, groups) = note_area(&[2, 1], window, cx);
            (log, area, groups)
        })
        .unwrap();
    cx.run_until_parked();
    let before = window
        .update(cx, |_, _, cx| {
            serde_json::to_value(area.read(cx).dump(cx)).unwrap()
        })
        .unwrap();

    // An Alt drag is a left-button drag with Alt still held when Escape lands.
    for (button, keys) in [
        (MouseButton::Middle, "escape"),
        (MouseButton::Left, "alt-escape"),
    ] {
        window
            .update(cx, |_, _, cx| in_flight(&area, &groups[0], button, cx))
            .unwrap();
        cx.simulate_keystrokes(window.into(), keys);
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                assert!(
                    area.read(cx).middle_drag.is_none(),
                    "{button:?}: still in flight"
                );
                assert!(
                    DockArea::middle_drag_holder(cx)
                        .is_none_or(|holder| holder.read(cx).middle_drag.is_none())
                );
            })
            .unwrap();
    }
    assert_eq!(reached.get(), 0, "the drag's escape went on to the binding");

    let after = window
        .update(cx, |_, _, cx| {
            serde_json::to_value(area.read(cx).dump(cx)).unwrap()
        })
        .unwrap();
    assert_eq!(after, before, "a cancelled drag moved something");
    assert!(log.borrow().is_empty(), "a cancelled drag recorded a close");

    cx.simulate_keystrokes(window.into(), "escape");
    assert_eq!(reached.get(), 1, "with no drag, escape does what it did");
}

#[gpui::test]
fn cancelling_with_no_drag_in_flight_is_a_no_op(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    window
        .update(cx, |_, window, cx| {
            let _ = area_of(1, window, cx);
            assert!(!crate::cancel_panel_drag(window, cx));
        })
        .unwrap();
}

/// An outer group showing an arrangement at 0 beside a sibling at 1, a grid hosted from the
/// arrangement's slot, and a second grid hosted by the first grid's panel.
struct SelfDrop {
    root: Entity<DockArea>,
    outer: Entity<TabPanel>,
    grids: [Entity<DockArea>; 2],
    inner: Entity<TabPanel>,
    deep: Entity<TabPanel>,
}

fn self_drop(window: &mut Window, cx: &mut App) -> SelfDrop {
    let (root, outer) = area_of(2, window, cx);
    outer.update(cx, |outer, cx| outer.set_active_ix(0, window, cx));

    // A slot child learns the arrangement's group, as composite::introduce_slots tells it.
    let host: Arc<dyn PanelView> = Arc::new(cx.new(|cx| Leaf(cx.focus_handle())));
    host.on_added_to(outer.downgrade(), window, cx);
    let (grid, inner) = area_of(1, window, cx);
    grid.update(cx, |grid, cx| grid.set_nested(host.view().entity_id(), cx));

    let deep_host = inner.read(cx).panels[0].view().entity_id();
    let (deeper, deep) = area_of(1, window, cx);
    deeper.update(cx, |deeper, cx| deeper.set_nested(deep_host, cx));

    SelfDrop {
        root,
        outer,
        grids: [grid, deeper],
        inner,
        deep,
    }
}

#[gpui::test]
fn zooming_inside_a_nested_dock_zooms_the_panel_that_holds_it(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let at = window
        .update(cx, |_, window, cx| self_drop(window, cx))
        .unwrap();
    cx.run_until_parked();

    for group in [&at.inner, &at.deep] {
        for zoomed in [true, false] {
            window
                .update(cx, |_, window, cx| {
                    group.update(cx, |group, cx| group.toggle_zoom(window, cx));
                })
                .unwrap();
            cx.run_until_parked();

            cx.update(|cx| {
                assert_eq!(at.outer.read(cx).zoomed, zoomed);
                assert_eq!(at.root.read(cx).zoom_view.is_some(), zoomed);
                assert!(!group.read(cx).zoomed);
                assert!(
                    at.grids
                        .iter()
                        .all(|grid| grid.read(cx).zoom_view.is_none())
                );
            });
        }
    }
}

/// A popped-out host keeps the group it left on record, and that group is in another window.
#[gpui::test]
fn zooming_in_a_popped_out_nested_dock_leaves_the_window_it_left_alone(
    cx: &mut gpui::TestAppContext,
) {
    let window = cx.add_window(|_, _| Host);
    let popout = cx.add_window(|_, _| Host);
    let at = window
        .update(cx, |_, window, cx| self_drop(window, cx))
        .unwrap();
    cx.run_until_parked();

    popout
        .update(cx, |_, window, cx| {
            at.inner
                .update(cx, |inner, cx| inner.toggle_zoom(window, cx));
        })
        .unwrap();
    cx.run_until_parked();

    cx.update(|cx| {
        assert!(at.inner.read(cx).zoomed);
        assert!(!at.outer.read(cx).zoomed);
        assert!(at.root.read(cx).zoom_view.is_none());
    });
}

#[gpui::test]
fn a_panel_never_drops_into_a_group_inside_itself(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);

    for route in 0..6 {
        window
            .update(cx, |_, window, cx| {
                let at = self_drop(window, cx);
                let arrangement = at.outer.read(cx).panels[0].clone();
                let drag = DragPanel::new(arrangement.clone(), at.outer.clone());
                let chip = cx.new(|_| drag.clone());
                let middle = MiddleDrag {
                    panel: arrangement.clone(),
                    source: at.outer.downgrade(),
                    chip,
                    position: point(px(10.), px(10.)),
                    button: MouseButton::Middle,
                };

                match route {
                    0 => at
                        .inner
                        .update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx)),

                    1 => at.inner.update(cx, |to, cx| {
                        to.will_split_placement = Some(Placement::Left);
                        to.on_drop(&drag, None, true, window, cx);
                    }),

                    2 => at
                        .deep
                        .update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx)),

                    3 => at.deep.update(cx, |to, cx| {
                        to.will_split_placement = Some(Placement::Right);
                        to.on_drop(&drag, None, true, window, cx);
                    }),

                    4 => at.grids[0].update(cx, |grid, cx| {
                        grid.dock_at_root(middle, Placement::Top, window, cx)
                    }),

                    _ => at.grids[1].update(cx, |grid, cx| {
                        grid.dock_at_root(middle, Placement::Bottom, window, cx)
                    }),
                }
                cx.refresh_windows();

                let id = arrangement.view().entity_id();
                let outer = at.outer.read(cx);
                assert!(
                    outer.panels.iter().any(|p| p.view().entity_id() == id),
                    "route {route}: the arrangement left its group"
                );
                assert!(
                    holds(&root_children(&at.root, cx), &at.outer),
                    "route {route}"
                );
                for grid in &at.grids {
                    let held = grid.read(cx).dump(cx).center.children.len();
                    assert_eq!(held, 1, "route {route}: a grid gained a group");
                }
                assert_eq!(at.inner.read(cx).panels.len(), 1, "route {route}");
                assert_eq!(at.deep.read(cx).panels.len(), 1, "route {route}");
            })
            .unwrap();
        cx.run_until_parked();
    }
}

#[gpui::test]
fn a_sibling_still_drops_into_a_nested_group(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    let at = window
        .update(cx, |_, window, cx| self_drop(window, cx))
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, window, cx| {
            let sibling = at.outer.read(cx).panels[1].clone();
            let drag = DragPanel::new(sibling, at.outer.clone());
            at.deep
                .update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx));
        })
        .unwrap();
    cx.run_until_parked();

    window
        .update(cx, |_, _, cx| {
            assert_eq!(at.outer.read(cx).panels.len(), 1);
            assert_eq!(at.deep.read(cx).panels.len(), 2);
        })
        .unwrap();
}

struct Shell {
    area: Entity<DockArea>,
    focus: FocusHandle,
}

impl EventEmitter<PanelEvent> for Shell {}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.area.clone())
    }
}

impl Panel for Shell {
    fn panel_name(&self) -> &'static str {
        "Shell"
    }
}

struct Shown {
    root: Entity<DockArea>,
    grid: Entity<DockArea>,
    inner: Entity<TabPanel>,
}

impl Render for Shown {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.root.clone())
    }
}

#[gpui::test]
fn one_press_arms_one_move_of_the_innermost_group(cx: &mut gpui::TestAppContext) {
    cx.update(gpui_component::init);
    let alt = gpui::Modifiers {
        alt: true,
        ..Default::default()
    };

    for (button, modifiers) in [
        (MouseButton::Middle, gpui::Modifiers::none()),
        (MouseButton::Left, alt),
    ] {
        let (shown, cx) = cx.add_window_view(|window, cx| {
            let (grid, inner) = area_of(1, window, cx);
            let shell: Arc<dyn PanelView> = Arc::new(cx.new(|cx| Shell {
                area: grid.clone(),
                focus: cx.focus_handle(),
            }));

            let root = cx.new(|cx| DockArea::new("root", None, window, cx));
            let weak = root.downgrade();
            let tabs = DockItem::tabs(vec![shell], &weak, window, cx);
            let DockItem::Tabs { view: outer, .. } = &tabs else {
                unreachable!();
            };

            // The grid's host sits in the shell's slot, so the shell isn't a dock host itself.
            let host: Arc<dyn PanelView> = Arc::new(cx.new(|cx| Leaf(cx.focus_handle())));
            host.on_added_to(outer.downgrade(), window, cx);
            grid.update(cx, |grid, cx| grid.set_nested(host.view().entity_id(), cx));

            let center = DockItem::split(Axis::Vertical, vec![tabs], &weak, window, cx);
            root.update(cx, |root, cx| root.set_center(center, window, cx));
            Shown { root, grid, inner }
        });
        cx.run_until_parked();

        let (root, grid, inner) = cx.update(|_, cx| {
            let shown = shown.read(cx);
            (shown.root.clone(), shown.grid.clone(), shown.inner.clone())
        });
        // The groups first render before set_center gives them a stack, locked until notified.
        cx.update(|_, cx| {
            let outer = root_children(&root, cx)[0].view().entity_id();
            cx.notify(outer);
            cx.notify(inner.entity_id());
        });
        cx.run_until_parked();

        let at = cx.update(|_, cx| grid.read(cx).bounds.center());
        cx.simulate_mouse_move(at, None, modifiers);
        cx.simulate_mouse_down(at, button, modifiers);
        cx.simulate_mouse_move(at + point(px(40.), px(0.)), button, modifiers);

        cx.update(|_, cx| {
            let holder = DockArea::middle_drag_holder(cx).expect("the press started a move");
            assert_eq!(holder, grid, "{button:?}: the move went to an outer area");

            let moving = holder.read(cx).middle_drag.as_ref().unwrap();
            let leaf = inner.read(cx).panels[0].view().entity_id();
            assert_eq!(moving.panel.view().entity_id(), leaf, "{button:?}");
            assert!(root.read(cx).middle_drag.is_none(), "{button:?}: two moves");
        });

        cx.simulate_mouse_up(at, button, modifiers);
    }
}

#[gpui::test]
fn the_strip_carries_only_its_own_tabs_suffix(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    window
        .update(cx, |_, window, cx| {
            let (_area, groups) = area_with(&[2, 1], window, cx);

            // A panel in a group or drawer is told the tab panel too, but never sits in it.
            let hosted = cx.new(|cx| Leaf(cx.focus_handle())).entity_id();

            let (tabbed, lone) = (groups[0].read(cx), groups[1].read(cx));
            let tab = tabbed.panels[0].view().entity_id();
            let only = lone.panels[0].view().entity_id();

            assert!(tabbed.strip_carries(tab, cx));
            assert!(
                !tabbed.strip_carries(hosted, cx),
                "a hosted panel draws its own toolbar"
            );
            assert!(
                !lone.strip_carries(only, cx),
                "a lone tab has no strip suffix"
            );
        })
        .unwrap();
}

#[gpui::test]
fn the_strip_carries_an_arrangement_tabs_lead_however_deep(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    window
        .update(cx, |_, window, cx| {
            let (_area, groups) = area_with(&[2, 1], window, cx);
            let leaf = |cx: &mut App| cx.new(|cx| Leaf(cx.focus_handle()));
            let weak = |panel: &Arc<dyn PanelView>| -> AnyWeakEntity {
                panel.view().downcast::<Leaf>().unwrap().downgrade().into()
            };

            // A drawer tab whose main is a drawer whose main is a grid, the library in the side.
            let outer = groups[0].read(cx).panels[0].clone();
            let (inner, grid, side) = (leaf(cx), leaf(cx), leaf(cx));
            crate::set_strip_lead(weak(&outer), Some(inner.entity_id()), cx);
            crate::set_strip_lead(inner.downgrade().into(), Some(grid.entity_id()), cx);

            let tabbed = groups[0].read(cx);
            assert!(tabbed.strip_carries(inner.entity_id(), cx));
            assert!(tabbed.strip_carries(grid.entity_id(), cx), "a lead's lead");
            assert!(
                !tabbed.strip_carries(side.entity_id(), cx),
                "a child that isn't the lead draws its own"
            );

            // An arrangement alone in its group has no strip to pass anything up to.
            let lone = groups[1].read(cx).panels[0].clone();
            crate::set_strip_lead(weak(&lone), Some(side.entity_id()), cx);
            assert!(!groups[1].read(cx).strip_carries(side.entity_id(), cx));

            crate::set_strip_lead(inner.downgrade().into(), None, cx);
            assert!(
                !groups[0].read(cx).strip_carries(grid.entity_id(), cx),
                "an arrangement that names no lead passes nothing up"
            );
        })
        .unwrap();
}

#[gpui::test]
fn a_popped_out_tab_leaves_the_strip(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    window
        .update(cx, |_, window, cx| {
            let (_area, groups) = area_with(&[3], window, cx);
            let group = &groups[0];
            let moved = group.read(cx).panels[0].clone();
            let id = moved.view().entity_id();
            group.update(cx, |group, cx| group.move_panel_out(moved, window, cx));

            // A panel that keeps its old handle after popping out still has to draw its own.
            let left = group.read(cx);
            assert!(
                !left.strip_carries(id, cx),
                "a popped panel draws its own toolbar"
            );
            assert!(left.strip_carries(left.panels[0].view().entity_id(), cx));
        })
        .unwrap();
}

struct Capped(FocusHandle, Option<f32>);

impl EventEmitter<PanelEvent> for Capped {}

impl Focusable for Capped {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.0.clone()
    }
}

impl Render for Capped {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl Panel for Capped {
    fn panel_name(&self) -> &'static str {
        "Capped"
    }

    fn max_size(&self, _: &App) -> Size<Pixels> {
        let height = self.1.map_or(Pixels::MAX, px);
        size(Pixels::MAX, height)
    }
}

#[gpui::test]
fn a_capped_tab_group_makes_room_for_its_strip(cx: &mut gpui::TestAppContext) {
    let window = cx.add_window(|_, _| Host);
    window
        .update(cx, |_, window, cx| {
            let area = cx.new(|cx| DockArea::new("caps", None, window, cx));
            let weak = area.downgrade();
            let group = |caps: &[Option<f32>], window: &mut Window, cx: &mut App| {
                let panels = caps
                    .iter()
                    .map(|cap| Arc::new(cx.new(|cx| Capped(cx.focus_handle(), *cap))) as _)
                    .collect();
                let DockItem::Tabs { view, .. } = DockItem::tabs(panels, &weak, window, cx) else {
                    unreachable!();
                };
                view.read(cx).strip.set(px(30.));
                view
            };
            let height = |group: &Entity<TabPanel>, cx: &App| group.read(cx).max_size(cx).height;

            // Foobar's Track Info row with a duplicate tabbed in, which no drag could open past 40.
            let two = group(&[Some(40.), Some(40.)], window, cx);
            assert_eq!(height(&two, cx), px(70.));

            let alone = group(&[Some(40.)], window, cx);
            assert_eq!(height(&alone, cx), px(40.), "one panel draws no strip");

            let open = group(&[Some(40.), None], window, cx);
            assert_eq!(height(&open, cx), Pixels::MAX);
        })
        .unwrap();
}

#[derive(Default)]
struct Drops(u32);

impl gpui::Global for Drops {}

#[gpui::test]
fn a_dropped_panel_tells_the_app_and_an_escaped_drag_does_not(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        crate::init(cx);
        crate::on_panel_dropped(cx, |cx| cx.default_global::<Drops>().0 += 1);
    });
    let window = cx.add_window(|_, _| Host);
    let (area, groups) = window
        .update(cx, |_, window, cx| note_area(&[2, 1], window, cx))
        .unwrap();

    window
        .update(cx, |_, _, cx| {
            assert!(!crate::panel_drag_in_flight(cx));
            in_flight(&area, &groups[0], MouseButton::Middle, cx);
            assert!(crate::panel_drag_in_flight(cx));
        })
        .unwrap();

    cx.simulate_keystrokes(window.into(), "escape");
    cx.run_until_parked();
    window
        .update(cx, |_, _, cx| {
            assert!(!crate::panel_drag_in_flight(cx));
            assert_eq!(cx.default_global::<Drops>().0, 0, "nothing moved");
        })
        .unwrap();

    window
        .update(cx, |_, window, cx| {
            let panel = groups[0].read(cx).panels[0].clone();
            let drag = DragPanel::new(panel, groups[0].clone());
            groups[1].update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx));
        })
        .unwrap();
    cx.run_until_parked();
    window
        .update(cx, |_, _, cx| assert_eq!(cx.default_global::<Drops>().0, 1))
        .unwrap();
}

#[gpui::test]
fn the_largest_group_is_the_one_covering_the_most_and_never_an_emptied_one(
    cx: &mut gpui::TestAppContext,
) {
    fn lay_out(group: &Entity<TabPanel>, height: f32, cx: &App) {
        let size = gpui::size(px(1000.), px(height));
        group
            .read(cx)
            .content_bounds
            .set(Bounds::new(Point::default(), size));
    }

    let window = cx.add_window(|_, _| Host);
    window
        .update(cx, |_, window, cx| {
            let (area, groups) = area_with(&[1, 1, 1, 0], window, cx);
            assert!(area.read(cx).largest_group(cx).is_none(), "nothing painted");

            for (group, height) in groups.iter().zip([16., 600., 64., 900.]) {
                lay_out(group, height, cx);
            }
            assert_eq!(area.read(cx).largest_group(cx).as_ref(), Some(&groups[1]));
        })
        .unwrap();
}
