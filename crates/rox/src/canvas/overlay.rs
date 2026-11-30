use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, Div, ElementId, Entity, Focusable, KeyContext, MouseButton, Render,
    SharedString, Subscription, Window, anchored, deferred, div, prelude::*, px, svg,
};
use gpui_component::Sizable as _;
use gpui_component::button::Button;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::DropdownMenu as _;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_canvas::{
    Align, Anchor, CanvasItem, CanvasState, Case, Content, Fit, Idle, ImageFit, Length,
};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::buttons::{StateCase, StateSpec};
use rox_panel_api::panel::shader as surface;
use rox_panel_api::panel::{
    self, PanelSettings, ScrubState, Tone, ValueEdit, setting_block, setting_row,
};
use rox_panel_api::panel_settings::{self, ShaderSource};
use rox_panel_api::signal_ui::{self, bindable_row, routes::RouteEditor, slots::SlotList};
use rox_panel_kit::ui as settings_ui;
use rox_panel_kit::{PickRow, Tip, search_picker};

use crate::canvas::shader::{self as shader_item, RowState};
use crate::canvas::{cost, looks, states, target, text};
use crate::keymap;
use crate::objects::{self, Dialog};
use crate::panels::canvas::{self, CanvasPanel};
use crate::panels::controls;

mod motion_rows;
mod place_rows;
mod set_rows;
mod slice_rows;
mod stack_rows;
mod target_rows;

const WIDTH: f32 = 340.;

const INDENT: f32 = 12.;

const TURN_RANGE: f32 = 180.;

const SCALE_MIN: f32 = 0.1;
const SCALE_MAX: f32 = 4.;
const FOV_MAX: f32 = 120.;
const PARALLAX_MAX: f32 = 200.;

const ERROR_LINES: usize = 6;

#[derive(Default)]
pub(crate) struct Inspector {
    left: bool,
    typing: Option<Typing>,
    edit: ValueEdit,
    scrubs: Scrubs,
    shader: RowState,
    pattern: Option<PatternField>,
    weighed: Option<Weighed>,
    preview: Option<(String, String)>,
    case_scrubs: RefCell<HashMap<String, ScrubState>>,
    renderers: Option<RendererRows>,
}

type RendererRows = (
    u64,
    Vec<target::Choice>,
    Vec<rox_services::renderers::Renderer>,
);

impl Inspector {
    pub(crate) fn on_left(&self) -> bool {
        self.left
    }

    pub(crate) fn preview(&self) -> Option<(&str, &str)> {
        self.preview
            .as_ref()
            .map(|(id, case)| (id.as_str(), case.as_str()))
    }

    pub(crate) fn value_edit(&self) -> &ValueEdit {
        &self.edit
    }

    pub(crate) fn reweigh(&mut self) {
        self.weighed = None;
    }

    pub(crate) fn toggle_preview(&mut self, id: String, case: &str) {
        let pick = (id, case.to_string());
        self.preview = if self.preview.as_ref() == Some(&pick) {
            None
        } else {
            Some(pick)
        };
    }

    pub(crate) fn scrub(&self, key: &str) -> ScrubState {
        self.case_scrubs
            .borrow_mut()
            .entry(key.to_string())
            .or_default()
            .clone()
    }
}

struct Weighed {
    weight: cost::Weight,
}

struct Typing {
    field: String,
    input: Entity<InputState>,
    _events: Subscription,
}

struct PatternField {
    id: String,
    input: Entity<InputState>,
    held: String,
    _events: Subscription,
}

#[derive(Default)]
struct Scrubs {
    rotation: [ScrubState; 3],
    scale: ScrubState,
    opacity: ScrubState,
    fov: ScrubState,
    parallax: ScrubState,
}

#[derive(Clone)]
struct RowDrag {
    id: String,
    label: SharedString,
}

struct RowDragView(SharedString);

impl Render for RowDragView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(tokens::SPACE_SM)
            .py(px(2.))
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .text_xs()
            .child(self.0.clone())
    }
}

pub(crate) fn render(
    panel: &mut CanvasPanel,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    signal_ui::sync(panel);
    sync_pattern(panel, window, cx);
    let left = panel.inspector.left;

    let mut context = KeyContext::default();
    context.add(canvas::KEY_CONTEXT);
    if !panel.selected.is_empty() {
        context.add(canvas::SELECTED_CONTEXT);
    }

    let shell = div()
        .id("canvas-inspector")
        .key_context(context)
        .absolute()
        .top(tokens::SPACE_SM)
        .when(left, |d| d.left(tokens::SPACE_SM))
        .when(!left, |d| d.right(tokens::SPACE_SM))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .rounded(tokens::RADIUS)
        .bg(palette::bg_menu_opaque())
        .border_1()
        .border_color(palette::border())
        .text_sm()
        .text_color(palette::text());

    let height = (f32::from(panel_height(panel)) - 16.).max(120.);
    let weight = weight(panel);

    let several = panel.selected.several();

    let selected = panel
        .selected
        .primary()
        .filter(|_| !several)
        .and_then(|id| panel.drawn_canvas(cx).find(id).cloned());

    if selected
        .as_ref()
        .is_some_and(|item| matches!(item.content, Content::Target { .. }))
    {
        let generation = rox_services::plugins::generation();
        if panel
            .inspector
            .renderers
            .as_ref()
            .is_none_or(|(seen, ..)| *seen != generation)
        {
            let renderers = rox_services::renderers::all();
            let rows = target::renderer_choices(&renderers);
            panel.inspector.renderers = Some((generation, rows, renderers));
        }
    }

    let body = div()
        .id("canvas-inspector-body")
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_SM)
        .overflow_y_scroll()
        .flex_1()
        .min_h_0()
        .child(tree(panel, cx))
        .child(weight)
        .child(div().h(px(1.)).bg(palette::border()))
        .child(match &selected {
            Some(item) => item_rows(panel, item, window, cx),
            None if several => set_rows::rows(panel, cx),
            None => stage_rows(panel, cx),
        });

    shell
        .w(px(WIDTH))
        .max_h(px(height))
        .flex()
        .flex_col()
        .child(header(panel, cx))
        .child(body)
        .into_any_element()
}

fn panel_height(panel: &CanvasPanel) -> gpui::Pixels {
    px(panel.viewport().height)
}

fn header(panel: &CanvasPanel, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let me = cx.entity().downgrade();
    let on = |f: fn(&mut CanvasPanel, &mut Window, &mut Context<CanvasPanel>)| {
        let me = me.clone();
        move |_: &settings_ui::Press, window: &mut Window, cx: &mut gpui::App| {
            me.update(cx, |this, cx| f(this, window, cx)).ok();
        }
    };

    let side = if panel.inspector.left {
        icons::PANEL_RIGHT
    } else {
        icons::PANEL_LEFT
    };

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .px(tokens::SPACE_SM)
        .py(tokens::SPACE_XS)
        .border_b_1()
        .border_color(palette::border())
        .child(
            div()
                .flex_1()
                .truncate()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("canvas-inspector-title")),
        )
        .child(
            settings_ui::icon_button(icons::PLUS, false, {
                let me = me.clone();
                move |_, window, cx| {
                    let position = window.mouse_position();
                    me.update(cx, |this, cx| {
                        this.open_add_menu(position, None, window, cx)
                    })
                    .ok();
                }
            })
            .keyed("canvas-inspector-add"),
        )
        .child(
            settings_ui::icon_button(icons::ARROW_LEFT, !panel.can_undo(), on(CanvasPanel::undo))
                .keyed("canvas-inspector-undo"),
        )
        .child(
            settings_ui::icon_button(icons::ARROW_RIGHT, !panel.can_redo(), on(CanvasPanel::redo))
                .keyed("canvas-inspector-redo"),
        )
        .child(
            settings_ui::icon_button(
                side,
                false,
                on(|this, _, cx| {
                    this.inspector.left = !this.inspector.left;
                    cx.notify();
                }),
            )
            .keyed("canvas-inspector-side"),
        )
        .child(
            settings_ui::icon_button(icons::MINIMIZE, false, on(|this, _, cx| this.put_away(cx)))
                .keyed("canvas-inspector-collapse"),
        )
        .into_any_element()
}

// ── The item tree ──

