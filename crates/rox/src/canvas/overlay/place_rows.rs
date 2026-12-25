use std::rc::Rc;

use gpui::{AnyElement, Context, Div, MouseButton, SharedString, div, prelude::*, px};
use gpui_component::tooltip::Tooltip;
use rox_canvas::{CanvasItem, CanvasState, Content, Length, LengthKind, Viewport};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel;

use super::{begin_typing, number, number_face, number_typing, trimmed, typing_input};
use crate::canvas::edit;
use crate::panels::canvas::CanvasPanel;

#[derive(Clone, Copy)]
pub(super) enum Axis {
    Position(usize),
    Size(usize),
}

impl Axis {
    fn of(self, item: &mut CanvasItem) -> &mut Length {
        match self {
            Axis::Position(axis) => &mut item.place.position.xy[axis],
            Axis::Size(axis) => &mut item.place.size[axis],
        }
    }

    fn index(self) -> usize {
        match self {
            Axis::Position(axis) | Axis::Size(axis) => axis,
        }
    }

    fn field(self, id: &str) -> String {
        match self {
            Axis::Position(axis) => format!("{}:{id}", ["x", "y"][axis]),
            Axis::Size(axis) => format!("size{axis}:{id}"),
        }
    }

    fn unit_key(self) -> &'static str {
        match self {
            Axis::Position(_) => "position.unit",
            Axis::Size(_) => "size.unit",
        }
    }

    fn held(self, stage: f32) -> f32 {
        match self {
            Axis::Position(_) => stage,
            Axis::Size(_) => stage.max(0.),
        }
    }
}

pub(super) fn length_value(
    panel: &CanvasPanel,
    id: &str,
    axis: Axis,
    length: Length,
    viewport: Viewport,
    cx: &mut Context<CanvasPanel>,
) -> Div {
    let field = axis.field(id);
    let set = move |id: String, change: fn(Length, f32, Axis) -> Length| {
        move |canvas: &mut CanvasState, v: f32| {
            let parent = edit::parent_frame(canvas, &id, viewport);
            let Some(item) = canvas.find_mut(&id) else {
                return;
            };

            let length = change(*axis.of(item), v, axis);
            match (axis, parent) {
                (Axis::Size(side), Some(parent)) => {
                    item.place.size = item.place.linked_size(side, length, parent.size);
                }
                _ => *axis.of(item) = length,
            }
        }
    };

    let row = div().flex().flex_row().items_center().gap(tokens::SPACE_XS);
    match length {
        Length::Units(n) => row.child(number(
            panel,
            &field,
            n,
            false,
            set(id.to_string(), |_, v, axis| match axis {
                Axis::Size(_) => Length::Units(v.max(0.)),
                Axis::Position(_) => Length::Units(v),
            }),
            cx,
        )),

        Length::Stage(f) => row.child(number(
            panel,
            &field,
            f * 100.,
            false,
            set(id.to_string(), |_, v, axis| {
                Length::Stage(axis.held(v / 100.))
            }),
            cx,
        )),

        Length::Mixed { stage, units } => row
            .child(number(
                panel,
                &field,
                stage * 100.,
                false,
                set(id.to_string(), |length, v, axis| match length {
                    Length::Mixed { units, .. } => Length::Mixed {
                        stage: axis.held(v / 100.),
                        units,
                    },
                    other => other,
                }),
                cx,
            ))
            .child(muted("% +"))
            .child(number(
                panel,
                &format!("{field}+units"),
                units,
                false,
                set(id.to_string(), |length, v, _| match length {
                    Length::Mixed { stage, .. } => Length::Mixed { stage, units: v },
                    other => other,
                }),
                cx,
            )),
    }
}

fn muted(text: &'static str) -> Div {
    div()
        .text_xs()
        .text_color(palette::text_muted())
        .whitespace_nowrap()
        .child(text)
}

pub(super) fn length_unit(
    id: &str,
    axis: Axis,
    length: Length,
    viewport: Viewport,
    cx: &mut Context<CanvasPanel>,
) -> Div {
    let kinds = [
        (rox_i18n::t!("canvas-length-units"), LengthKind::Units),
        (rox_i18n::t!("canvas-length-percent"), LengthKind::Stage),
        (rox_i18n::t!("canvas-length-both"), LengthKind::Mixed),
    ];
    let current = length.kind();
    let id = id.to_string();

    panel::choices_shared(
        &kinds,
        current,
        move |this: &mut CanvasPanel, want: LengthKind, cx| {
            if want == current {
                return;
            }

            let id = id.clone();
            this.change_later(
                axis.unit_key(),
                move |canvas| {
                    let Some(parent) = edit::parent_frame(canvas, &id, viewport) else {
                        return;
                    };
                    if let Some(item) = canvas.find_mut(&id) {
                        let length = axis.of(item);
                        *length = length.with_kind(want, parent.size[axis.index()]);
                    }
                },
                cx,
            )
        },
        cx,
    )
}

