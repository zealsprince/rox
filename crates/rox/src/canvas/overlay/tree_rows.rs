use std::rc::Rc;

use gpui::{
    AnyElement, Context, DefiniteLength, ElementId, MouseButton, SharedString, Window, div,
    prelude::*, px, relative, svg,
};
use rox_canvas::{CanvasItem, CanvasState, Content};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::Tip;
use rox_panel_kit::ui as settings_ui;

use super::{
    INDENT, RowDrag, RowDragView, Weighed, begin_typing, mode_label, typing_field, typing_input,
};
use crate::canvas::cost;
use crate::canvas::edit::{self, Side};
use crate::panels::canvas::CanvasPanel;

// ── The item tree ──

struct Row {
    item: CanvasItem,
    level: usize,
    /// The row's own id and its groups', none of which can be dropped beside it.
    blocked: Rc<[String]>,
}

thread_local! {
    /// The id of the row last picked up. gpui keeps a drag's value to itself, so the rows
    /// read it here, and only while `active_drag_is::<RowDrag>()` says a row is in flight.
    static DRAGGED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn dragged(cx: &gpui::App) -> Option<String> {
    cx.active_drag_is::<RowDrag>()
        .then(|| DRAGGED.with(|dragged| dragged.borrow().clone()))
        .flatten()
}

/// What a drop on one band of a row does.
enum Aim {
    Beside(String, Side),
    Into(String),
}

pub(super) fn tree(panel: &CanvasPanel, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let mut path: Vec<String> = Vec::new();
    let rows: Vec<Row> = edit::layers(&panel.config.canvas, panel.viewport())
        .into_iter()
        .map(|(item, level)| {
            path.truncate(level);
            path.push(item.id.clone());
            Row {
                item: item.clone(),
                level,
                blocked: path.as_slice().into(),
            }
        })
        .collect();

    // The heading sits over the frontmost row, so a drop there lands in front of everything.
    let first = rows.first().map(|row| row.item.id.clone());
    let heading = div()
        .id("canvas-tree-top")
        .px(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .text_xs()
        .text_color(palette::text_muted())
        .child(rox_i18n::t!("canvas-inspector-items"))
        .drag_over::<RowDrag>(|style, _, _, _| style.bg(palette::alpha(palette::accent(), 0x1a)))
        .on_drop(
            cx.listener(move |this, drag: &RowDrag, window, cx| match &first {
                Some(first) => this.layer_beside(&drag.id, first, Side::Front, window, cx),
                None => this.move_into(&drag.id, None, window, cx),
            }),
        );

    // Under the last row, for an item dragged behind everything at the top.
    let tail = rows.iter().rev().find(|row| row.level == 0).map(|last| {
        let aim = Aim::Beside(last.item.id.clone(), Side::Back);
        // The last row's own bottom line already marks this spot when it's at the top level.
        let shown = rows.last().is_some_and(|row| row.level > 0);
        div().relative().h(px(8.)).child(drop_band(
            "canvas-tree-tail".into(),
            (relative(0.), relative(1.)),
            Some((4., false, shown)),
            aim,
            last.blocked.clone(),
            cx,
        ))
    });

    let list = rows
        .iter()
        .enumerate()
        .map(|(ix, row)| tree_row(panel, ix, row, rows.get(ix + 1), cx))
        .collect::<Vec<_>>();

    div()
        .flex()
        .flex_col()
        .gap(px(1.))
        .child(heading)
        .children(list)
        .children(tail)
        .into_any_element()
}

pub(super) fn weight(panel: &mut CanvasPanel) -> AnyElement {
    let weighed = panel.inspector.weighed.get_or_insert_with(|| {
        let weight = serde_json::to_value(&panel.config)
            .map(cost::weigh_canvas)
            .unwrap_or_default();
        Weighed { weight }
    });

    let weight = weighed.weight;
    let weight = cost::drawing(weight, &panel.config.canvas, |id| panel.target_drawn(id));
    let counts = cost::tally(&weight);
    let targets = cost::target_counts(&weight);
    let animates = cost::animates(&weight, rox_core::settings::reduce_motion());
    let lines = cost::warnings(&weight);

    let warnings = lines.into_iter().map(|line| {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .text_color(palette::text())
            .child(
                svg()
                    .path(icons::ALERT)
                    .flex_none()
                    .size(px(12.))
                    .text_color(palette::tone_warn()),
            )
            .child(div().flex_1().min_w_0().child(line))
    });

    div()
        .id("canvas-weight")
        .flex()
        .flex_col()
        .gap(px(1.))
        .px(tokens::SPACE_XS)
        .text_xs()
        .text_color(palette::text_muted())
        .child(counts)
        .children(targets)
        .children(animates)
        .children(warnings)
        .into_any_element()
}

fn tree_row(
    panel: &CanvasPanel,
    ix: usize,
    row: &Row,
    next: Option<&Row>,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let (item, level) = (&row.item, row.level);
    let id = item.id.clone();
    let selected = panel.selected.contains(&item.id);
    let is_group = matches!(item.content, Content::Group { .. });
    let label = SharedString::from(if item.name.is_empty() {
        item.id.clone()
    } else {
        item.name.clone()
    });
    let field = format!("name:{id}");

    let name: AnyElement = match typing_input(panel, &field) {
        Some(input) => div()
            .flex_1()
            .min_w_0()
            .child(typing_field(&input))
            .into_any_element(),
        None => div()
            .flex_1()
            .min_w_0()
            .truncate()
            .when(!item.visible, |d| d.text_color(palette::text_faint()))
            .child(label.clone())
            .into_any_element(),
    };

    let me = cx.entity().downgrade();
    let toggle = |icon: &'static str, key: &str, flip: fn(&mut CanvasItem)| {
        let me = me.clone();
        let id = id.clone();
        let button = settings_ui::icon_button(icon, false, move |_, window, cx| {
            let id = id.clone();
            me.update(cx, |this, cx| {
                this.change(
                    |canvas| {
                        if let Some(item) = canvas.find_mut(&id) {
                            flip(item);
                        }
                    },
                    window,
                    cx,
                )
            })
            .ok();
        })
        .keyed(ElementId::Name(format!("{key}:{}", item.id).into()));

        // The row picks on a press, so a toggle keeps its press to itself.
        div()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(button)
    };

    let line = |level: usize| level as f32 * INDENT + 4.;

    let body = div()
        .id(("canvas-tree-row", ix))
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .pl(px(line(level)))
        .pr(px(2.))
        .rounded(tokens::RADIUS)
        .when(selected, |d| d.bg(palette::alpha(palette::accent(), 0x30)))
        .hover(|d| d.bg(palette::bg_control_hover()))
        .child(
            svg()
                .path(kind_icon(&item.content))
                .size(px(12.))
                .flex_none()
                .text_color(palette::text_muted()),
        )
        .child(name)
        .children(hides_mark(item))
        .child(toggle(
            if item.visible {
                icons::EYE
            } else {
                icons::EYE_OFF
            },
            "visible",
            |item| item.visible = !item.visible,
        ))
        .child(toggle(
            if item.locked {
                icons::LOCK
            } else {
                icons::LOCK_OPEN
            },
            "locked",
            |item| item.locked = !item.locked,
        ))
        .on_mouse_down(MouseButton::Left, {
            let id = id.clone();
            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                if event.click_count > 1 {
                    this.rename(&id, window, cx);
                    return;
                }

                this.tree_pick(&id, event.modifiers, window, cx);
            })
        })
        .on_mouse_down(MouseButton::Right, {
            let id = id.clone();
            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_item_menu(&id, event.position, true, window, cx);
            })
        })
        .on_drag(
            RowDrag {
                id: id.clone(),
                label: label.clone(),
                icon: kind_icon(&item.content),
            },
            |drag, _, _, cx| {
                DRAGGED.with(|dragged| *dragged.borrow_mut() = Some(drag.id.clone()));
                cx.new(|_| RowDragView {
                    label: drag.label.clone(),
                    icon: drag.icon,
                })
            },
        );

    // The top band lands an item in front of this row and the bottom band behind it. A group
    // keeps its middle for dropping in, and with its children listed under it the bottom band
    // means in front of the first of them, so the line sits at their indent.
    let edge = if is_group { 0.25 } else { 0.5 };
    let front = Aim::Beside(id.clone(), Side::Front);
    let under = next.filter(|next| is_group && next.level > level);
    let (back, back_level, back_blocked) = match under {
        Some(child) => (
            Aim::Beside(child.item.id.clone(), Side::Front),
            child.level,
            child.blocked.clone(),
        ),
        None => (
            Aim::Beside(id.clone(), Side::Back),
            level,
            row.blocked.clone(),
        ),
    };

    // A gap between two rows shows one line while a row is dragged: the top line of the row
    // under it, or this row's bottom line where nothing under it starts at this level.
    let back_shown = under.is_none() && next.is_none_or(|next| next.level < level);

    let bands = [
        drop_band(
            format!("canvas-tree-front:{ix}").into(),
            (relative(0.), relative(edge)),
            Some((line(level), false, true)),
            front,
            row.blocked.clone(),
            cx,
        ),
        drop_band(
            format!("canvas-tree-back:{ix}").into(),
            (relative(1. - edge), relative(edge)),
            Some((line(back_level), true, back_shown)),
            back,
            back_blocked,
            cx,
        ),
    ];
    let into = is_group.then(|| {
        drop_band(
            format!("canvas-tree-into:{ix}").into(),
            (relative(edge), relative(1. - 2. * edge)),
            None,
            Aim::Into(id.clone()),
            row.blocked.clone(),
            cx,
        )
    });

    body.children(bands).children(into).into_any_element()
}