fn tree(panel: &CanvasPanel, cx: &mut Context<CanvasPanel>) -> AnyElement {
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

fn weight(panel: &mut CanvasPanel) -> AnyElement {
    let weighed = panel.inspector.weighed.get_or_insert_with(|| {
        let weight = serde_json::to_value(&panel.config)
            .map(cost::weigh_canvas)
            .unwrap_or_default();
        Weighed { weight }
    });

    let weight = weighed.weight;
    let weight = cost::drawing(weight, &panel.config.canvas, |id| panel.target_drawn(id));
    let counts = cost::counts(&weight);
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
        settings_ui::icon_button(icon, false, move |_, window, cx| {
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
        .keyed(ElementId::Name(format!("{key}:{}", item.id).into()))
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
            let name = item.name.clone();
            cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                if event.click_count > 1 {
                    let id = id.clone();
                    begin_typing(
                        this,
                        format!("name:{id}"),
                        name.clone(),
                        Rc::new(move |canvas: &mut CanvasState, text: &str| {
                            if let Some(item) = canvas.find_mut(&id) {
                                item.name = text.trim().to_string();
                            }
                        }),
                        window,
                        cx,
                    );
                    return;
                }

                this.tree_pick(&id, event.modifiers, window, cx);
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
        Content::Target { .. } => icons::APP_WINDOW,
        _ => icons::SQUARE_DASHED,
    }
}

// ── With nothing selected ──

fn stage_rows(panel: &CanvasPanel, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let canvas = &panel.config.canvas;
    let stage = canvas.stage;
    let camera = canvas.camera;
    let scrubs = &panel.inspector.scrubs;

    let fits = [
        (rox_i18n::t!("canvas-fit-anchor"), Fit::Anchor),
        (rox_i18n::t!("canvas-fit-contain"), Fit::Contain),
        (rox_i18n::t!("canvas-fit-cover"), Fit::Cover),
    ];
    let idles = [
        (rox_i18n::t!("canvas-idle-rest"), Idle::Rest),
        (rox_i18n::t!("canvas-idle-hold"), Idle::Hold),
    ];

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(section_label(rox_i18n::t!("canvas-stage")))
        .child(setting_row(
            rox_i18n::t!("canvas-stage-size"),
            None,
            div()
                .flex()
                .gap(tokens::SPACE_XS)
                .child(number(
                    panel,
                    "stage.w",
                    stage.width,
                    false,
                    |s, v| s.stage.width = v.max(1.),
                    cx,
                ))
                .child(number(
                    panel,
                    "stage.h",
                    stage.height,
                    false,
                    |s, v| s.stage.height = v.max(1.),
                    cx,
                )),
        ))
        .child(setting_row(
            rox_i18n::t!("canvas-stage-fit"),
            None,
            panel::choices_shared(
                &fits,
                stage.fit,
                |this: &mut CanvasPanel, fit, cx| {
                    this.change_later("stage.fit", move |s| s.stage.fit = fit, cx)
                },
                cx,
            ),
        ))
        .child(section_label(rox_i18n::t!("canvas-camera")))
        .child(setting_row(
            rox_i18n::t!("canvas-camera-fov"),
            None,
            panel::value_slider_edit(
                &scrubs.fov,
                &panel.inspector.edit,
                camera.fov / FOV_MAX,
                format!("{}°", whole(camera.fov)),
                format!("{:.0}", camera.fov),
                |v| v / FOV_MAX,
                |this: &mut CanvasPanel, f, cx| {
                    this.change_later("camera.fov", move |s| s.camera.fov = f * FOV_MAX, cx)
                },
                cx,
            ),
        ))
        .child(setting_row(
            rox_i18n::t!("canvas-camera-parallax"),
            None,
            panel::value_slider_edit(
                &scrubs.parallax,
                &panel.inspector.edit,
                camera.parallax / PARALLAX_MAX,
                format!("{:.0}", camera.parallax),
                format!("{:.0}", camera.parallax),
                |v| v / PARALLAX_MAX,
                |this: &mut CanvasPanel, f, cx| {
                    this.change_later(
                        "camera.parallax",
                        move |s| s.camera.parallax = f * PARALLAX_MAX,
                        cx,
                    )
                },
                cx,
            ),
        ))
        .child(section_label(rox_i18n::t!("canvas-signals")))
        .child(setting_row(
            rox_i18n::t!("canvas-idle"),
            Some(rox_i18n::t!("canvas-idle.description")),
            panel::choices_shared(
                &idles,
                canvas.idle,
                |this: &mut CanvasPanel, idle, cx| {
                    this.change_later("idle", move |s| s.idle = idle, cx)
                },
                cx,
            ),
        ))
        .into_any_element()
}

// ── With an item selected ──

fn item_rows(
    panel: &CanvasPanel,
    item: &CanvasItem,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let flat = panel.is_flat(item, cx);
    let place = item.place;
    let id = item.id.clone();
    let scrubs = &panel.inspector.scrubs;
    let viewport = panel.viewport();

    let bound = |property: &str| {
        let target = format!("{id}.{property}");
        panel
            .config
            .routes
            .iter()
            .any(|route| route.target == target)
    };

    let mut rows = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(setting_row(
            rox_i18n::t!("canvas-item-anchor"),
            None,
            anchor_picker(vec![id.clone()], Some(place.anchor), cx),
        ))
        .child(arrange_rows(panel, item, flat, cx));

    let axes = [
        rox_i18n::t!("canvas-item-position-x"),
        rox_i18n::t!("canvas-item-position-y"),
        rox_i18n::t!("canvas-item-position-z"),
    ];
    for (axis, label) in axes.into_iter().enumerate() {
        let property = ["x", "y", "z"][axis];
        let control = match axis {
            2 => {
                let setter = id.clone();
                div().child(number(
                    panel,
                    &format!("{property}:{id}"),
                    place.position.z,
                    false,
                    move |canvas, v| {
                        if let Some(item) = canvas.find_mut(&setter) {
                            item.place.position.z = v;
                        }
                    },
                    cx,
                ))
            }
            _ => place_rows::position_control(
                panel,
                &id,
                axis,
                place.position.xy[axis],
                viewport,
                cx,
            ),
        };

        rows = rows.child(bindable_row(
            panel,
            label,
            None,
            format!("{id}.{property}"),
            control,
            cx,
        ));
        if bound(property) {
            rows = rows.child(sway_row(panel, &id, SwayAxis::Position(axis), item, cx));
        }
    }
    let parent_stack = crate::canvas::edit::stack_of(&panel.drawn_canvas(cx), &id);
    if parent_stack.is_some() {
        rows = rows
            .child(stack_rows::offset_note())
            .child(stack_rows::child_rows(panel, item, cx));
    }

    let hugged = item
        .stack
        .map_or([false; 2], |stack| [0, 1].map(|axis| stack.hugs(axis)));
    let in_hug = parent_stack.map_or([false; 2], |stack| [0, 1].map(|axis| stack.hugs(axis)));
    for axis in 0..2 {
        if hugged[axis] {
            rows = rows.child(stack_rows::hugged_row(axis));
        } else {
            rows = rows.child(length_row(panel, &id, axis, place.size[axis], viewport, cx));
            if in_hug[axis] && place.size[axis].is_fraction() {
                rows = rows.child(stack_rows::hug_fraction_note());
            }
        }

        let limits = [place.min_size[axis], place.max_size[axis]];
        if hugged[axis] || place.size[axis].is_fraction() || limits.iter().any(Option::is_some) {
            rows = rows.child(place_rows::limit_rows(panel, &id, axis, limits, cx));
        }
    }
    rows = rows.child(place_rows::aspect_row(panel, item, viewport, cx));

    let axes = [
        rox_i18n::t!("canvas-item-rotation-x"),
        rox_i18n::t!("canvas-item-rotation-y"),
        rox_i18n::t!("canvas-item-rotation-z"),
    ];
    for (axis, label) in axes.into_iter().enumerate() {
        let degrees = place.rotation[axis];
        let readout = format!("{}°", whole(degrees));

        if flat {
            rows = rows.child(setting_row(label, None, inert_readout(readout)));
            continue;
        }

        let property = ["rx", "ry", "rz"][axis];
        let setter = id.clone();
        let slider = panel::value_slider_edit(
            &scrubs.rotation[axis],
            &panel.inspector.edit,
            (degrees + TURN_RANGE) / (2. * TURN_RANGE),
            readout,
            format!("{degrees:.1}"),
            |v| (v + TURN_RANGE) / (2. * TURN_RANGE),
            move |this: &mut CanvasPanel, f, cx| {
                let id = setter.clone();
                let degrees = f * 2. * TURN_RANGE - TURN_RANGE;
                this.change_later(
                    ["rotation.x", "rotation.y", "rotation.z"][axis],
                    move |s| {
                        if let Some(item) = s.find_mut(&id) {
                            item.place.rotation[axis] = degrees;
                        }
                    },
                    cx,
                )
            },
            cx,
        );

        rows = rows.child(bindable_row(
            panel,
            label,
            None,
            format!("{id}.{property}"),
            slider,
            cx,
        ));
        if bound(property) {
            rows = rows.child(sway_row(panel, &id, SwayAxis::Rotation(axis), item, cx));
        }
    }

    let scale_readout = format!("{:.2}", place.scale);
    rows = rows.child(if flat {
        setting_row(
            rox_i18n::t!("canvas-item-scale"),
            None,
            inert_readout(scale_readout),
        )
    } else {
        let setter = id.clone();
        let slider = panel::value_slider_edit(
            &scrubs.scale,
            &panel.inspector.edit,
            (place.scale - SCALE_MIN) / (SCALE_MAX - SCALE_MIN),
            scale_readout,
            format!("{:.2}", place.scale),
            |v| (v - SCALE_MIN) / (SCALE_MAX - SCALE_MIN),
            move |this: &mut CanvasPanel, f, cx| {
                let id = setter.clone();
                this.change_later(
                    "scale",
                    move |s| {
                        if let Some(item) = s.find_mut(&id) {
                            item.place.scale = SCALE_MIN + f * (SCALE_MAX - SCALE_MIN);
                        }
                    },
                    cx,
                )
            },
            cx,
        );
        bindable_row(
            panel,
            rox_i18n::t!("canvas-item-scale"),
            None,
            format!("{id}.scale"),
            slider,
            cx,
        )
    });

    if flat {
        let note = match item.content {
            Content::Shader { .. } => rox_i18n::t!("canvas-shader-flat-note"),
            Content::Text { .. } => rox_i18n::t!("canvas-text-flat-note"),
            _ => rox_i18n::t!("canvas-item-flat-note"),
        };
        rows = rows.child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(note),
        );
    }

    let opacity_id = id.clone();
    let opacity = panel::value_slider_edit(
        &scrubs.opacity,
        &panel.inspector.edit,
        item.opacity,
        rox_i18n::format::format_percent((item.opacity * 100.).round() as f64),
        format!("{:.0}", item.opacity * 100.),
        |v| v / 100.,
        move |this: &mut CanvasPanel, f, cx| {
            let id = opacity_id.clone();
            this.change_later(
                "opacity",
                move |s| {
                    if let Some(item) = s.find_mut(&id) {
                        item.opacity = f;
                    }
                },
                cx,
            )
        },
        cx,
    );
    rows = rows.child(bindable_row(
        panel,
        rox_i18n::t!("canvas-item-opacity"),
        None,
        format!("{id}.opacity"),
        opacity,
        cx,
    ));

    if !matches!(item.content, Content::Grid { .. }) {
        rows = rows.child(command_row(item, cx));
    }
    rows = rows.children(looks::rows(panel, item, cx));
    rows = rows.children(motion_rows::hit_row(item, cx));

    rows.child(actions(item, cx))
        .child(content_rows(panel, item, window, cx))
        .child(state_rows(panel, item, cx))
        .into_any_element()
}

fn command_choices() -> Arc<Vec<PickRow>> {
    static ROWS: rox_i18n::LocaleCache<Arc<Vec<PickRow>>> = rox_i18n::LocaleCache::new();

    ROWS.get(|| {
        let mut rows = vec![PickRow {
            label: rox_i18n::t!("canvas-item-on-click-none"),
            value: None,
            terms: Vec::new(),
            icon: None,
        }];
        rows.extend(controls::command_rows().iter().cloned());
        Arc::new(rows)
    })
}

fn command_row(item: &CanvasItem, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let command = keymap::global_commands().find(|command| command.id == item.action);
    let label = command.map_or_else(
        || rox_i18n::t!("canvas-item-on-click-none"),
        |command| command.label(),
    );
    let current = command.map(|command| SharedString::from(command.id));

    let id = item.id.clone();
    let picker = search_picker(
        "canvas-item-action",
        command_choices(),
        label,
        current,
        rox_i18n::t!("button-editor-action-search"),
        rox_i18n::t!("button-editor-action-empty"),
        move |this: &mut CanvasPanel, picked: Option<String>, cx| {
            let id = id.clone();
            this.change_later(
                "item.action",
                move |canvas| {
                    if let Some(item) = canvas.find_mut(&id) {
                        item.action = picked.unwrap_or_default();
                    }
                },
                cx,
            )
        },
        cx,
    );

    setting_row(
        rox_i18n::t!("canvas-item-on-click"),
        Some(rox_i18n::t!("canvas-item-on-click.description")),
        picker,
    )
    .into_any_element()
}

fn state_rows(panel: &CanvasPanel, item: &CanvasItem, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let picker = state_picker(item, cx);

    let mut rows = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(setting_row(
            rox_i18n::t!("button-editor-state"),
            None,
            picker,
        ));

    if let Some(spec) = states::followed(item) {
        rows = rows.child(motion_rows::ease_row(item, cx));

        let shown = |case: &&StateCase| {
            item.cases
                .iter()
                .find(|held| held.when == case.id)
                .is_none_or(|held| held.visible)
        };
        let hint = (!item.cases.iter().any(Case::moves))
            .then(|| spec.cases.iter().find(shown))
            .flatten()
            .map(|case| case.id);

        for case in spec.cases {
            rows = rows.child(case_block(
                panel,
                item,
                spec,
                case,
                hint == Some(case.id),
                cx,
            ));
        }
    }

    rows.into_any_element()
}

fn state_picker(item: &CanvasItem, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let followed = states::followed(item);
    let label = followed.map_or_else(
        || rox_i18n::t!("button-editor-state-none"),
        |spec| rox_i18n::t!(spec.label_key),
    );
    let current = followed.map(|spec| spec.id);

    let me = cx.entity().downgrade();
    let id = item.id.clone();
    let pick = move |state: &'static str| {
        let (me, id) = (me.clone(), id.clone());
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
            let id = id.clone();
            me.update(cx, |this, cx| {
                this.inspector.preview = None;
                this.change_later(
                    "item.state",
                    move |canvas| {
                        if let Some(item) = canvas.find_mut(&id) {
                            states::set_state(item, state.to_string());
                        }
                    },
                    cx,
                )
            })
            .ok();
        }
    };

    Button::new("canvas-item-state")
        .label(label)
        .small()
        .outline()
        .dropdown_menu(move |mut menu, _, _| {
            menu = menu.scrollable(true).item(
                PopupMenuItem::new(rox_i18n::t!("button-editor-state-none"))
                    .checked(current.is_none())
                    .on_click(pick("")),
            );

            for (heading, specs) in states::picker_groups() {
                let heading = rox_i18n::t!(heading);
                menu = menu.item(PopupMenuItem::separator()).item(
                    PopupMenuItem::element(move |_, _| {
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(heading.clone())
                    })
                    .disabled(true),
                );
                for spec in specs {
                    menu = menu.item(
                        PopupMenuItem::new(rox_i18n::t!(spec.label_key))
                            .checked(current == Some(spec.id))
                            .on_click(pick(spec.id)),
                    );
                }
            }
            menu
        })
        .into_any_element()
}

