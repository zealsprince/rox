use std::rc::Rc;

use gpui::{
    AnyElement, Context, ElementId, MouseButton, SharedString, Window, div, prelude::*, px, svg,
};
use rox_canvas::{CanvasItem, CanvasState, Content};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::ui as settings_ui;

use super::{INDENT, RowDrag, RowDragView, Weighed, begin_typing, typing_field, typing_input};
use crate::canvas::cost;
use crate::panels::canvas::CanvasPanel;

// ── The item tree ──

pub(super) fn tree(panel: &CanvasPanel, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let mut rows = Vec::new();
    panel
        .config
        .canvas
        .walk(&mut |item, level| rows.push((item.clone(), level)));

    let heading = div()
        .id("canvas-tree-top")
        .px(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .text_xs()
        .text_color(palette::text_muted())
        .child(rox_i18n::t!("canvas-inspector-items"))
        .drag_over::<RowDrag>(|style, _, _, _| style.bg(palette::alpha(palette::accent(), 0x1a)))
        .on_drop(cx.listener(|this, drag: &RowDrag, window, cx| {
            this.move_into(&drag.id, None, window, cx);
        }));

    let list = rows
        .into_iter()
        .enumerate()
        .map(|(ix, (item, level))| tree_row(panel, ix, &item, level, cx));

    div()
        .flex()
        .flex_col()
        .gap(px(1.))
        .child(heading)
        .children(list)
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
    item: &CanvasItem,
    level: usize,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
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

    let row = div()
        .id(("canvas-tree-row", ix))
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .pl(px(level as f32 * INDENT + 4.))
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
            },
            |drag, _, _, cx| cx.new(|_| RowDragView(drag.label.clone())),
        );

    if !is_group {
        return row.into_any_element();
    }

    let group = id.clone();
    row.drag_over::<RowDrag>(|style, _, _, _| style.bg(palette::alpha(palette::accent(), 0x1a)))
        .on_drop(cx.listener(move |this, drag: &RowDrag, window, cx| {
            if drag.id != group {
                this.move_into(&drag.id, Some(&group), window, cx);
            }
        }))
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
