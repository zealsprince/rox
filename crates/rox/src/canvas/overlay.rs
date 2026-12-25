use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, Div, ElementId, Entity, Focusable, KeyContext, MouseButton, Pixels,
    Render, SharedString, Stateful, Subscription, Window, div, prelude::*, px, svg,
};
use gpui_component::Sizable as _;
use gpui_component::button::Button;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::DropdownMenu as _;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_canvas::{Anchor, CanvasItem, CanvasState, Case, Content, Fit, Idle, Length};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::buttons::{StateCase, StateSpec};
use rox_panel_api::panel::{self, ScrubState, ValueEdit, setting_block, setting_row};
use rox_panel_api::signal_ui::{self, bindable_row};
use rox_panel_kit::ui as settings_ui;
use rox_panel_kit::{PickRow, Tip, search_picker};

use crate::canvas::shader::RowState;
use crate::canvas::states::Pick;
use crate::canvas::{cost, looks, states, target};
use crate::keymap;
use crate::objects;
use crate::panels::canvas::{self, CanvasPanel};
use crate::panels::controls;

mod image_rows;
mod motion_rows;
mod objects_ui;
mod place_rows;
mod set_rows;
mod shader_rows;
mod slice_rows;
mod stack_rows;
mod target_rows;
mod text_rows;
mod tree_rows;

use image_rows::image_rows;
pub(crate) use objects_ui::{dialog_layer, object_dialog, objects_menu};
use shader_rows::shader_rows;
pub(crate) use target_rows::TARGET_PRESETS;
use target_rows::target_rows;
pub(crate) use text_rows::text_roles;
use text_rows::{sync_pattern, text_rows};
use tree_rows::{tree, weight};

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

    pub(crate) fn pattern_input(&self) -> Option<Entity<InputState>> {
        self.pattern.as_ref().map(|field| field.input.clone())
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
    icon: &'static str,
}

/// Drawn as a menu is, raised off the rows it passes over.
struct RowDragView {
    label: SharedString,
    icon: &'static str,
}