fn case_block(
    panel: &CanvasPanel,
    item: &CanvasItem,
    spec: &'static StateSpec,
    case: &'static StateCase,
    hint: bool,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let entry = item
        .cases
        .iter()
        .find(|held| held.when == case.id)
        .cloned()
        .unwrap_or_default();
    let previewing = panel.previewing(item, case.id);

    let me = cx.entity().downgrade();
    let preview_id = item.id.clone();
    let mut eye = settings_ui::icon_button(icons::EYE, false, move |_, _, cx| {
        let id = preview_id.clone();
        me.update(cx, |this, cx| {
            this.inspector.preview = (!previewing).then(|| (id, case.id.to_string()));
            cx.notify();
        })
        .ok();
    })
    .keyed(ElementId::Name(
        format!("canvas-case-preview:{}:{}", spec.id, case.id).into(),
    ));
    if previewing {
        eye = eye.bg(palette::alpha(palette::accent(), 0x40));
    }
    let eye = Tip::keyed(
        ElementId::Name(format!("canvas-case-preview-tip:{}", case.id).into()),
        rox_i18n::t!("canvas-case-preview"),
    )
    .apply(div().child(eye));

    let header = settings_ui::block_header(
        div()
            .text_xs()
            .text_color(if previewing {
                palette::accent()
            } else {
                palette::text_muted()
            })
            .child(rox_i18n::t!(case.label_key)),
        eye,
    );

    let show = {
        let (id, when) = (item.id.clone(), case.id);
        panel::toggle(
            entry.visible,
            move |this: &mut CanvasPanel, on, cx| {
                edit_case(this, &id, when, "case.visible", move |c| c.visible = on, cx)
            },
            cx,
        )
    };
    let mut body = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(header)
        .child(setting_row(rox_i18n::t!("canvas-case-show"), None, show));

    if entry.visible {
        body = body.child(case_opacity(panel, item, case.id, entry.opacity, cx));

        match &item.content {
            Content::Image { .. } => body = body.child(case_image(&item.id, case.id, &entry, cx)),
            Content::Text { .. } => body = body.child(case_color(&item.id, case.id, &entry, cx)),
            _ => {}
        }
        body = body.children(looks::case_rows(panel, item, case.id, cx));
        body = body.children(case_moves(item, case.id, &entry, hint && !previewing, cx));
    }

    div()
        .id(SharedString::from(format!("canvas-case-{}", case.id)))
        .child(settings_ui::nested(body))
        .into_any_element()
}

fn case_moves(
    item: &CanvasItem,
    when: &'static str,
    entry: &Case,
    hint: bool,
    cx: &mut Context<CanvasPanel>,
) -> Vec<AnyElement> {
    let mut rows = Vec::new();

    let mut row = |label: SharedString, own: bool, key: &'static str, reset: fn(&mut Case)| {
        let control = if own {
            let id = item.id.clone();
            let me = cx.entity().downgrade();
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(rox_i18n::t!("canvas-case-own"))
                .child(
                    settings_ui::small_button(
                        rox_i18n::t!("canvas-case-reset"),
                        icons::REFRESH_CW,
                        false,
                        move |_, _, cx| {
                            let id = id.clone();
                            me.update(cx, |this, cx| edit_case(this, &id, when, key, reset, cx))
                                .ok();
                        },
                    )
                    .keyed(ElementId::Name(format!("{key}:{when}").into())),
                )
                .into_any_element()
        } else {
            inert_readout(rox_i18n::t!("canvas-case-items").to_string())
        };
        rows.push(setting_row(label, None, control).into_any_element());
    };

    row(
        rox_i18n::t!("canvas-case-place"),
        entry.place.is_some(),
        "case.place",
        |case| case.place = None,
    );
    if matches!(item.content, Content::Group { .. }) {
        row(
            rox_i18n::t!("canvas-case-stack"),
            entry.stack.is_some(),
            "case.stack",
            |case| case.stack = None,
        );
    }

    if hint {
        rows.push(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("canvas-case-place-hint"))
                .into_any_element(),
        );
    }

    rows
}