/// Marks an item that's only there while the pointer calls it up.
fn hides_mark(item: &CanvasItem) -> Option<AnyElement> {
    let show = item.visibility?.show;
    let icon = svg()
        .path(icons::POINTER)
        .size(px(12.))
        .text_color(palette::text_muted());

    let mark = Tip::keyed(
        ElementId::Name(format!("canvas-tree-hides:{}", item.id).into()),
        mode_label(Some(show)),
    )
    .apply(div().flex_none().child(icon));
    Some(mark.into_any_element())
}

/// A band of a row that takes a drop. `span` is its top and height within the row. An edge
/// band lights a line at `line`'s indent along its top or bottom, faint through the whole drag
/// when it's the one shown for its gap, and the middle band lights the whole row.
fn drop_band(
    group: SharedString,
    span: (DefiniteLength, DefiniteLength),
    line: Option<(f32, bool, bool)>,
    aim: Aim,
    blocked: Rc<[String]>,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let lead = palette::accent();
    let open = dragged(cx).is_some_and(|id| !blocked.contains(&id));
    let allowed = move |drag: &dyn std::any::Any, _: &mut Window, _: &mut gpui::App| {
        drag.downcast_ref::<RowDrag>()
            .is_some_and(|drag| !blocked.contains(&drag.id))
    };
    let allowed = Rc::new(allowed);

    let mark = div()
        .absolute()
        .can_drop({
            let allowed = allowed.clone();
            move |drag, window, cx| allowed(drag, window, cx)
        })
        .map(|mark| match line {
            Some((indent, bottom, shown)) => mark
                .left(px(indent))
                .right_0()
                .h(px(2.))
                .when(bottom, |d| d.bottom_0())
                .when(!bottom, |d| d.top_0())
                .when(shown && open, |d| d.bg(palette::alpha(lead, 0x50)))
                .group_drag_over::<RowDrag>(group.clone(), |style| style.bg(lead)),
            None => mark
                .left_0()
                .right_0()
                .top(relative(-0.5))
                .bottom(relative(-0.5))
                .rounded(tokens::RADIUS)
                .group_drag_over::<RowDrag>(group.clone(), |style| {
                    style.bg(palette::alpha(lead, 0x1a))
                }),
        });

    div()
        .group(group)
        .absolute()
        .left_0()
        .right_0()
        .top(span.0)
        .h(span.1)
        .can_drop(move |drag, window, cx| allowed(drag, window, cx))
        // gpui's group_drag_over doesn't notify the view when the hover changes, so the mark
        // alone would go stale. This drag_over styles nothing and is here for that notify.
        .drag_over::<RowDrag>(|style, _, _, _| style)
        .on_drop(
            cx.listener(move |this, drag: &RowDrag, window, cx| match &aim {
                Aim::Beside(target, side) => this.layer_beside(&drag.id, target, *side, window, cx),
                Aim::Into(group) => this.move_into(&drag.id, Some(group), window, cx),
            }),
        )
        .child(mark)
        .into_any_element()
}