impl Render for RowDragView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_menu_opaque())
            .border_1()
            .border_color(palette::border_light())
            .shadow_md()
            .text_xs()
            .text_color(palette::text())
            .whitespace_nowrap()
            .child(
                svg()
                    .path(self.icon)
                    .size(px(12.))
                    .flex_none()
                    .text_color(palette::text_muted()),
            )
            .child(self.label.clone())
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
    // Hosts' corner buttons sit over a hosted canvas's top edge, one row per level, and the
    // canvas's own inspector toggle takes the row under them.
    let rows =
        crate::composite::level(cx.entity_id(), cx) + usize::from(panel.shows_inspector_toggle());
    let top = match rows {
        0 => tokens::SPACE_SM,
        rows => crate::composite::nest_offset(rows),
    };

    let mut context = KeyContext::default();
    context.add(canvas::KEY_CONTEXT);
    if !panel.selected.is_empty() {
        context.add(canvas::SELECTED_CONTEXT);
    }

    let shell = div()
        .id("canvas-inspector")
        .key_context(context)
        .absolute()
        .top(top)
        .when(left, |d| d.left(tokens::SPACE_SM))
        .when(!left, |d| d.right(tokens::SPACE_SM))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .rounded(tokens::RADIUS)
        .bg(palette::bg_elevated_opaque())
        .border_1()
        .border_color(palette::border())
        .text_sm()
        .text_color(palette::text());

    let height = (f32::from(panel_height(panel) - top) - 8.).max(120.);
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

    // Keyed by what's shown, so a new selection opens at the top rather than where the last
    // one was scrolled to.
    let shown = match (&selected, several) {
        (Some(item), _) => format!("item:{}", item.id),
        (None, true) => "set".to_string(),
        (None, false) => "stage".to_string(),
    };
    let body = div()
        .id(SharedString::from(format!("canvas-inspector-body-{shown}")))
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
        .child(tool(
            icons::PLUS,
            rox_i18n::t!("canvas-inspector-add"),
            "canvas-inspector-add".into(),
            false,
            Rc::new(|this, window, cx| {
                let position = window.mouse_position();
                this.open_add_menu(position, canvas::Land::Stage, window, cx)
            }),
            cx,
        ))
        .child(tool(
            icons::MENU,
            rox_i18n::t!("canvas-inspector-panel"),
            "canvas-inspector-panel".into(),
            false,
            Rc::new(|this, window, cx| {
                let position = window.mouse_position();
                this.open_panel_rows(position, window, cx)
            }),
            cx,
        ))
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

    let arrange = column()
        .child(setting_row(
            rox_i18n::t!("canvas-item-anchor"),
            Some(rox_i18n::t!("canvas-item-anchor.description")),
            anchor_picker(vec![id.clone()], Some(place.anchor), cx),
        ))
        .child(arrange_rows(panel, item, flat, cx));

    let mut position = column();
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

        position = position.child(bindable_row(
            panel,
            label,
            None,
            format!("{id}.{property}"),
            control,
            cx,
        ));
        if bound(property) {
            position = position.child(sway_row(panel, &id, SwayAxis::Position(axis), item, cx));
        }
    }
    let parent_stack = crate::canvas::edit::stack_of(&panel.drawn_canvas(cx), &id);
    if parent_stack.is_some() {
        position = position
            .child(stack_rows::offset_note())
            .child(stack_rows::child_rows(panel, item, cx));
    }

    let size = size_rows(panel, item, parent_stack, viewport, cx);

    let mut turn = column();
    let axes = [
        rox_i18n::t!("canvas-item-rotation-x"),
        rox_i18n::t!("canvas-item-rotation-y"),
        rox_i18n::t!("canvas-item-rotation-z"),
    ];
    // A flat item ignores its turn and scale, so the section is only the reason why.
    for (axis, label) in axes.into_iter().enumerate().filter(|_| !flat) {
        let degrees = place.rotation[axis];
        let readout = format!("{}°", whole(degrees));

        let property = ["rx", "ry", "rz"][axis];
        let setter = id.clone();
        let slider = panel::value_dial_edit(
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

        turn = turn.child(bindable_row(
            panel,
            label,
            None,
            format!("{id}.{property}"),
            slider,
            cx,
        ));
        if bound(property) {
            turn = turn.child(sway_row(panel, &id, SwayAxis::Rotation(axis), item, cx));
        }
    }

    let scale_readout = format!("{:.2}", place.scale);
    if !flat {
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
        turn = turn.child(bindable_row(
            panel,
            rox_i18n::t!("canvas-item-scale"),
            None,
            format!("{id}.scale"),
            slider,
            cx,
        ));
    }

    // A flat item ignores its turn and scale, so it has nothing to pivot.
    if !flat {
        turn = turn.child(place_rows::pivot_rows(panel, item, viewport, cx));
    }

    if flat {
        let note = match item.content {
            Content::Shader { .. } => rox_i18n::t!("canvas-shader-flat-note"),
            _ => rox_i18n::t!("canvas-item-flat-note"),
        };
        turn = turn.child(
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
    let look = bindable_row(
        panel,
        rox_i18n::t!("canvas-item-opacity"),
        None,
        format!("{id}.opacity"),
        opacity,
        cx,
    );

    let mut pointer = Vec::new();
    if !matches!(item.content, Content::Grid { .. }) {
        pointer.push(command_row(panel, item, window, cx));
    }
    pointer.extend(looks::rows(panel, item, cx));
    pointer.extend(motion_rows::hit_row(item, cx));

    // What the item shows comes first, ahead of where it sits.
    column()
        .child(content_rows(panel, item, window, cx))
        .child(section(
            icons::LAYERS,
            rox_i18n::t!("canvas-section-arrange"),
            arrange,
        ))
        .child(section(
            icons::MOVE,
            rox_i18n::t!("canvas-section-position"),
            position,
        ))
        .child(section(
            icons::MAXIMIZE,
            rox_i18n::t!("canvas-section-size"),
            size,
        ))
        .child(section(
            icons::ROTATE,
            rox_i18n::t!("canvas-section-rotation"),
            turn,
        ))
        .child(section(
            icons::EYE,
            rox_i18n::t!("canvas-section-look"),
            look,
        ))
        .when(!pointer.is_empty(), |d| {
            d.child(section(
                icons::POINTER,
                rox_i18n::t!("canvas-section-pointer"),
                column().children(pointer),
            ))
        })
        .child(section(
            icons::ACTIVITY,
            rox_i18n::t!("canvas-section-state"),
            state_rows(panel, item, cx),
        ))
        .child(actions(item, cx))
        .into_any_element()
}

/// Width and Height, each with its limits, and the chain between them when neither side is
/// hugged. Height's limits sit below the chain's bracket, so the bracket runs from one size to
/// the other.
fn size_rows(
    panel: &CanvasPanel,
    item: &CanvasItem,
    parent_stack: Option<rox_canvas::Stack>,
    viewport: rox_canvas::Viewport,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let in_hug = parent_stack.map_or([false; 2], |stack| [0, 1].map(|axis| stack.hugs(axis)));
    let (width, width_limits) = side_rows(panel, item, 0, in_hug[0], viewport, cx);
    let (height, height_limits) = side_rows(panel, item, 1, in_hug[1], viewport, cx);

    let width = width.children(width_limits);
    let rows = match place_rows::links(item) {
        true => column()
            .child(place_rows::bracket(
                width,
                place_rows::chain(item, cx),
                height,
            ))
            .children(height_limits),
        false => column().child(width).child(height).children(height_limits),
    };

    rows.child(place_rows::aspect_row(panel, item, viewport, cx))
        .into_any_element()
}

/// One side's length, or the note that its group hugs it, and its limits apart.
fn side_rows(
    panel: &CanvasPanel,
    item: &CanvasItem,
    axis: usize,
    in_hug: bool,
    viewport: rox_canvas::Viewport,
    cx: &mut Context<CanvasPanel>,
) -> (Div, Option<AnyElement>) {
    let place = item.place;
    let hugged = place_rows::hugged(item)[axis];
    let fraction = place.size[axis].is_fraction();

    let mut rows = column();
    if hugged {
        rows = rows.child(stack_rows::hugged_row(axis));
    } else {
        rows = rows.child(length_row(
            panel,
            &item.id,
            axis,
            place.size[axis],
            viewport,
            cx,
        ));
        if in_hug && fraction {
            rows = rows.child(stack_rows::hug_fraction_note());
        }
    }

    let limits = [place.min_size[axis], place.max_size[axis]];
    let limits = (hugged || fraction || limits.iter().any(Option::is_some))
        .then(|| place_rows::limit_rows(panel, &item.id, axis, limits, cx));

    (rows, limits)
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

fn command_row(
    panel: &CanvasPanel,
    item: &CanvasItem,
    window: &Window,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let (id_part, arg) = keymap::split(&item.action);
    let command = keymap::global_commands().find(|command| command.id == id_part);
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
                        let picked = picked.unwrap_or_default();
                        if keymap::split(&item.action).0 != picked {
                            item.action = picked;
                        }
                    }
                },
                cx,
            )
        },
        cx,
    );

    let row = setting_row(
        rox_i18n::t!("canvas-item-on-click"),
        Some(rox_i18n::t!("canvas-item-on-click.description")),
        picker,
    );
    let (key, label, description, options) = if controls::takes_layout(&item.action) {
        (
            "canvas-item-layout",
            rox_i18n::t!("button-editor-layout"),
            rox_i18n::t!("button-editor-layout.description"),
            controls::layout_options(arg),
        )
    } else if controls::takes_view(&item.action) {
        let here = panel.here(cx);
        let names =
            crate::panels::navigation::steer::view_names(window.window_handle(), cx, Some(&here));
        (
            "canvas-item-view",
            rox_i18n::t!("button-editor-view"),
            rox_i18n::t!("button-editor-view.description"),
            controls::view_options(arg, &names),
        )
    } else if controls::takes_plugin_action(&item.action) {
        (
            "canvas-item-plugin-action",
            rox_i18n::t!("button-editor-plugin-action"),
            rox_i18n::t!("button-editor-plugin-action.description"),
            crate::plugin_buttons::options(arg),
        )
    } else if controls::takes_speed(&item.action) {
        (
            "canvas-item-speed",
            rox_i18n::t!("button-editor-speed"),
            rox_i18n::t!("button-editor-speed.description"),
            controls::speed_options(arg),
        )
    } else {
        return row.into_any_element();
    };

    let id = item.id.clone();
    let command = id_part.to_string();
    let named = rox_panel_kit::picker(
        key,
        arg.unwrap_or_default().to_string(),
        options,
        false,
        move |this: &mut CanvasPanel, name: String, cx| {
            let id = id.clone();
            let action = match name.is_empty() {
                true => command.clone(),
                false => keymap::with_arg(&command, &name),
            };
            this.change_later(
                "item.action",
                move |canvas| {
                    if let Some(item) = canvas.find_mut(&id) {
                        item.action = action;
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
        .child(row)
        .child(setting_row(label, Some(description), named))
        .into_any_element()
}

fn state_rows(panel: &CanvasPanel, item: &CanvasItem, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let states: Vec<&str> = item.states().collect();
    let first = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_end()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(state_picker(item, 0, cx))
        .when(states::followed(item).next().is_some(), |d| {
            d.child(state_menu(item, states.len(), cx))
        });

    let mut rows = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(setting_row(
            rox_i18n::t!("button-editor-state"),
            None,
            first,
        ));

    for ix in 1..states.len() {
        rows = rows.child(setting_row(
            rox_i18n::t!("canvas-state-also"),
            None,
            state_picker(item, ix, cx),
        ));
    }

    if states::follows_several(item) {
        rows = rows.child(motion_rows::ease_row(item, cx)).child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("canvas-case-rule")),
        );

        let hint = (!item.cases.iter().any(Case::moves))
            .then(|| item.cases.iter().position(|case| case.visible))
            .flatten();
        for ix in 0..item.cases.len() {
            rows = rows.child(case_block(panel, item, Pick::At(ix), hint == Some(ix), cx));
        }

        rows = rows.child(div().flex().flex_row().child(add_case(item, cx)));
    } else if let Some(spec) = states::followed(item).next() {
        rows = rows.child(motion_rows::ease_row(item, cx));

        let shown =
            |case: &&StateCase| Pick::When(case.id).of(item).is_none_or(|held| held.visible);
        let hint = (!item.cases.iter().any(Case::moves))
            .then(|| spec.cases.iter().find(shown))
            .flatten()
            .map(|case| case.id);

        for case in spec.cases {
            let hint = hint == Some(case.id);
            rows = rows.child(case_block(panel, item, Pick::When(case.id), hint, cx));
        }
    }

    rows.into_any_element()
}

/// A state's name, or its id where this build doesn't know it.
fn state_label(id: &str) -> SharedString {
    match states::spec(id) {
        Some(spec) => rox_i18n::t!(spec.label_key),
        None => SharedString::from(id.to_string()),
    }
}

fn state_picker(item: &CanvasItem, ix: usize, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let current = item
        .states()
        .nth(ix)
        .filter(|id| states::follows_several(item) || states::spec(id).is_some());
    let label = current.map_or_else(|| rox_i18n::t!("button-editor-state-none"), state_label);

    let button = Button::new(("canvas-item-state", ix)).label(label);
    state_choices(button, item, ix, cx)
}

/// Picking from it follows one state more.
fn state_menu(item: &CanvasItem, ix: usize, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let button = Button::new("canvas-item-state-add")
        .label(rox_i18n::t!("canvas-state-add"))
        .tooltip(rox_i18n::t!("canvas-state-add.description"));
    state_choices(button, item, ix, cx)
}

/// The states as a menu on `button`, setting the one at `ix`. A state the item follows in
/// another place is left out.
fn state_choices(
    button: Button,
    item: &CanvasItem,
    ix: usize,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let held: Vec<String> = item.states().map(str::to_string).collect();
    let adding = ix >= held.len().max(1);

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
                            states::set_state_at(item, ix, state);
                        }
                    },
                    cx,
                )
            })
            .ok();
        }
    };

    button
        .small()
        .outline()
        .dropdown_menu(move |mut menu, _, _| {
            let current = held.get(ix).and_then(|id| states::spec(id));
            menu = menu.scrollable(true);
            if !adding {
                menu = menu.item(
                    PopupMenuItem::new(rox_i18n::t!("button-editor-state-none"))
                        .checked(current.is_none())
                        .on_click(pick("")),
                );
            }

            for (nth, (heading, specs)) in states::picker_groups().into_iter().enumerate() {
                let elsewhere = |spec: &&&'static StateSpec| {
                    let place = held.iter().position(|id| id == spec.id);
                    place.is_some_and(|place| place != ix)
                };
                let specs: Vec<_> = specs.iter().filter(|spec| !elsewhere(spec)).collect();
                if specs.is_empty() {
                    continue;
                }

                if !adding || nth > 0 {
                    menu = menu.item(PopupMenuItem::separator());
                }
                let heading = rox_i18n::t!(heading);
                menu = menu.item(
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
                            .checked(current.is_some_and(|held| held.id == spec.id))
                            .on_click(pick(spec.id)),
                    );
                }
            }
            menu
        })
        .into_any_element()
}