fn edit_case(
    this: &mut CanvasPanel,
    id: &str,
    when: &'static str,
    key: &'static str,
    edit: impl FnOnce(&mut Case) + 'static,
    cx: &mut Context<CanvasPanel>,
) {
    let id = id.to_string();
    this.change_later(
        key,
        move |canvas| {
            if let Some(item) = canvas.find_mut(&id) {
                states::edit_case(item, when, edit);
            }
        },
        cx,
    );
}

fn case_opacity(
    panel: &CanvasPanel,
    item: &CanvasItem,
    when: &'static str,
    opacity: f32,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let scrub = panel
        .inspector
        .case_scrubs
        .borrow_mut()
        .entry(when.to_string())
        .or_default()
        .clone();

    let id = item.id.clone();
    let slider = panel::value_slider_edit_sized(
        &scrub,
        &panel.inspector.edit,
        opacity,
        rox_i18n::format::format_percent((opacity * 100.).round() as f64),
        format!("{:.0}", opacity * 100.),
        1.,
        panel::SliderWidth::Fill,
        panel::SLIDER_STEP,
        |v| v / 100.,
        move |this: &mut CanvasPanel, f, cx| {
            edit_case(
                this,
                &id,
                when,
                "case.opacity",
                move |c| c.opacity = f.clamp(0., 1.),
                cx,
            )
        },
        cx,
    );

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_MD)
        .child(div().flex_none().child(rox_i18n::t!("canvas-item-opacity")))
        .child(div().flex_1().min_w_0().child(slider))
        .into_any_element()
}

fn case_image(
    id: &str,
    when: &'static str,
    entry: &Case,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let label = if entry.asset.is_empty() {
        rox_i18n::t!("canvas-case-same-image")
    } else {
        SharedString::from(entry.asset.clone())
    };

    let me = cx.entity().downgrade();
    let id = id.to_string();
    let pick = settings_ui::small_button(label, icons::IMAGE, false, move |_, window, cx| {
        let position = window.mouse_position();
        let me = me.clone();
        let id = id.clone();
        let menu = PopupMenu::build(window, cx, {
            let me = me.clone();
            move |mut menu, _, _| {
                let mut choices = vec![(
                    String::new(),
                    rox_i18n::t!("canvas-case-same-image").to_string(),
                )];
                choices.extend(canvas::image_assets());

                for (asset, file) in choices {
                    let me = me.clone();
                    let id = id.clone();
                    menu = menu.item(PopupMenuItem::new(SharedString::from(file)).on_click(
                        move |_, window, cx| {
                            let id = id.clone();
                            let asset = asset.clone();
                            me.update(cx, |this, cx| {
                                this.change(
                                    |canvas| {
                                        if let Some(item) = canvas.find_mut(&id) {
                                            states::edit_case(item, when, |c| c.asset = asset);
                                        }
                                    },
                                    window,
                                    cx,
                                )
                            })
                            .ok();
                        },
                    ));
                }
                menu
            }
        });
        me.update(cx, |this, cx| this.open_menu(position, menu, window, cx))
            .ok();
    })
    .keyed(ElementId::Name(format!("canvas-case-image:{when}").into()));

    setting_row(rox_i18n::t!("canvas-image-asset"), None, pick).into_any_element()
}

fn case_color(
    id: &str,
    when: &'static str,
    entry: &Case,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let mut roles = vec![(String::new(), rox_i18n::t!("canvas-case-same-color"))];
    roles.extend(text_roles(&entry.color));

    let id = id.to_string();
    let picker = panel::picker(
        "canvas-case-color",
        entry.color.clone(),
        roles,
        false,
        move |this: &mut CanvasPanel, role: String, cx| {
            edit_case(this, &id, when, "case.color", move |c| c.color = role, cx)
        },
        cx,
    );

    setting_row(rox_i18n::t!("canvas-text-color"), None, picker).into_any_element()
}

fn actions(item: &CanvasItem, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let me = cx.entity().downgrade();
    let button =
        |label: SharedString,
         icon: &'static str,
         key: &'static str,
         f: fn(&mut CanvasPanel, &mut Window, &mut Context<CanvasPanel>)| {
            let me = me.clone();
            settings_ui::small_button(label, icon, false, move |_, window, cx| {
                me.update(cx, |this, cx| f(this, window, cx)).ok();
            })
            .keyed(key)
        };

    let is_group = matches!(item.content, Content::Group { .. });

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(tokens::SPACE_XS)
        .child(if is_group {
            button(
                rox_i18n::t!("canvas-ungroup"),
                icons::LAYERS,
                "canvas-ungroup",
                CanvasPanel::ungroup_selected,
            )
        } else {
            button(
                rox_i18n::t!("canvas-group"),
                icons::LAYERS,
                "canvas-group",
                CanvasPanel::group_selected,
            )
        })
        .child(button(
            rox_i18n::t!("canvas-delete"),
            icons::TRASH,
            "canvas-delete",
            CanvasPanel::delete_selected,
        ))
        .child(button(
            rox_i18n::t!("canvas-export-object"),
            icons::UPLOAD,
            "canvas-export-object",
            |this, window, cx| {
                if let Some(id) = this.selected.primary().map(str::to_string) {
                    objects::open_export(this, &id, window, cx);
                }
            },
        ))
        .into_any_element()
}

type ToolPress = Rc<dyn Fn(&mut CanvasPanel, &mut Window, &mut Context<CanvasPanel>)>;

pub(super) fn tool(
    icon: &'static str,
    tip: SharedString,
    key: String,
    inert: bool,
    press: ToolPress,
    cx: &mut Context<CanvasPanel>,
) -> gpui::Stateful<Div> {
    let me = cx.entity().downgrade();
    div()
        .id(SharedString::from(format!("{key}-tip")))
        .child(
            settings_ui::icon_button(icon, inert, move |_, window, cx| {
                let press = press.clone();
                me.update(cx, |this, cx| press(this, window, cx)).ok();
            })
            .keyed(SharedString::from(key)),
        )
        .tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
        })
}

pub(super) fn line_face(
    line: crate::canvas::align::Line,
) -> (&'static str, &'static str, &'static str) {
    use crate::canvas::align::Line;

    match line {
        Line::Left => (icons::ALIGN_START_VERTICAL, "canvas-align-left", "left"),
        Line::CenterX => (
            icons::ALIGN_CENTER_VERTICAL,
            "canvas-align-center-x",
            "center-x",
        ),
        Line::Right => (icons::ALIGN_END_VERTICAL, "canvas-align-right", "right"),
        Line::Top => (icons::ALIGN_START_HORIZONTAL, "canvas-align-top", "top"),
        Line::CenterY => (
            icons::ALIGN_CENTER_HORIZONTAL,
            "canvas-align-center-y",
            "center-y",
        ),
        Line::Bottom => (icons::ALIGN_END_HORIZONTAL, "canvas-align-bottom", "bottom"),
    }
}

pub(super) fn order_tools(cx: &mut Context<CanvasPanel>) -> Vec<gpui::Stateful<Div>> {
    [
        (icons::BRING_TO_FRONT, "canvas-bring-to-front", "front"),
        (icons::ARROW_UP, "canvas-bring-forward", "forward"),
        (icons::ARROW_DOWN, "canvas-send-back", "back"),
        (icons::SEND_TO_BACK, "canvas-send-to-back", "to-back"),
    ]
    .into_iter()
    .map(|(icon, tip, key)| {
        let press: ToolPress = match key {
            "front" => Rc::new(|this, window, cx| this.end_depth(true, window, cx)),
            "forward" => Rc::new(|this, window, cx| this.step_depth(true, window, cx)),
            "back" => Rc::new(|this, window, cx| this.step_depth(false, window, cx)),
            _ => Rc::new(|this, window, cx| this.end_depth(false, window, cx)),
        };
        tool(
            icon,
            rox_i18n::t!(tip),
            format!("canvas-order-{key}"),
            false,
            press,
            cx,
        )
    })
    .collect()
}

pub(super) fn tool_row(tools: Vec<gpui::Stateful<Div>>) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(2.))
        .children(tools)
}