pub(super) fn position_control(
    panel: &CanvasPanel,
    id: &str,
    axis: usize,
    length: Length,
    viewport: Viewport,
    cx: &mut Context<CanvasPanel>,
) -> Div {
    let axis = Axis::Position(axis);

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_end()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(length_unit(id, axis, length, viewport, cx))
        .child(length_value(panel, id, axis, length, viewport, cx))
}

pub(super) fn limit_rows(
    panel: &CanvasPanel,
    id: &str,
    axis: usize,
    limits: [Option<f32>; 2],
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let field = |most: bool, cx: &mut Context<CanvasPanel>| {
        let label = match most {
            false => rox_i18n::t!("canvas-length-min"),
            true => rox_i18n::t!("canvas-length-max"),
        };
        let control = limit_field(panel, id, axis, most, limits[usize::from(most)], cx);
        rox_panel_kit::ui::nested(panel::setting_row(label, None, control))
    };

    let fields = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .child(field(false, cx))
        .child(field(true, cx));

    div()
        .id(SharedString::from(format!("canvas-limits{axis}:{id}")))
        .child(panel::setting_block(
            rox_i18n::t!("canvas-length-limits"),
            Some(rox_i18n::t!("canvas-length-limits.description")),
            None,
            fields,
        ))
        .into_any_element()
}

pub(super) fn aspect_row(
    panel: &CanvasPanel,
    item: &CanvasItem,
    viewport: Viewport,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let id = item.id.clone();
    let locked = item.place.aspect();

    let lock_id = id.clone();
    let lock = panel::toggle(
        locked.is_some(),
        move |this: &mut CanvasPanel, on, cx| {
            let id = lock_id.clone();
            this.change_later(
                "place.aspect",
                move |canvas| {
                    let Some(parent) = edit::parent_frame(canvas, &id, viewport) else {
                        return;
                    };
                    if let Some(item) = canvas.find_mut(&id) {
                        item.place.aspect = on.then(|| shape_of(item.place.space_in(parent.size)));
                    }
                },
                cx,
            )
        },
        cx,
    );

    let mut control = div().flex().flex_row().items_center().gap(tokens::SPACE_XS);

    if let Some(aspect) = locked {
        let setter = id.clone();
        control = control.child(number(
            panel,
            &format!("aspect:{id}"),
            aspect,
            false,
            move |canvas, v| {
                if let Some(item) = canvas.find_mut(&setter)
                    && v.is_finite()
                    && v > 0.
                {
                    item.place.aspect = Some(v);
                }
            },
            cx,
        ));
    }

    if let Some(picture) = picture_shape(panel, item) {
        let setter = id.clone();
        control = control.child(rox_panel_kit::ui::small_button(
            rox_i18n::t!("canvas-place-aspect-picture"),
            icons::IMAGE,
            false,
            cx.listener(move |this: &mut CanvasPanel, _, _, cx| {
                let id = setter.clone();
                this.change_later(
                    "place.aspect",
                    move |canvas| {
                        if let Some(item) = canvas.find_mut(&id) {
                            item.place.aspect = Some(picture);
                        }
                    },
                    cx,
                )
            }),
        ));
    }

    div()
        .id(SharedString::from(format!("canvas-aspect:{id}")))
        .child(panel::setting_row_wrap(
            rox_i18n::t!("canvas-place-aspect"),
            Some(rox_i18n::t!("canvas-place-aspect.description")),
            control.child(lock),
        ))
        .when(locked.is_some(), |d| {
            d.child(rox_panel_kit::ui::nested(sizing_row(item, cx)).mt(tokens::SPACE_SM))
        })
        .into_any_element()
}

/// Whether a held shape sits inside its width and height or covers them.
fn sizing_row(item: &CanvasItem, cx: &mut Context<CanvasPanel>) -> Div {
    let id = item.id.clone();
    let current = item.place.fill;
    let choices = [
        (rox_i18n::t!("canvas-place-sizing-fit"), false),
        (rox_i18n::t!("canvas-place-sizing-fill"), true),
    ];

    let control = panel::choices_shared(
        &choices,
        current,
        move |this: &mut CanvasPanel, fill: bool, cx| {
            if fill == current {
                return;
            }

            let id = id.clone();
            this.change_later(
                "place.fill",
                move |canvas| {
                    if let Some(item) = canvas.find_mut(&id) {
                        item.place.fill = fill;
                    }
                },
                cx,
            )
        },
        cx,
    );

    panel::setting_row(
        rox_i18n::t!("canvas-place-sizing"),
        Some(rox_i18n::t!("canvas-place-sizing.description")),
        control,
    )
}