fn add_case(item: &CanvasItem, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let me = cx.entity().downgrade();
    let id = item.id.clone();
    settings_ui::small_button(
        rox_i18n::t!("canvas-case-add"),
        icons::PLUS,
        !states::add_case(&mut item.clone()),
        move |_, _, cx| {
            let id = id.clone();
            me.update(cx, |this, cx| {
                this.change_later(
                    "case.add",
                    move |canvas| {
                        if let Some(item) = canvas.find_mut(&id) {
                            states::add_case(item);
                        }
                    },
                    cx,
                )
            })
            .ok();
        },
    )
    .keyed("canvas-case-add")
    .into_any_element()
}

/// One picker per state for the values a case names, on an item following several.
fn case_names(item: &CanvasItem, ix: usize, cx: &mut Context<CanvasPanel>) -> Vec<AnyElement> {
    let Some(case) = item.cases.get(ix) else {
        return Vec::new();
    };

    item.states()
        .map(|state| {
            let named = case.names(&item.state).find(|(id, _)| *id == state);
            let current = named.map_or_else(String::new, |(_, value)| value.to_string());

            let known = states::spec(state).map_or(&[][..], |spec| spec.cases);
            let mut options = vec![(String::new(), rox_i18n::t!("canvas-case-any"))];
            options.extend(
                known
                    .iter()
                    .map(|case| (case.id.to_string(), rox_i18n::t!(case.label_key))),
            );
            if options.iter().all(|(value, _)| *value != current) {
                options.push((current.clone(), SharedString::from(current.clone())));
            }

            let (id, of) = (item.id.clone(), state.to_string());
            let picker = panel::picker(
                "canvas-case-names",
                current,
                options,
                false,
                move |this: &mut CanvasPanel, value: String, cx| {
                    let (id, of) = (id.clone(), of.clone());
                    this.change_later(
                        "case.names",
                        move |canvas| {
                            if let Some(item) = canvas.find_mut(&id) {
                                states::name_value(item, ix, &of, &value);
                            }
                        },
                        cx,
                    )
                },
                cx,
            );

            div()
                .id(SharedString::from(format!("canvas-case-names:{state}")))
                .child(setting_row(state_label(state), None, picker))
                .into_any_element()
        })
        .collect()
}