fn arrange_rows(
    panel: &CanvasPanel,
    item: &CanvasItem,
    flat: bool,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    use crate::canvas::align::{Arrange, Line};

    let locked = item.locked;
    let in_group = crate::canvas::edit::path_to(&panel.config.canvas.items, &item.id)
        .is_some_and(|path| path.len() > 1);
    let (to, tip_key) = match in_group {
        true => (
            rox_i18n::t!("canvas-align-to-group"),
            "canvas-align-tip-group",
        ),
        false => (
            rox_i18n::t!("canvas-align-to-stage"),
            "canvas-align-tip-stage",
        ),
    };
    let stack = crate::canvas::edit::stack_of(&panel.drawn_canvas(cx), &item.id);
    let stacked = |arrange: Arrange| {
        stack.is_some_and(|stack| !crate::canvas::align::free_in(arrange, stack))
    };
    let tip = |name: &str, arrange: Arrange| {
        let tool = rox_i18n::t!(name).to_string();
        match stacked(arrange) {
            true => rox_i18n::t!("canvas-stack-align-off", tool = tool),
            false => rox_i18n::t!(tip_key, tool = tool),
        }
    };

    let mut align_tools: Vec<gpui::Stateful<Div>> = Line::ALL
        .into_iter()
        .map(|line| {
            let (icon, name, key) = line_face(line);
            let arrange = Arrange::Align(line);
            tool(
                icon,
                tip(name, arrange),
                format!("canvas-align-{key}"),
                locked || stacked(arrange),
                Rc::new(move |this, window, cx| this.arrange_selected(arrange, window, cx)),
                cx,
            )
        })
        .collect();
    align_tools.push(tool(
        icons::FILL,
        tip("canvas-align-fill", Arrange::Fill),
        "canvas-align-fill".into(),
        locked || stacked(Arrange::Fill),
        Rc::new(|this, window, cx| this.arrange_selected(Arrange::Fill, window, cx)),
        cx,
    ));
    align_tools.push(tool(
        icons::RATIO,
        tip("canvas-align-fit", Arrange::Fit),
        "canvas-align-fit".into(),
        locked || stacked(Arrange::Fit),
        Rc::new(|this, window, cx| this.arrange_selected(Arrange::Fit, window, cx)),
        cx,
    ));

    let turned = !flat
        && item
            .place
            .rotation
            .iter()
            .any(|degrees| degrees.abs() > f32::EPSILON);
    let align = tool_row(align_tools).when(turned, |d| {
        d.child(
            div()
                .w_full()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("canvas-align-turned")),
        )
    });

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(setting_block(to, None, None, align))
        .child(setting_block(
            rox_i18n::t!("canvas-order"),
            None,
            None,
            tool_row(order_tools(cx)),
        ))
        .into_any_element()
}

#[derive(Clone, Copy)]
enum SwayAxis {
    Position(usize),
    Rotation(usize),
}

fn sway_row(
    panel: &CanvasPanel,
    id: &str,
    sway: SwayAxis,
    item: &CanvasItem,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let (field, value, description) = match sway {
        SwayAxis::Position(axis) => (
            format!("sway.{axis}:{id}"),
            item.sway.position[axis],
            rox_i18n::t!("canvas-item-sway.units"),
        ),
        SwayAxis::Rotation(axis) => (
            format!("sway.r{axis}:{id}"),
            item.sway.rotation[axis],
            rox_i18n::t!("canvas-item-sway.degrees"),
        ),
    };

    let setter = id.to_string();
    let amount = number(
        panel,
        &field,
        value,
        false,
        move |canvas, v| {
            if let Some(item) = canvas.find_mut(&setter) {
                match sway {
                    SwayAxis::Position(axis) => item.sway.position[axis] = v,
                    SwayAxis::Rotation(axis) => item.sway.rotation[axis] = v,
                }
            }
        },
        cx,
    );

    div()
        .id(SharedString::from(format!("canvas-{field}")))
        .child(settings_ui::nested(setting_row(
            rox_i18n::t!("canvas-item-sway"),
            Some(description),
            amount,
        )))
        .into_any_element()
}

fn content_rows(
    panel: &CanvasPanel,
    item: &CanvasItem,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    match &item.content {
        Content::Image { asset, fit, slice } => {
            let drawn = panel.drawn_asset(item).unwrap_or(asset);
            image_rows(panel, &item.id, asset, drawn, *fit, *slice, cx)
        }
        Content::Shader { .. } => shader_rows(panel, item, window, cx),
        Content::Text {
            font,
            size,
            color,
            align,
            ..
        } => text_rows(panel, &item.id, font.clone(), *size, color, *align, cx),
        Content::Target {
            owner,
            width,
            height,
            ..
        } => target_rows(panel, item, owner, [*width, *height], cx),
        Content::Group { .. } => stack_rows::rows(panel, item, panel.viewport(), cx),
        _ => div().into_any_element(),
    }
}

fn image_rows(
    panel: &CanvasPanel,
    id: &str,
    asset: &str,
    drawn: &str,
    fit: ImageFit,
    slice: Option<[u32; 4]>,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let fits = [
        (rox_i18n::t!("canvas-image-fit-contain"), ImageFit::Contain),
        (rox_i18n::t!("canvas-image-fit-cover"), ImageFit::Cover),
        (rox_i18n::t!("canvas-image-fit-stretch"), ImageFit::Stretch),
    ];

    let me = cx.entity().downgrade();
    let picker_id = id.to_string();
    let pick = settings_ui::small_button(
        SharedString::from(asset.to_string()),
        icons::IMAGE,
        false,
        move |_, window, cx| {
            let position = window.mouse_position();
            let id = picker_id.clone();
            let me = me.clone();
            let menu = PopupMenu::build(window, cx, {
                let me = me.clone();
                move |mut menu, _, _| {
                    for (asset, file) in canvas::image_assets() {
                        let me = me.clone();
                        let id = id.clone();
                        menu = menu.item(PopupMenuItem::new(SharedString::from(file)).on_click(
                            move |_, window, cx| {
                                let id = id.clone();
                                let asset = asset.clone();
                                me.update(cx, |this, cx| {
                                    this.change(
                                        |canvas| {
                                            if let Some(CanvasItem {
                                                content: Content::Image { asset: held, .. },
                                                ..
                                            }) = canvas.find_mut(&id)
                                            {
                                                *held = asset;
                                            }
                                        },
                                        window,
                                        cx,
                                    )
                                })
                                .ok();
                            },
                        ));
                    }
                    menu
                }
            });
            me.update(cx, |this, cx| this.open_menu(position, menu, window, cx))
                .ok();
        },
    )
    .keyed("canvas-image-asset");

    let fit_id = id.to_string();
    let sliced = slice.is_some();
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(setting_row(rox_i18n::t!("canvas-image-asset"), None, pick))
        .when(!sliced, |d| {
            d.child(setting_row(
                rox_i18n::t!("canvas-image-fit"),
                None,
                panel::choices_shared(
                    &fits,
                    fit,
                    move |this: &mut CanvasPanel, picked, cx| {
                        let id = fit_id.clone();
                        this.change_later(
                            "image.fit",
                            move |s| {
                                if let Some(CanvasItem {
                                    content: Content::Image { fit, .. },
                                    ..
                                }) = s.find_mut(&id)
                                {
                                    *fit = picked;
                                }
                            },
                            cx,
                        )
                    },
                    cx,
                ),
            ))
        })
        .child(slice_rows::rows(panel, id, drawn, slice, cx))
        .into_any_element()
}

pub(crate) const TARGET_PRESETS: [(&str, [u32; 2]); 3] = [
    ("720p", [1280, 720]),
    ("1080p", [1920, 1080]),
    ("4K", [3840, 2160]),
];

fn target_rows(
    panel: &CanvasPanel,
    item: &CanvasItem,
    owner: &str,
    size: [u32; 2],
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    fn edit_target(
        id: &str,
        f: impl Fn(&mut String, &mut u32, &mut u32) + 'static,
    ) -> impl FnOnce(&mut CanvasState) + 'static {
        let id = id.to_string();
        move |canvas| {
            if let Some(CanvasItem {
                content:
                    Content::Target {
                        owner,
                        width,
                        height,
                        ..
                    },
                ..
            }) = canvas.find_mut(&id)
            {
                f(owner, width, height);
            }
        }
    }

    let rows = panel
        .inspector
        .renderers
        .as_ref()
        .map(|(_, rows, _)| rows.clone())
        .unwrap_or_default();
    let off: Vec<String> = rows
        .iter()
        .filter(|choice| choice.ready == target::Readiness::Off)
        .map(|choice| choice.owner.clone())
        .collect();
    let mut choices: Vec<(String, SharedString)> = rows
        .iter()
        .map(|choice| (choice.owner.clone(), choice.shown()))
        .collect();
    if !choices.iter().any(|(listed, _)| listed == owner) {
        let shown = match crate::canvas::target::renderer_id(owner) {
            Some(id) => rox_i18n::t!("canvas-target-not-installed", id = id),
            None => rox_i18n::t!("canvas-target-renderer-none"),
        };
        choices.insert(0, (owner.to_string(), shown));
    }

    let owner_id = item.id.clone();
    let renderer = panel::picker(
        "canvas-target-renderer",
        owner.to_string(),
        choices,
        false,
        move |this: &mut CanvasPanel, picked: String, cx| {
            if off.contains(&picked) {
                this.ask_enable_later(picked.clone(), cx);
            }

            let id = owner_id.clone();
            this.change_later(
                "target.owner",
                move |canvas| {
                    if let Some(CanvasItem {
                        content:
                            Content::Target {
                                owner,
                                config,
                                aside,
                                ..
                            },
                        ..
                    }) = canvas.find_mut(&id)
                    {
                        crate::canvas::target_settings::switch(config, aside, owner, &picked);
                        *owner = picked;
                    }
                },
                cx,
            )
        },
        cx,
    );

    let ranges = [
        rox_services::renderers::WIDTHS,
        rox_services::renderers::HEIGHTS,
    ];
    let labels = [
        rox_i18n::t!("canvas-target-pixels-wide"),
        rox_i18n::t!("canvas-target-pixels-high"),
    ];
    let fields: Vec<Div> = labels
        .into_iter()
        .enumerate()
        .map(|(axis, label)| {
            let setter = item.id.clone();
            let range = ranges[axis].clone();
            let value = number(
                panel,
                &format!("target.size{axis}:{}", item.id),
                size[axis] as f32,
                true,
                move |canvas, v| {
                    let pixels = (v.round().max(0.) as u32).clamp(*range.start(), *range.end());
                    edit_target(&setter, move |_, width, height| match axis {
                        0 => *width = pixels,
                        _ => *height = pixels,
                    })(canvas)
                },
                cx,
            );
            setting_row(label, None, value)
        })
        .collect();

    let presets: Vec<(SharedString, [u32; 2])> = TARGET_PRESETS
        .iter()
        .map(|(label, size)| (SharedString::from(*label), *size))
        .collect();
    let preset_id = item.id.clone();
    let chips = panel::choices_shared(
        &presets,
        size,
        move |this: &mut CanvasPanel, [w, h]: [u32; 2], cx| {
            this.change_later(
                "target.size",
                edit_target(&preset_id, move |_, width, height| {
                    *width = w;
                    *height = h;
                }),
                cx,
            )
        },
        cx,
    );

    let resolution = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .children(fields);

    let rests = matches!(item.content, Content::Target { rests: true, .. });
    let rest_id = item.id.clone();
    let rest = panel::toggle(
        rests,
        move |this: &mut CanvasPanel, on, cx| {
            let id = rest_id.clone();
            this.change_later(
                "target.rests",
                move |canvas| {
                    if let Some(CanvasItem {
                        content: Content::Target { rests, .. },
                        ..
                    }) = canvas.find_mut(&id)
                    {
                        *rests = on;
                    }
                },
                cx,
            )
        },
        cx,
    );

    let prompts = matches!(item.content, Content::Target { prompt: true, .. });
    let prompt_id = item.id.clone();
    let prompt = panel::toggle(
        prompts,
        move |this: &mut CanvasPanel, on, cx| {
            let id = prompt_id.clone();
            this.change_later(
                "target.prompt",
                move |canvas| {
                    if let Some(CanvasItem {
                        content: Content::Target { prompt, .. },
                        ..
                    }) = canvas.find_mut(&id)
                    {
                        *prompt = on;
                    }
                },
                cx,
            )
        },
        cx,
    );

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(setting_row(
            rox_i18n::t!("canvas-target-renderer"),
            None,
            renderer,
        ))
        .child(target_rows::sizing(
            item,
            setting_block(
                rox_i18n::t!("canvas-target-resolution"),
                None,
                Some(chips.into_any_element()),
                resolution,
            ),
            cx,
        ))
        .children(target_rows::settings(panel, item, owner, cx))
        .child(setting_row(
            rox_i18n::t!("canvas-target-rests"),
            rox_i18n::try_translate("canvas-target-rests.description"),
            rest,
        ))
        .child(setting_row(
            rox_i18n::t!("canvas-target-prompt"),
            rox_i18n::try_translate("canvas-target-prompt.description"),
            prompt,
        ))
        .children(target_status(panel, item, owner, cx))
        .children(target_signals(panel, owner, cx))
        .into_any_element()
}