/// Which sides the item's own stack hugs. A hugged side follows the group's items.
pub(super) fn hugged(item: &CanvasItem) -> [bool; 2] {
    item.stack
        .map_or([false; 2], |stack| [0, 1].map(|axis| stack.hugs(axis)))
}

/// A hugged side has no length of its own to link to the other.
pub(super) fn links(item: &CanvasItem) -> bool {
    !hugged(item).contains(&true)
}

pub(super) fn toggle_link(canvas: &mut CanvasState, id: &str) {
    if let Some(item) = canvas.find_mut(id) {
        item.place.linked = !item.place.linked;
    }
}

/// The toggle between Width and Height. While it's on, typing either side scales the other,
/// and a handle drag keeps the shape unless Shift is held.
pub(super) fn chain(item: &CanvasItem, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let me = cx.entity().downgrade();
    let id = item.id.clone();
    let mut button = rox_panel_kit::ui::icon_button(icons::LINK, false, move |_, _, cx| {
        let id = id.clone();
        me.update(cx, |this, cx| {
            this.change_later("place.linked", move |canvas| toggle_link(canvas, &id), cx)
        })
        .ok();
    })
    .keyed(SharedString::from(format!("canvas-link:{}", item.id)));
    if item.place.linked {
        button = button.bg(palette::alpha(palette::accent(), 0x40));
    }

    let name = rox_i18n::t!("canvas-place-link");
    let note = rox_i18n::t!("canvas-place-link.description");
    div()
        .id(SharedString::from(format!("canvas-link-tip:{}", item.id)))
        .child(button)
        .tooltip(move |window, cx| {
            let (name, note) = (name.clone(), note.clone());
            // A set width and a block per line: text wrapping inside a flex column measures a
            // line tall.
            Tooltip::element(move |_, _| {
                div().w(px(LINK_TIP_W)).child(name.clone()).child(
                    div()
                        .mt(tokens::SPACE_XS)
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(note.clone()),
                )
            })
            .build(window, cx)
        })
        .into_any_element()
}

const LINK_TIP_W: f32 = 260.;

/// As wide as the chain's button, so the bracket's line runs through its middle.
const GUTTER: f32 = 22.;

/// The middle of a size row's label line, where the bracket's ends turn in.
const LABEL_MIDDLE: f32 = 12.;

/// Width over Height with a bracket down the left from one label to the other, broken by the
/// chain, as image editors draw a linked pair.
pub(super) fn bracket(width: Div, chain: AnyElement, height: Div) -> AnyElement {
    let line = || {
        div()
            .ml(px(GUTTER / 2. - 1.))
            .border_l_1()
            .border_color(palette::border_light())
    };
    let row = |gutter: Div, body: Div| {
        div()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_XS)
            .child(gutter.w(px(GUTTER)).flex_none())
            .child(body.flex_1().min_w_0())
    };

    let top = div()
        .flex()
        .flex_col()
        .child(line().mt(px(LABEL_MIDDLE)).flex_1().border_t_1());
    let bottom = div().child(line().h(px(LABEL_MIDDLE)).border_b_1());

    div()
        .flex()
        .flex_col()
        .child(row(top, width.pb(tokens::SPACE_XS)))
        .child(row(div().child(chain), div()))
        .child(row(bottom, height))
        .into_any_element()
}

fn shape_of([width, height]: [f32; 2]) -> f32 {
    if width > 0. && height > 0. {
        width / height
    } else {
        1.
    }
}

fn picture_shape(panel: &CanvasPanel, item: &CanvasItem) -> Option<f32> {
    let Content::Image { asset, .. } = &item.content else {
        return None;
    };

    let pixels = panel.images().ready(asset)?.size(0);
    let (width, height) = (pixels.width.0 as f32, pixels.height.0 as f32);
    (width > 0. && height > 0.).then(|| width / height)
}