fn case_block(
    panel: &CanvasPanel,
    item: &CanvasItem,
    pick: Pick,
    hint: bool,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let entry = pick.of(item).cloned().unwrap_or_default();
    let tag = pick.tag();
    let previewing = panel.previewing(item, &tag);

    let label = match pick {
        Pick::When(when) => {
            let mut known = states::followed(item).flat_map(|spec| spec.cases);
            known
                .find(|case| case.id == when)
                .map_or_else(SharedString::default, |case| rox_i18n::t!(case.label_key))
        }
        Pick::At(ix) => rox_i18n::t!(
            "canvas-case-number",
            n = rox_i18n::format::format_int(ix as i64 + 1)
        ),
    };

    let me = cx.entity().downgrade();
    let preview_id = item.id.clone();
    let mut eye = settings_ui::icon_button(icons::EYE, false, move |_, _, cx| {
        let id = preview_id.clone();
        me.update(cx, |this, cx| {
            this.inspector.preview = (!previewing).then(|| (id, pick.tag().into_owned()));
            cx.notify();
        })
        .ok();
    })
    .keyed(ElementId::Name(
        format!("canvas-case-preview:{}:{tag}", item.state).into(),
    ));
    if previewing {
        eye = eye.bg(palette::alpha(palette::accent(), 0x40));
    }
    let eye = Tip::keyed(
        ElementId::Name(format!("canvas-case-preview-tip:{tag}").into()),
        rox_i18n::t!("canvas-case-preview"),
    )
    .apply(div().child(eye));

    let mut tools = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(eye);
    if let Pick::At(ix) = pick {
        tools = tools.child(remove_case(item, ix, cx));
    }

    let header = settings_ui::block_header(
        div()
            .text_xs()
            .text_color(if previewing {
                palette::accent()
            } else {
                palette::text_muted()
            })
            .child(label),
        tools,
    );

    let show = {
        let id = item.id.clone();
        panel::toggle(
            entry.visible,
            move |this: &mut CanvasPanel, on, cx| {
                edit_case(this, &id, pick, "case.visible", move |c| c.visible = on, cx)
            },
            cx,
        )
    };

    let mut body = div().flex().flex_col().gap(tokens::SPACE_SM).child(header);
    if let Pick::At(ix) = pick {
        body = body.children(case_names(item, ix, cx));
    }
    body = body.child(setting_row(rox_i18n::t!("canvas-case-show"), None, show));

    if entry.visible {
        body = body.child(case_opacity(panel, item, pick, entry.opacity, cx));

        match &item.content {
            Content::Image { .. } => body = body.child(case_image(&item.id, pick, &entry, cx)),
            Content::Text { .. } => body = body.child(case_color(&item.id, pick, &entry, cx)),
            _ => {}
        }
        body = body.children(looks::case_rows(panel, item, pick, cx));
        body = body.children(case_moves(item, pick, &entry, cx));
    }

    div()
        .id(SharedString::from(format!("canvas-case-{tag}")))
        .child(settings_ui::nested(body))
        // Under the block rather than in it: text that wraps in there shrinks the rows beside it.
        .when(entry.visible && hint && !previewing, |d| {
            d.child(
                div()
                    .pt(tokens::SPACE_SM)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("canvas-case-place-hint")),
            )
        })
        .into_any_element()
}