fn target_signals(
    panel: &CanvasPanel,
    owner: &str,
    cx: &mut Context<CanvasPanel>,
) -> Option<AnyElement> {
    let (_, _, renderers) = panel.inspector.renderers.as_ref()?;
    let missing = panel.missing_signals(owner, renderers);
    if missing.is_empty() {
        return None;
    }

    let words = target::words_for(&missing, &panel.state().signals.pool());
    let owner = owner.to_string();
    let add = settings_ui::small_button(
        rox_i18n::t!("canvas-target-signals-add"),
        icons::PLUS,
        false,
        cx.listener(move |this, _, _, cx| this.add_wanted_signals(&owner, cx)),
    )
    .keyed("canvas-target-signals-add");

    Some(
        setting_block(
            rox_i18n::t!("canvas-target-signals"),
            None,
            Some(add.into_any_element()),
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!(
                    "canvas-target-signals-missing",
                    signals = words.join(", ")
                )),
        )
        .into_any_element(),
    )
}

fn target_status(
    panel: &CanvasPanel,
    item: &CanvasItem,
    owner: &str,
    cx: &mut Context<CanvasPanel>,
) -> Option<AnyElement> {
    let status = panel.target_status(item)?;
    let fix = target::status_fix(target::renderer_id(owner), &status).map(|fix| {
        let owner = owner.to_string();
        let id = item.id.clone();
        target::fix_button(
            fix,
            move |this: &mut CanvasPanel, fix, window, cx| match fix {
                target::Fix::SwitchOn => this.ask_enable(&owner, false, window, cx),
                target::Fix::Settings => {
                    panel_settings::open_app_page(canvas::RENDERERS_PAGE, window, cx)
                }
                target::Fix::StartAgain => {
                    this.start_target_again(&id);
                    cx.notify();
                }
                target::Fix::Catalog => {
                    if let Some(renderer) = target::renderer_id(&owner) {
                        crate::catalog_window::open_package(renderer, cx);
                    }
                }
            },
            cx,
        )
    });

    Some(
        setting_block(
            rox_i18n::t!("canvas-target-status"),
            None,
            fix,
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(target::status_words(target::renderer_id(owner), &status)),
        )
        .into_any_element(),
    )
}

pub(crate) fn text_roles(color: &str) -> Vec<(String, SharedString)> {
    let mut roles: Vec<(String, SharedString)> = Vec::new();
    if !color.is_empty() && !palette::ROLES.iter().any(|role| role.name == color) {
        roles.push((color.to_string(), SharedString::from(color.to_string())));
    }
    roles.extend(
        palette::ROLES
            .iter()
            .map(|role| (role.name.to_string(), settings_ui::role_label(role.name))),
    );

    roles
}

fn sync_pattern(panel: &mut CanvasPanel, window: &mut Window, cx: &mut Context<CanvasPanel>) {
    let selected = panel
        .selected
        .primary()
        .and_then(|id| panel.config.canvas.find(id))
        .and_then(|item| match &item.content {
            Content::Text { text, .. } => Some((item.id.clone(), text.clone())),
            _ => None,
        });
    let Some((id, held)) = selected else {
        panel.inspector.pattern = None;
        return;
    };

    if let Some(field) = &mut panel.inspector.pattern
        && field.id == id
    {
        if field.held != held {
            field.held = held.clone();
            field
                .input
                .update(cx, |input, cx| input.set_value(held, window, cx));
        }
        return;
    }

    let input = cx.new(|cx| InputState::new(window, cx).default_value(held.clone()));
    let target = id.clone();
    let events = cx.subscribe_in(
        &input,
        window,
        move |this: &mut CanvasPanel, input, event: &InputEvent, window, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }

            let typed = input.read(cx).value().to_string();
            if let Some(field) = &mut this.inspector.pattern
                && field.id == target
            {
                field.held = typed.clone();
            }

            let same = this.config.canvas.find(&target).is_some_and(
                |item| matches!(&item.content, Content::Text { text, .. } if *text == typed),
            );
            if same {
                return;
            }

            let target = target.clone();
            this.change_keyed(
                Some("text.pattern"),
                move |canvas| {
                    if let Some(CanvasItem {
                        content: Content::Text { text, .. },
                        ..
                    }) = canvas.find_mut(&target)
                    {
                        *text = typed;
                    }
                },
                window,
                cx,
            );
        },
    );

    panel.inspector.pattern = Some(PatternField {
        id,
        input,
        held,
        _events: events,
    });
}

fn text_rows(
    panel: &CanvasPanel,
    id: &str,
    font: Option<String>,
    size: f32,
    color: &str,
    align: Align,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    fn edit_text(
        id: &str,
        f: impl Fn(&mut Option<String>, &mut f32, &mut String, &mut Align) + 'static,
    ) -> impl FnOnce(&mut CanvasState) + 'static {
        let id = id.to_string();
        move |canvas| {
            if let Some(CanvasItem {
                content:
                    Content::Text {
                        font,
                        size,
                        color,
                        align,
                        ..
                    },
                ..
            }) = canvas.find_mut(&id)
            {
                f(font, size, color, align);
            }
        }
    }

    let note = panel
        .text_error(id)
        .map(|error| panel::PatternNote::Wrong(error.into()));
    let pattern = panel.inspector.pattern.as_ref().map(|field| {
        div()
            .key_context("SearchInput")
            .child(panel::pattern_input(
                "canvas-text-pattern",
                &field.input,
                text::PLACEHOLDERS,
                Vec::new(),
                note,
            ))
            .into_any_element()
    });

    let font_id = id.to_string();
    let font_row = panel::font_picker(
        "canvas-text-font",
        font,
        move |this: &mut CanvasPanel, family: Option<String>, cx| {
            this.change_later(
                "text.font",
                edit_text(&font_id, move |font, _, _, _| *font = family.clone()),
                cx,
            )
        },
        cx,
    );

    let size_id = id.to_string();
    let size_field = number(
        panel,
        &format!("text.size:{id}"),
        size,
        false,
        move |canvas, v| edit_text(&size_id, move |_, size, _, _| *size = v.max(1.))(canvas),
        cx,
    );

    let color_id = id.to_string();
    let color_row = panel::picker(
        "canvas-text-color",
        color.to_string(),
        text_roles(color),
        false,
        move |this: &mut CanvasPanel, role: String, cx| {
            this.change_later(
                "text.color",
                edit_text(&color_id, move |_, _, color, _| *color = role.clone()),
                cx,
            )
        },
        cx,
    );

    let align_id = id.to_string();
    let align_row = panel::icon_choices(
        &[
            (icons::ALIGN_LEFT, Align::Left),
            (icons::ALIGN_CENTER, Align::Center),
            (icons::ALIGN_RIGHT, Align::Right),
        ],
        align,
        move |this: &mut CanvasPanel, picked: Align, cx| {
            this.change_later(
                "text.align",
                edit_text(&align_id, move |_, _, _, align| *align = picked),
                cx,
            )
        },
        cx,
    );

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .children(
            pattern.map(|pattern| setting_block(rox_i18n::t!("canvas-text"), None, None, pattern)),
        )
        .child(setting_row(
            rox_i18n::t!("canvas-text-font"),
            None,
            font_row,
        ))
        .child(setting_row(
            rox_i18n::t!("canvas-text-size"),
            None,
            size_field,
        ))
        .child(setting_row(
            rox_i18n::t!("canvas-text-color"),
            None,
            color_row,
        ))
        .child(setting_row(rox_i18n::t!("align-row"), None, align_row))
        .into_any_element()
}

