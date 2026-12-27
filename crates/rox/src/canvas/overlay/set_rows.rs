use std::rc::Rc;

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, div};
use rox_canvas::{Anchor, CanvasItem, Content, Stack};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, setting_block, setting_row};
use rox_panel_kit::ui as settings_ui;

use super::{
    ToolPress, anchor_picker, column, line_face, order_tools, section, tool, tool_row,
    visibility_section,
};
use crate::canvas::align::{Arrange, Line};
use crate::canvas::edit;
use crate::panels::canvas::CanvasPanel;

pub(super) fn rows(panel: &CanvasPanel, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let items: Vec<CanvasItem> = panel
        .selected
        .ids()
        .iter()
        .filter_map(|id| panel.config.canvas.find(id))
        .cloned()
        .collect();

    let heading = div()
        .text_color(palette::text())
        .child(rox_i18n::t!("canvas-set-count", count = items.len()));

    let stack = panel
        .selected
        .primary()
        .and_then(|id| edit::stack_of(&panel.drawn_canvas(cx), id));

    let arranging = column()
        .child(anchor_row(&items, cx))
        .child(arrange(items.len(), stack, cx))
        .child(setting_block(
            rox_i18n::t!("canvas-order"),
            None,
            None,
            tool_row(vec![order_tools(cx)]),
        ));

    column()
        .child(heading)
        .child(section(
            icons::LAYERS,
            rox_i18n::t!("canvas-section-arrange"),
            arranging,
        ))
        .child(section(
            icons::EYE,
            rox_i18n::t!("canvas-section-look"),
            look_rows(panel, &items, cx),
        ))
        .child(visibility_section(panel, &items, cx))
        .child(actions(&items, cx))
        .into_any_element()
}

fn arrange(count: usize, stack: Option<Stack>, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let along = |axis: usize| stack.is_some_and(|stack| stack.axis.along() == axis);
    let tip = |name: &str, off: bool| {
        let tool = rox_i18n::t!(name).to_string();
        match off {
            true => rox_i18n::t!("canvas-stack-align-off", tool = tool),
            false => rox_i18n::t!("canvas-align-tip-selection", tool = tool),
        }
    };

    let mut tools: Vec<gpui::Stateful<Div>> = Line::ALL
        .into_iter()
        .map(|line| {
            let (icon, name, key) = line_face(line);
            let off = along(line.axis_and_end().0);
            let press: ToolPress = Rc::new(move |this, window, cx| {
                this.arrange_selected(Arrange::Align(line), window, cx)
            });
            tool(
                icon,
                tip(name, off),
                format!("canvas-align-{key}"),
                off,
                press,
                cx,
            )
        })
        .collect();

    let vertical = tools.split_off(3);
    let mut groups = vec![tools, vertical];

    if count >= 3 {
        let mut spreading = Vec::new();
        let spread = [
            (icons::MOVE_HORIZONTAL, "canvas-distribute-x", "x", 0),
            (icons::MOVE_VERTICAL, "canvas-distribute-y", "y", 1),
        ];
        for (icon, name, key, axis) in spread {
            let press: ToolPress =
                Rc::new(move |this, window, cx| this.distribute_set(axis, window, cx));
            let off = along(axis);
            let tip = match off {
                true => tip(name, true),
                false => rox_i18n::t!(name),
            };
            spreading.push(tool(
                icon,
                tip,
                format!("canvas-distribute-{key}"),
                off,
                press,
                cx,
            ));
        }
        groups.push(spreading);
    }

    setting_block(
        rox_i18n::t!("canvas-align-to-selection"),
        None,
        None,
        tool_row(groups),
    )
    .into_any_element()
}

fn mixed(differ: bool) -> Option<AnyElement> {
    differ.then(|| {
        div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("canvas-set-mixed"))
            .into_any_element()
    })
}

fn with_mixed(control: impl IntoElement, differ: bool) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .children(mixed(differ))
        .child(control)
}

pub(super) fn same(items: &[CanvasItem], same: impl Fn(&CanvasItem, &CanvasItem) -> bool) -> bool {
    items
        .first()
        .is_none_or(|first| items.iter().all(|item| same(first, item)))
}

fn anchor_row(items: &[CanvasItem], cx: &mut Context<CanvasPanel>) -> AnyElement {
    let ids = items.iter().map(|item| item.id.clone()).collect();
    let anchor: Option<Anchor> = same(items, |a, b| a.place.anchor == b.place.anchor)
        .then(|| items.first().map(|item| item.place.anchor))
        .flatten();

    setting_row(
        rox_i18n::t!("canvas-item-anchor"),
        None,
        with_mixed(anchor_picker(ids, anchor, cx), anchor.is_none()),
    )
    .into_any_element()
}

fn look_rows(panel: &CanvasPanel, items: &[CanvasItem], cx: &mut Context<CanvasPanel>) -> Div {
    let same_opacity = same(items, |a, b| (a.opacity - b.opacity).abs() < 0.005);
    let mean = items.iter().map(|item| item.opacity).sum::<f32>() / items.len().max(1) as f32;
    let readout = match same_opacity {
        true => rox_i18n::format::format_percent((mean * 100.).round() as f64),
        false => rox_i18n::t!("canvas-set-mixed").to_string(),
    };
    let slider = panel::value_slider_edit_sized(
        &panel.inspector.scrubs.opacity,
        &panel.inspector.edit,
        mean,
        readout,
        format!("{:.0}", mean * 100.),
        1.,
        panel::SliderWidth::Fill,
        panel::SLIDER_STEP,
        |v| v / 100.,
        |this: &mut CanvasPanel, f, cx| {
            this.edit_set_later("opacity", move |item| item.opacity = f, cx)
        },
        cx,
    );

    let opacity = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_MD)
        .child(div().flex_none().child(rox_i18n::t!("canvas-item-opacity")))
        .child(div().flex_1().min_w_0().child(slider));

    let shown = items.iter().all(|item| item.visible);
    let visible = panel::toggle(
        shown,
        |this: &mut CanvasPanel, on, cx| {
            this.edit_set_later("visible", move |item| item.visible = on, cx)
        },
        cx,
    );

    column().child(opacity).child(setting_row(
        rox_i18n::t!("canvas-set-visible"),
        None,
        with_mixed(visible, !same(items, |a, b| a.visible == b.visible)),
    ))
}

fn actions(items: &[CanvasItem], cx: &mut Context<CanvasPanel>) -> AnyElement {
    let me = cx.entity().downgrade();
    let button =
        |label: gpui::SharedString,
         icon: &'static str,
         key: &'static str,
         f: fn(&mut CanvasPanel, &mut gpui::Window, &mut Context<CanvasPanel>)| {
            let me = me.clone();
            settings_ui::small_button(label, icon, false, move |_, window, cx| {
                me.update(cx, |this, cx| f(this, window, cx)).ok();
            })
            .keyed(key)
        };

    let holds_group = items
        .iter()
        .any(|item| matches!(item.content, Content::Group { .. }));

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(tokens::SPACE_XS)
        .child(button(
            rox_i18n::t!("canvas-group"),
            icons::LAYERS,
            "canvas-group",
            CanvasPanel::group_selected,
        ))
        .children(holds_group.then(|| {
            button(
                rox_i18n::t!("canvas-ungroup"),
                icons::LAYERS,
                "canvas-ungroup",
                CanvasPanel::ungroup_selected,
            )
        }))
        .child(button(
            rox_i18n::t!("canvas-delete"),
            icons::TRASH,
            "canvas-delete",
            CanvasPanel::delete_selected,
        ))
        .into_any_element()
}