fn remove_case(item: &CanvasItem, ix: usize, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let me = cx.entity().downgrade();
    let id = item.id.clone();
    let trash = settings_ui::icon_button(icons::TRASH, false, move |_, _, cx| {
        let id = id.clone();
        me.update(cx, |this, cx| {
            this.inspector.preview = None;
            this.change_later(
                "case.remove",
                move |canvas| {
                    if let Some(item) = canvas.find_mut(&id)
                        && ix < item.cases.len()
                    {
                        item.cases.remove(ix);
                    }
                },
                cx,
            )
        })
        .ok();
    })
    .keyed(ElementId::Name(format!("canvas-case-remove:{ix}").into()));

    Tip::keyed(
        ElementId::Name(format!("canvas-case-remove-tip:{ix}").into()),
        rox_i18n::t!("canvas-case-remove"),
    )
    .apply(div().child(trash))
    .into_any_element()
}

fn case_moves(
    item: &CanvasItem,
    pick: Pick,
    entry: &Case,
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
                            me.update(cx, |this, cx| edit_case(this, &id, pick, key, reset, cx))
                                .ok();
                        },
                    )
                    .keyed(ElementId::Name(format!("{key}:{}", pick.tag()).into())),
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

    rows
}

fn edit_case(
    this: &mut CanvasPanel,
    id: &str,
    pick: Pick,
    key: &'static str,
    edit: impl FnOnce(&mut Case) + 'static,
    cx: &mut Context<CanvasPanel>,
) {
    let id = id.to_string();
    this.change_later(
        key,
        move |canvas| {
            if let Some(item) = canvas.find_mut(&id) {
                states::edit_case(item, pick, edit);
            }
        },
        cx,
    );
}