fn shader_rows(
    panel: &CanvasPanel,
    item: &CanvasItem,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let Some(shader) = shader_item::of(item) else {
        return div().into_any_element();
    };

    let resolved = surface::resolve_source(shader.name.as_deref(), &shader.source);
    let running = resolved.clone().unwrap_or_default();
    let labels = surface::slot_labels(&running);
    let view = panel.shaders.get(&item.id).map(Entity::entity_id);

    let pending = (!running.trim().is_empty() && !surface::approved(&running)).then(|| {
        panel_settings::pending_shader(
            "canvas-shader-pending",
            &running,
            shader.path.as_deref(),
            cx.listener(|this, _, _, cx| shader_item::approve(this, cx)),
            cx.listener(|this, _, _, cx| shader_item::set_enabled(this, false, cx)),
        )
    });

    let error = (shader.enabled && shader.runnable())
        .then(|| view.and_then(surface::error))
        .flatten();
    let banner = error.map(|error| {
        if surface::unsupported(&error) {
            panel::banner(
                Tone::Bad,
                surface::no_pipeline_title(),
                vec![surface::no_pipeline_note()],
            )
        } else {
            panel::banner(
                Tone::Bad,
                rox_i18n::t!("shader-panel-compile-title"),
                error
                    .lines()
                    .take(ERROR_LINES)
                    .map(|line| SharedString::from(line.to_string()))
                    .collect(),
            )
        }
    });

    let rows = &panel.inspector.shader;
    let fallback = surface::eject_name(&shader_item::label(item), &shader.source);
    let picked = ShaderSource {
        id: "canvas-shader",
        name: shader.name.as_deref(),
        path: shader.path.as_deref(),
        resolved: resolved.as_deref(),
        clear: Some(shader_item::clear),
        overlays_only: false,
        use_example: shader_item::use_example,
        use_named: shader_item::use_named,
        choose_file: shader_item::choose_file,
        edit: shader_item::open_editor,
        eject: shader_item::eject,
        detach: shader_item::detach,
        reload: shader_item::reload,
        save: shader_item::save,
        field: &mut rows.name.borrow_mut(),
        fallback: &fallback,
    }
    .render(window, cx);

    let hub = PanelSettings::state(panel).signals.clone();
    rows.routes.borrow_mut().sync(&shader.routes);
    let routes_ui = rows.routes.borrow();
    let editor = RouteEditor {
        id: "canvas-shader-route",
        hub: &hub,
        routes: &shader.routes,
        labels: &labels,
        value_edit: &panel.inspector.edit,
        ui: &routes_ui,
        ui_mut: |this: &mut CanvasPanel| this.inspector.shader.routes.get_mut(),
        mutate: Arc::new(|this: &mut CanvasPanel, edit, cx| {
            shader_item::edit_selected(this, "shader.routes", |shader| edit(&mut shader.routes), cx)
        }),
    };
    let add = editor.add_button(cx);
    let routes = editor.list(cx);

    let slots = SlotList {
        hub: &hub,
        routes: &shader.routes,
        manual: &shader.manual,
        labels: &labels,
        value_edit: &panel.inspector.edit,
        scrubs: &rows.slots,
        set: Arc::new(|this: &mut CanvasPanel, slot, value, cx| {
            shader_item::set_manual(this, slot, value, cx)
        }),
    }
    .render(cx);

    let gate = pending.map(|body| {
        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(section_label(rox_i18n::t!("panel-awaiting-approval")))
            .child(body)
    });

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .children(gate)
        .child(section_label(rox_i18n::t!("panel-section-shader")))
        .child(setting_row(
            rox_i18n::t!("shader-panel-run-shader"),
            None,
            panel::toggle(
                shader.enabled,
                |this: &mut CanvasPanel, on, cx| shader_item::set_enabled(this, on, cx),
                cx,
            ),
        ))
        .child(picked)
        .children(banner)
        .child(setting_row(
            rox_i18n::t!("panel-run-when-idle"),
            None,
            panel::toggle(
                shader.run_when_idle,
                |this: &mut CanvasPanel, on, cx| shader_item::set_idle(this, on, cx),
                cx,
            ),
        ))
        .child(setting_block(
            rox_i18n::t!("panel-section-signals"),
            None,
            Some(add.into_any_element()),
            routes,
        ))
        .child(setting_block(
            rox_i18n::t!("panel-section-slots"),
            None,
            None,
            slots,
        ))
        .into_any_element()
}

// ── Controls ──

fn section_label(label: SharedString) -> AnyElement {
    div()
        .text_xs()
        .text_color(palette::text_muted())
        .child(label)
        .into_any_element()
}

fn inert_readout(text: String) -> AnyElement {
    div()
        .text_color(palette::text_faint())
        .child(text)
        .into_any_element()
}

pub(super) fn anchor_picker(
    ids: Vec<String>,
    current: Option<Anchor>,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    const ORDER: [Anchor; 9] = [
        Anchor::TopLeft,
        Anchor::Top,
        Anchor::TopRight,
        Anchor::Left,
        Anchor::Center,
        Anchor::Right,
        Anchor::BottomLeft,
        Anchor::Bottom,
        Anchor::BottomRight,
    ];

    let rows = ORDER.chunks(3).map(|row| {
        div()
            .flex()
            .flex_row()
            .gap(px(2.))
            .children(row.iter().map(|&anchor| {
                let ids = ids.clone();
                let lit = Some(anchor) == current;

                div()
                    .id(SharedString::from(format!("canvas-anchor-{anchor:?}")))
                    .size(px(10.))
                    .rounded(px(2.))
                    .border_1()
                    .border_color(if lit {
                        palette::accent()
                    } else {
                        palette::border_light()
                    })
                    .when(lit, |d| d.bg(palette::accent()))
                    .hover(|d| d.bg(palette::bg_control_hover()))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            this.anchor_all(ids.clone(), anchor, window, cx);
                        }),
                    )
            }))
    });

    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .children(rows)
        .into_any_element()
}

fn length_row(
    panel: &CanvasPanel,
    id: &str,
    axis: usize,
    length: Length,
    viewport: rox_canvas::Viewport,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let label = if axis == 0 {
        rox_i18n::t!("canvas-item-width")
    } else {
        rox_i18n::t!("canvas-item-height")
    };
    let side = place_rows::Axis::Size(axis);
    let value = place_rows::length_value(panel, id, side, length, cx);
    let unit = place_rows::length_unit(id, side, length, viewport, cx);

    setting_block(label, None, Some(unit.into_any_element()), value).into_any_element()
}

fn number(
    panel: &CanvasPanel,
    field: &str,
    value: f32,
    whole: bool,
    apply: impl Fn(&mut CanvasState, f32) + 'static,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    if let Some(input) = typing_input(panel, field) {
        return div()
            .w(px(64.))
            .child(typing_field(&input))
            .into_any_element();
    }

    let text = if whole {
        format!("{value:.0}")
    } else {
        trimmed(value)
    };
    let apply = Rc::new(apply);
    let field = field.to_string();

    div()
        .id(SharedString::from(format!("canvas-number-{field}")))
        .min_w(px(48.))
        .px(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .text_right()
        .whitespace_nowrap()
        .cursor_text()
        .hover(|d| d.bg(palette::bg_control_hover()))
        .child(text.clone())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                let apply = apply.clone();
                begin_typing(
                    this,
                    field.clone(),
                    text.clone(),
                    Rc::new(move |canvas: &mut CanvasState, typed: &str| {
                        if let Some(v) = rox_panel_kit::parse_number(typed)
                            && v.is_finite()
                        {
                            apply(canvas, v);
                        }
                    }),
                    window,
                    cx,
                );
            }),
        )
        .into_any_element()
}

type Commit = Rc<dyn Fn(&mut CanvasState, &str)>;

fn begin_typing(
    this: &mut CanvasPanel,
    field: String,
    text: String,
    commit: Commit,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) {
    let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
    let events = cx.subscribe_in(
        &input,
        window,
        move |this: &mut CanvasPanel, input, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                let typed = input.read(cx).value().to_string();
                let commit = commit.clone();
                this.inspector.typing = None;
                this.change(move |canvas| commit(canvas, &typed), window, cx);
                this.refocus_soon(window, cx);
            }
            InputEvent::Blur => {
                this.inspector.typing = None;
                cx.notify();
            }
            _ => {}
        },
    );

    window.focus(&input.read(cx).focus_handle(cx));
    this.inspector.typing = Some(Typing {
        field,
        input,
        _events: events,
    });
    cx.notify();
}