fn limit_field(
    panel: &CanvasPanel,
    id: &str,
    axis: usize,
    most: bool,
    limit: Option<f32>,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let field = format!("limit{axis}{}:{id}", if most { "max" } else { "min" });
    if let Some(input) = typing_input(panel, &field) {
        return number_typing(&input);
    }

    let (text, typed) = match limit {
        Some(units) => (SharedString::from(trimmed(units)), trimmed(units)),
        None => (rox_i18n::t!("canvas-length-no-limit"), String::new()),
    };
    let setter = id.to_string();
    let commit = Rc::new(move |canvas: &mut CanvasState, typed: &str| {
        let value = match typed.trim() {
            "" => None,
            typed => match rox_panel_kit::parse_number(typed) {
                Some(v) if v.is_finite() => Some(v.max(0.)),
                _ => return,
            },
        };
        if let Some(item) = canvas.find_mut(&setter) {
            match most {
                false => item.place.min_size[axis] = value,
                true => item.place.max_size[axis] = value,
            }
        }
    });

    number_face(&field)
        .when(limit.is_none(), |d| d.text_color(palette::text_muted()))
        .child(text)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                begin_typing(
                    this,
                    field.clone(),
                    typed.clone(),
                    commit.clone(),
                    window,
                    cx,
                );
            }),
        )
        .into_any_element()
}

/// The pivot as percentages of the item's box. Each change writes the position with it, so the
/// item stays where it draws.
pub(super) fn pivot_rows(
    panel: &CanvasPanel,
    item: &CanvasItem,
    viewport: Viewport,
    cx: &mut Context<CanvasPanel>,
) -> Div {
    let id = item.id.clone();
    let pivot = item.place.pivot();

    let setter = id.clone();
    let centre = rox_panel_kit::ui::small_button(
        rox_i18n::t!("canvas-item-pivot-centre"),
        icons::LOCATE,
        false,
        cx.listener(move |this: &mut CanvasPanel, _, _, cx| {
            let id = setter.clone();
            this.change_later(
                "place.pivot",
                move |canvas| moved_pivot(canvas, &id, viewport, |_| [0.5, 0.5]),
                cx,
            )
        }),
    );
    let mut rows = super::column().child(panel::setting_row_wrap(
        rox_i18n::t!("canvas-item-pivot"),
        Some(rox_i18n::t!("canvas-item-pivot.description")),
        centre,
    ));

    let labels = [
        rox_i18n::t!("canvas-item-pivot-x"),
        rox_i18n::t!("canvas-item-pivot-y"),
    ];
    for (axis, label) in labels.into_iter().enumerate() {
        let setter = id.clone();
        let field = number(
            panel,
            &format!("pivot-{axis}:{id}"),
            pivot[axis] * 100.,
            false,
            move |canvas, percent| {
                moved_pivot(canvas, &setter, viewport, |mut at| {
                    at[axis] = (percent / 100.).clamp(0., 1.);
                    at
                })
            },
            cx,
        );
        let control = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(field)
            .child("%");
        rows = rows.child(panel::setting_row(label, None, control));
    }

    rows
}

fn moved_pivot(
    canvas: &mut CanvasState,
    id: &str,
    viewport: Viewport,
    to: impl FnOnce([f32; 2]) -> [f32; 2],
) {
    let Some(parent) = edit::parent_frame(canvas, id, viewport) else {
        return;
    };

    if let Some(item) = canvas.find_mut(id) {
        let pivot = to(item.place.pivot());
        item.place = edit::with_pivot(item, &parent, pivot);
    }
}

#[cfg(test)]
mod tests {
    use rox_canvas::{CanvasItem, CanvasState};
    use serde_json::json;

    use super::{hugged, links, toggle_link};

    fn canvas(items: serde_json::Value) -> CanvasState {
        serde_json::from_value(json!({ "items": items })).expect("a canvas parses")
    }

    fn group(hug: &str) -> CanvasItem {
        serde_json::from_value(json!({
            "id": "deck",
            "stack": { "axis": "y", "hug": hug },
            "content": { "kind": "group", "items": [] },
        }))
        .expect("an item parses")
    }

    #[test]
    fn the_chain_toggles_the_link() {
        let mut canvas =
            canvas(json!([{ "id": "cover", "content": { "kind": "image", "asset": "a" } }]));
        let linked = |canvas: &CanvasState| canvas.find("cover").expect("there").place.linked;
        assert!(!linked(&canvas));

        toggle_link(&mut canvas, "cover");
        assert!(linked(&canvas));

        toggle_link(&mut canvas, "cover");
        assert!(!linked(&canvas));
    }

    #[test]
    fn the_chain_is_gone_while_a_side_is_hugged() {
        assert!(links(&group("none")));
        assert_eq!(hugged(&group("none")), [false, false]);

        for hug in ["along", "across", "both"] {
            assert!(!links(&group(hug)), "{hug}");
        }
        assert_eq!(hugged(&group("along")), [false, true]);
    }
}