fn kind_icon(content: &Content) -> &'static str {
    match content {
        Content::Grid { .. } => icons::LAYOUT_GRID,
        Content::Group { .. } => icons::LAYERS,
        Content::Image { .. } => icons::IMAGE,
        Content::Shader { .. } => icons::BLEND,
        Content::Text { .. } => icons::A_LARGE_SMALL,
        Content::Target { .. } => icons::MONITOR_PLAY,
        _ => icons::SQUARE_DASHED,
    }
}

impl CanvasPanel {
    /// Lands `id` just in front of or behind `target` in the item list, one undo step.
    pub(crate) fn layer_beside(
        &mut self,
        id: &str,
        target: &str,
        side: Side,
        window: &mut Window,
        cx: &mut Context<CanvasPanel>,
    ) {
        let viewport = self.viewport();
        let levels = self.levels_left();
        self.change(
            |canvas| {
                edit::layer_beside(canvas, id, target, side, viewport, levels);
            },
            window,
            cx,
        );
    }

    /// Opens the item's name for typing in its row, the inspector open to show it.
    pub(crate) fn rename(&mut self, id: &str, window: &mut Window, cx: &mut Context<CanvasPanel>) {
        let Some(name) = self.config.canvas.find(id).map(|item| item.name.clone()) else {
            return;
        };
        if !self.selected.contains(id) {
            self.select(Some(id.to_string()), window, cx);
        }

        let id = id.to_string();
        begin_typing(
            self,
            format!("name:{id}"),
            name,
            Rc::new(move |canvas: &mut CanvasState, text: &str| {
                if let Some(item) = canvas.find_mut(&id) {
                    item.name = text.trim().to_string();
                }
            }),
            window,
            cx,
        );
    }
}