fn case_opacity(
    panel: &CanvasPanel,
    item: &CanvasItem,
    pick: Pick,
    opacity: f32,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let scrub = panel
        .inspector
        .case_scrubs
        .borrow_mut()
        .entry(pick.tag().into_owned())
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
                pick,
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

fn case_image(id: &str, pick: Pick, entry: &Case, cx: &mut Context<CanvasPanel>) -> AnyElement {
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
                                            states::edit_case(item, pick, |c| c.asset = asset);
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
    .keyed(ElementId::Name(
        format!("canvas-case-image:{}", pick.tag()).into(),
    ));

    setting_row(rox_i18n::t!("canvas-image-asset"), None, pick).into_any_element()
}

fn case_color(id: &str, pick: Pick, entry: &Case, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let mut roles = vec![(String::new(), rox_i18n::t!("canvas-case-same-color"))];
    roles.extend(text_roles(&entry.color));

    let id = id.to_string();
    let picker = panel::picker(
        "canvas-case-color",
        entry.color.clone(),
        roles,
        false,
        move |this: &mut CanvasPanel, role: String, cx| {
            edit_case(this, &id, pick, "case.color", move |c| c.color = role, cx)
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

pub(crate) fn line_face(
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
        (icons::SEND_TO_BACK, "canvas-send-to-back", "to-back"),
        (icons::ARROW_DOWN, "canvas-send-back", "back"),
        (icons::ARROW_UP, "canvas-bring-forward", "forward"),
        (icons::BRING_TO_FRONT, "canvas-bring-to-front", "front"),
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

/// One bar across the inspector, its tools spread evenly, with a rule between each run of
/// tools that belong together.
pub(super) fn tool_row(groups: Vec<Vec<gpui::Stateful<Div>>>) -> Div {
    let mut bar = div()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .p(px(2.))
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .border_1()
        .border_color(palette::border_light());

    for (at, tools) in groups.into_iter().enumerate() {
        if at > 0 {
            bar = bar.child(
                div()
                    .flex_none()
                    .w(px(1.))
                    .h(px(16.))
                    .mx(px(2.))
                    .bg(palette::border_light()),
            );
        }

        bar = bar.children(
            tools
                .into_iter()
                .map(|tool| tool.flex_1().flex().justify_center()),
        );
    }

    bar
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
    // Left to right, then top to bottom, then the two that size it.
    let sizing = align_tools.split_off(6);
    let vertical = align_tools.split_off(3);
    let align = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .child(tool_row(vec![align_tools, vertical, sizing]))
        .when(turned, |d| {
            d.child(
                div()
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
            tool_row(vec![order_tools(cx)]),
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
        Content::Image {
            asset,
            fit,
            slice,
            pixelated,
        } => {
            let drawn = panel.drawn_asset(item).unwrap_or(asset);
            image_rows(panel, &item.id, asset, drawn, *fit, *slice, *pixelated, cx)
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
        Content::Grid { .. } => grid_rows(panel, item, cx),
        _ => div().into_any_element(),
    }
}

/// What a grid holds, with the rows to change it or add to it.
fn grid_rows(panel: &CanvasPanel, item: &CanvasItem, cx: &mut Context<CanvasPanel>) -> AnyElement {
    let held: Vec<(&'static str, SharedString)> = panel
        .grid_panels(&item.id, cx)
        .iter()
        .map(|(view, _)| {
            (
                canvas::panel_icon(view, cx),
                canvas::panel_label(view, cx).into(),
            )
        })
        .collect();

    // The same framed box the Align and Order bars use, so the list reads as its own thing
    // rather than more labels.
    let list = div()
        .flex()
        .flex_col()
        .w_full()
        .p(px(2.))
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .border_1()
        .border_color(palette::border_light());

    let list = match held.is_empty() {
        true => list.child(
            div()
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("canvas-grid-empty")),
        ),
        false => list.children(held.into_iter().map(|(icon, name)| {
            div()
                .flex()
                .items_center()
                .gap(tokens::SPACE_SM)
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .child(
                    svg()
                        .path(icon)
                        .size(px(14.))
                        .flex_none()
                        .text_color(palette::text_muted()),
                )
                .child(div().min_w_0().truncate().child(name))
        })),
    };

    let id = item.id.clone();
    let open = settings_ui::small_button(
        rox_i18n::t!("canvas-grid-panels-menu"),
        icons::MENU,
        false,
        {
            let me = cx.entity().downgrade();
            move |_, window, cx| {
                let position = window.mouse_position();
                me.update(cx, |this, cx| {
                    this.open_item_menu(&id, position, true, window, cx)
                })
                .ok();
            }
        },
    )
    .keyed("canvas-grid-panels-menu");

    setting_block(
        rox_i18n::t!("canvas-grid-panels"),
        None,
        Some(open.into_any_element()),
        list,
    )
    .into_any_element()
}

// ── Controls ──

/// A group of rows under a heading drawn the way the settings pages draw theirs.
pub(super) fn section(
    icon: &'static str,
    label: SharedString,
    rows: impl IntoElement,
) -> AnyElement {
    div()
        .pt(tokens::SPACE_SM)
        .child(settings_ui::section_with_icon(
            Some(icon),
            label,
            None,
            rows,
        ))
        .into_any_element()
}

pub(super) fn column() -> Div {
    div().flex().flex_col().gap(tokens::SPACE_SM)
}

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
    let value = place_rows::length_value(panel, id, side, length, viewport, cx);
    let unit = place_rows::length_unit(id, side, length, viewport, cx);

    // The value goes under the unit picker at the right edge, where the other rows end theirs.
    setting_block(
        label,
        None,
        Some(unit.into_any_element()),
        div().flex().justify_end().child(value),
    )
    .into_any_element()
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
        return number_typing(&input);
    }

    let text = if whole {
        format!("{value:.0}")
    } else {
        trimmed(value)
    };
    let apply = Rc::new(apply);
    let field = field.to_string();

    number_face(&field)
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
        .w_full()
        .child(Input::new(input).small().w_full())
        .into_any_element()
}

/// How wide a number reads and types, the same both ways so clicking one doesn't move its row.
const NUMBER_W: Pixels = px(64.);

/// A number's readout box, which `number_typing` swaps in place for an input of the same size.
fn number_face(field: &str) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("canvas-number-{field}")))
        .min_w(NUMBER_W)
        .h(tokens::CONTROL_H)
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .px(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .whitespace_nowrap()
        .cursor_text()
        .hover(|d| d.bg(palette::bg_control_hover()))
}

fn number_typing(input: &Entity<InputState>) -> AnyElement {
    // The small input stands 2px taller than CONTROL_H. Held to it, it matches the readout.
    div()
        .key_context("SearchInput")
        .w(NUMBER_W)
        .flex_none()
        .child(Input::new(input).small().w_full().h(tokens::CONTROL_H))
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