/// Playback chords bind bare letters and a binding beats typing, so the field scopes them out.
fn typing_field(input: &Entity<InputState>) -> AnyElement {
    div()
        .key_context("SearchInput")
        .child(Input::new(input).small())
        .into_any_element()
}

fn typing_input(panel: &CanvasPanel, field: &str) -> Option<Entity<InputState>> {
    panel
        .inspector
        .typing
        .as_ref()
        .filter(|typing| typing.field == field)
        .map(|typing| typing.input.clone())
}

fn whole(value: f32) -> f32 {
    value.round() + 0.
}

fn trimmed(value: f32) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

// ── Objects ──

pub(crate) fn objects_menu(
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) -> Entity<PopupMenu> {
    let installed = objects::all();
    let me = cx.entity().downgrade();

    PopupMenu::build(window, cx, move |mut menu, _, _| {
        if installed.is_empty() {
            menu = menu.item(PopupMenuItem::label(rox_i18n::t!("canvas-objects-empty")));
        }

        for (name, file) in &installed {
            let label = SharedString::from(name.clone());
            let removing = name.clone();
            let file = file.clone();
            let placing = name.clone();
            let gone = me.clone();
            let offer = me.clone();

            let row = PopupMenuItem::element(move |_, _| {
                let removing = removing.clone();
                let file = file.clone();
                let gone = gone.clone();

                let remove = div()
                    .id(SharedString::from(format!(
                        "canvas-object-remove-{removing}"
                    )))
                    .flex_none()
                    .p(px(2.))
                    .rounded(tokens::RADIUS)
                    .hover(|d| d.bg(palette::bg_control_hover()))
                    .child(
                        svg()
                            .path(icons::TRASH)
                            .size_3()
                            .text_color(palette::text_muted()),
                    )
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        let (name, file) = (removing.clone(), file.clone());
                        gone.update(cx, |this, cx| {
                            this.close_menu(cx);
                            objects::ask_remove(this, name, file, window, cx);
                        })
                        .ok();
                    });

                div()
                    .flex()
                    .flex_1()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(div().flex_1().truncate().child(label.clone()))
                    .child(remove)
            })
            .on_click(move |_, window, cx| {
                offer
                    .update(cx, |this, cx| {
                        this.close_menu(cx);
                        objects::offer(this, &placing, window, cx);
                    })
                    .ok();
            });
            menu = menu.item(row);
        }

        let me = me.clone();
        menu.separator().item(
            PopupMenuItem::new(rox_i18n::t!("canvas-add-file"))
                .icon(gpui_component::Icon::default().path(icons::FOLDER))
                .on_click(move |_, window, cx| {
                    me.update(cx, |this, cx| this.add_object_file(window, cx))
                        .ok();
                }),
        )
    })
}

pub(crate) fn object_dialog(
    panel: &CanvasPanel,
    window: &Window,
    cx: &mut Context<CanvasPanel>,
) -> Option<AnyElement> {
    let dialog = panel.object_dialog.as_ref()?;
    let destructive = dialog.destructive();
    let size = window.bounds().size;

    let line = |text: SharedString| {
        div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(text)
    };
    let cancel = settings_ui::dialog_button(
        rox_i18n::t!("workspace-dialog-cancel"),
        destructive,
        cx.listener(|this, _, window, cx| this.close_object_dialog(window, cx)),
    );

    let (body, buttons, width) = match dialog {
        Dialog::Export { item, fields } => {
            let title = panel
                .config
                .canvas
                .find(item)
                .map(|found| {
                    if found.name.is_empty() {
                        found.id.clone()
                    } else {
                        found.name.clone()
                    }
                })
                .unwrap_or_default();

            let mut body = div()
                .key_context("SearchInput")
                .flex()
                .flex_col()
                .gap(tokens::SPACE_SM)
                .child(div().child(rox_i18n::t!("canvas-object-export-title", name = title)))
                .child(line(rox_i18n::t!("canvas-object-export-hint")));
            for ((label, _), input) in objects::EXPORT_FIELDS.iter().zip(fields) {
                body = body.child(setting_row(
                    rox_i18n::t!(*label),
                    None,
                    Input::new(input).small().w(px(220.)),
                ));
            }

            let export = settings_ui::dialog_button(
                rox_i18n::t!("workspace-dialog-export"),
                true,
                cx.listener(|this, _, window, cx| objects::confirm_export(this, window, cx)),
            );

            (body, vec![cancel, export], 400.)
        }

        Dialog::Place { card, .. } => {
            let shaders = card.shader_line();
            let body = div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_SM)
                .child(div().child(rox_i18n::t!(
                    "canvas-object-place-title",
                    name = card.title.as_str()
                )))
                .children(card.byline.clone().map(line))
                .children(
                    card.description
                        .clone()
                        .map(|text| crate::enable_card::authors_words(text, "place-card-words")),
                )
                .children(crate::previews::Strip::new(card.previews.clone()))
                .children(card.needs.iter().map(crate::needs::row))
                .children(card.heavy.clone().map(line))
                .children(card.weight.iter().cloned().map(line))
                .child(line(rox_i18n::t!("canvas-object-place-body")))
                .children(shaders.clone().map(line))
                .children(
                    shaders
                        .is_some()
                        .then(|| line(rox_i18n::t!("canvas-object-shaders-body"))),
                );

            let mut buttons = vec![
                cancel,
                settings_ui::dialog_button(
                    rox_i18n::t!("canvas-object-place"),
                    shaders.is_none(),
                    cx.listener(|this, _, window, cx| {
                        objects::confirm_place(this, false, window, cx)
                    }),
                ),
            ];
            if shaders.is_some() {
                buttons.push(settings_ui::dialog_button(
                    rox_i18n::t!("canvas-object-approve-place"),
                    true,
                    cx.listener(|this, _, window, cx| {
                        objects::confirm_place(this, true, window, cx)
                    }),
                ));
            }

            (body, buttons, 380.)
        }

        Dialog::Remove { name, .. } => {
            let body = div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_SM)
                .child(div().child(rox_i18n::t!(
                    "workspace-dialog-remove-title",
                    name = name.as_str()
                )))
                .child(line(rox_i18n::t!("canvas-object-remove-body")));

            let remove = settings_ui::dialog_button(
                rox_i18n::t!("settings-common-remove"),
                false,
                cx.listener(|this, _, window, cx| objects::confirm_remove(this, window, cx)),
            );

            (body, vec![cancel, remove], 320.)
        }

        Dialog::Signals { name, words, .. } => {
            let body = div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_SM)
                .child(div().child(rox_i18n::t!(
                    "canvas-target-signals-title",
                    name = name.as_str()
                )))
                .child(line(rox_i18n::t!("canvas-target-signals-body")))
                .children(
                    words
                        .iter()
                        .map(|word| line(SharedString::from(word.clone()))),
                );

            let not_now = settings_ui::dialog_button(
                rox_i18n::t!("canvas-target-signals-not-now"),
                false,
                cx.listener(|this, _, window, cx| this.close_object_dialog(window, cx)),
            );
            let add = settings_ui::dialog_button(
                rox_i18n::t!("canvas-target-signals-confirm"),
                true,
                cx.listener(|this, _, window, cx| this.confirm_signals(window, cx)),
            );

            (body, vec![not_now, add], 360.)
        }

        Dialog::Enable { card, .. } => {
            let switch_on = settings_ui::dialog_button(
                rox_i18n::t!("settings-plugins-switch-on"),
                !destructive,
                cx.listener(|this, _, window, cx| this.confirm_enable(window, cx)),
            );

            (
                card.body(),
                vec![cancel, switch_on],
                crate::enable_card::WIDTH,
            )
        }
    };

    let keys = cx.listener(
        |this: &mut CanvasPanel, event: &gpui::KeyDownEvent, window, cx| {
            let enter = event.keystroke.key == "enter"
                && this.object_dialog.as_ref().is_some_and(|dialog| {
                    dialog.destructive() && dialog.focus().is_some_and(|f| f.is_focused(window))
                });
            if event.keystroke.key == "escape" || enter {
                this.close_object_dialog(window, cx);
                cx.stop_propagation();
            }
        },
    );

    Some(dialog_layer(
        "canvas-object-dialog",
        dialog.focus(),
        body,
        buttons,
        width,
        size,
        keys,
    ))
}

pub(crate) fn dialog_layer(
    id: &'static str,
    focus: Option<&gpui::FocusHandle>,
    body: Div,
    buttons: Vec<settings_ui::DialogButton>,
    width: f32,
    window_size: gpui::Size<gpui::Pixels>,
    keys: impl Fn(&gpui::KeyDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let footer = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_end()
        .gap(tokens::SPACE_SM)
        .children(buttons);

    deferred(
        anchored().position(gpui::point(px(0.), px(0.))).child(
            div()
                .id(id)
                .when_some(focus, |d, focus| d.track_focus(focus))
                .w(window_size.width)
                .h(window_size.height)
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p(tokens::SPACE_MD)
                .bg(gpui::rgba(0x00000066))
                .text_sm()
                .text_color(palette::text())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                .on_key_down(keys)
                .child(
                    settings_ui::dialog_card(
                        SharedString::from(format!("{id}-body")),
                        body,
                        footer,
                    )
                    .w(px(width)),
                ),
        ),
    )
    .with_priority(2)
    .into_any_element()
}
