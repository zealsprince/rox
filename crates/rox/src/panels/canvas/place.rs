use gpui::{AnyElement, AnyView, Context, SharedString, StyleRefinement, div, prelude::*, px};
use rox_canvas::{CanvasItem, Content, Frame, Hit as HitTest, child_frame, paint_order, project};

use super::{CanvasPanel, Draw, Shape, ShapeKind};
use crate::canvas::grid::Grid;
use crate::canvas::image;
use crate::canvas::routes;
use crate::canvas::shader as shader_item;
use crate::canvas::states;
use crate::canvas::text;
use crate::canvas::texture::{self, TextureView};
use crate::canvas::{self, Body};

struct Layer {
    depth: f32,
    elements: Vec<AnyElement>,
    shapes: Vec<Shape>,
}

pub(super) fn place(
    items: &[CanvasItem],
    bodies: &[Body<Grid>],
    frames: &[Frame],
    groups: &[String],
    draw: &mut Draw,
    cx: &mut Context<CanvasPanel>,
) {
    let at = draw.at;
    let mut layers: Vec<Layer> = Vec::new();

    for ((item, body), parent) in items.iter().zip(bodies).zip(frames) {
        if !item.visible {
            draw.targets.hold(&item.id);
            continue;
        }

        let preview = draw
            .preview
            .filter(|(id, _)| *id == item.id)
            .map(|(_, case)| case);
        let applied = states::resolve(item, draw.cases, preview);
        let length = states::ease_length(item, draw.still);
        let faded = draw.fades.step(&item.id, &applied, length, draw.now);

        let own = item;
        let placed = states::placed(own, applied.case);
        let item: &CanvasItem = &placed;

        let resting = faded.pictures;
        let weights = canvas::looks::weights(item, draw.looks, draw.inherited);
        let faded = match weights {
            Some(weights) => canvas::looks::over(item, applied.case, faded, weights),
            None => faded,
        };

        if !faded.shown && !at.design {
            draw.targets.hold(&item.id);
            continue;
        }
        let ghost = draw.ghost
            || if at.design {
                !applied.visible
            } else {
                !faded.pointer
            };

        let through = draw.through
            || (item.hit == HitTest::Off && !matches!(item.content, Content::Grid { .. }));

        let mut live = routes::live_for(draw.lives, item);
        if applied.visible || !at.design {
            live = states::fold(live, faded.opacity);
        } else if !draw.ghost {
            live.opacity *= states::GHOST;
        }

        let flat = shader_item::sits_flat(&item.content, draw.shaders.painted_flat(&item.id, cx));
        let kind = if flat {
            ShapeKind::Flat
        } else {
            ShapeKind::Perspective
        };
        let shape = |corners, kind| Shape {
            id: item.id.clone(),
            groups: groups.to_vec(),
            corners,
            label: SharedString::from(if item.name.is_empty() {
                item.id.clone()
            } else {
                item.name.clone()
            }),
            kind,
            locked: item.locked,
            hidden: ghost || through,
            pictures: None,
            anchor: item.place.anchor,
            own: corners,
            pivot: item.place.pivot(),
        };
        let projected = || {
            project(
                item,
                parent,
                &at.camera,
                at.viewport,
                at.pointer,
                flat,
                &live,
            )
        };

        match (body, &own.content) {
            (Body::Grid(grid), _) => {
                let Some(projected) = projected() else {
                    continue;
                };
                let mut elements = vec![grid_element(
                    item,
                    grid,
                    projected.corners,
                    projected.opacity,
                )];
                if ghost && !at.design {
                    elements.push(blocker(projected.corners));
                }
                layers.push(Layer {
                    depth: projected.depth,
                    elements,
                    shapes: vec![shape(projected.corners, ShapeKind::Grid)],
                });
            }

            (Body::Group(children), Content::Group { items }) => {
                let parent = &canvas::stack::placed_in(
                    item, items, parent, draw.cases, at.design, draw.still, draw.rooms, draw.now,
                );
                let frame = child_frame(item, parent, &live);
                let center = [frame.size[0] / 2., frame.size[1] / 2., 0.];
                let depth = frame.transform.point(center)[2];
                let laid = states::placed_children(items, draw.cases, draw.preview);
                let frames = canvas::stack::frames(
                    item, &frame, &laid, items, draw.cases, at.design, draw.still, draw.rooms,
                    draw.now,
                );

                let mut path = groups.to_vec();
                path.push(item.id.clone());

                let mut inner = Draw {
                    at,
                    lives: draw.lives,
                    values: draw.values,
                    cases: draw.cases,
                    looks: draw.looks,
                    inherited: weights,
                    preview: draw.preview,
                    ghost,
                    through,
                    fades: &mut *draw.fades,
                    rooms: &mut *draw.rooms,
                    now: draw.now,
                    still: draw.still,
                    images: &mut *draw.images,
                    shaders: &mut *draw.shaders,
                    textures: &mut *draw.textures,
                    targets: &mut *draw.targets,
                    layers: Vec::new(),
                    shapes: Vec::new(),
                };
                place(items, children, &frames, &path, &mut inner, cx);
                let Draw {
                    layers: elements,
                    mut shapes,
                    ..
                } = inner;

                // An empty group has no children to draw around, so in design mode it shows its
                // own box, where its + sits.
                let bound = around(&shapes).or_else(|| {
                    (at.design && items.is_empty())
                        .then(projected)
                        .flatten()
                        .map(|projected| projected.corners)
                });
                if let Some(bound) = bound {
                    let mut group = shape(bound, ShapeKind::Group);
                    if at.design
                        && let Some(projected) = projected()
                    {
                        group.own = projected.corners;
                    }
                    shapes.push(group);
                }
                layers.push(Layer {
                    depth,
                    elements,
                    shapes,
                });
            }

            (Body::Image, _) => {
                let by_picture = !at.design && item.hit == HitTest::Picture;
                let drawn = image::element(
                    item,
                    &faded.pictures,
                    &resting,
                    parent,
                    at,
                    &live,
                    draw.images,
                    by_picture,
                    cx,
                );
                let Some(projected) = projected() else {
                    continue;
                };
                let mut shape = shape(projected.corners, ShapeKind::Perspective);
                shape.pictures = drawn.pictures;
                layers.push(Layer {
                    depth: projected.depth,
                    elements: drawn.elements,
                    shapes: vec![shape],
                });
            }

            (Body::Shader, _) => {
                let Some(projected) = projected() else {
                    continue;
                };
                let element = canvas::on_stage(&projected.corners, at.viewport)
                    .then(|| shader_item::element(item, projected, at.design, draw.shaders, cx))
                    .flatten();
                layers.push(Layer {
                    depth: projected.depth,
                    elements: element.into_iter().collect(),
                    shapes: vec![shape(projected.corners, kind)],
                });
            }

            (
                Body::Text(line),
                Content::Text {
                    text: pattern,
                    font,
                    size,
                    color,
                    align,
                },
            ) => {
                let Some(projected) = projected() else {
                    continue;
                };
                let (shown, faint) = text::in_design(line.render(draw.values), pattern, at.design);
                let paint = text::Paint {
                    id: item.id.clone(),
                    text: SharedString::from(shown),
                    family: font.clone(),
                    size: size * parent.rest * item.place.scale,
                    color: text::mixed(&faded.colors, color),
                    opacity: projected.opacity * if faint { text::FAINT } else { 1. },
                    align: *align,
                };
                let rest = rox_canvas::rest_size(item, parent);
                let element = canvas::on_stage(&projected.corners, at.viewport)
                    .then(|| text::element(paint, projected.corners, rest));

                layers.push(Layer {
                    depth: projected.depth,
                    elements: element.into_iter().collect(),
                    shapes: vec![shape(projected.corners, kind)],
                });
            }

            (Body::Target, Content::Target { .. }) => {
                let Some(projected) = projected() else {
                    draw.targets.hold(&item.id);
                    continue;
                };
                let seen = canvas::on_stage(&projected.corners, at.viewport);
                let rest = rox_canvas::rest_size(item, parent);
                let element = draw.targets.element(
                    item,
                    seen.then_some(projected),
                    rest,
                    at.design,
                    CanvasPanel::answer_target_prompt,
                    cx,
                );

                layers.push(Layer {
                    depth: projected.depth,
                    elements: element.into_iter().collect(),
                    shapes: vec![shape(projected.corners, kind)],
                });
            }

            (Body::Unknown, content) if texture::is_test(content) => {
                let Some(projected) = projected() else {
                    continue;
                };
                let view = draw
                    .textures
                    .entry(item.id.clone())
                    .or_insert_with(|| {
                        cx.new(|cx| TextureView::new(texture::gradient(256, 256), cx))
                    })
                    .clone();
                let seen = canvas::on_stage(&projected.corners, at.viewport);
                view.update(cx, |view, _| view.place(seen.then_some(projected)));

                layers.push(Layer {
                    depth: projected.depth,
                    elements: vec![view.into_any_element()],
                    shapes: vec![shape(projected.corners, kind)],
                });
            }

            _ => {
                let Some(projected) = projected() else {
                    continue;
                };
                layers.push(Layer {
                    depth: projected.depth,
                    elements: Vec::new(),
                    shapes: vec![shape(projected.corners, kind)],
                });
            }
        }
    }

    let depths: Vec<f32> = layers.iter().map(|layer| layer.depth).collect();
    let mut layers: Vec<Option<Layer>> = layers.into_iter().map(Some).collect();
    for ix in paint_order(&depths) {
        if let Some(layer) = layers[ix].take() {
            draw.layers.extend(layer.elements);
            draw.shapes.extend(layer.shapes);
        }
    }
}

fn blocker(corners: [[f32; 2]; 4]) -> AnyElement {
    let (origin, extent) = canvas::bbox(&corners);

    div()
        .absolute()
        .left(px(origin[0]))
        .top(px(origin[1]))
        .w(px(extent[0]))
        .h(px(extent[1]))
        .occlude()
        .into_any_element()
}

fn around(shapes: &[Shape]) -> Option<[[f32; 2]; 4]> {
    let corners: Vec<[f32; 2]> = shapes.iter().flat_map(|shape| shape.corners).collect();
    let first = *corners.first()?;

    let (mut min, mut max) = (first, first);
    for [x, y] in corners {
        min = [min[0].min(x), min[1].min(y)];
        max = [max[0].max(x), max[1].max(y)];
    }

    Some([min, [max[0], min[1]], max, [min[0], max[1]]])
}

fn grid_element(
    item: &CanvasItem,
    grid: &Grid,
    corners: [[f32; 2]; 4],
    opacity: f32,
) -> AnyElement {
    let (origin, extent) = canvas::bbox(&corners);

    div()
        .id(SharedString::from(format!("canvas-grid-{}", item.id)))
        .absolute()
        .left(px(origin[0]))
        .top(px(origin[1]))
        .w(px(extent[0]))
        .h(px(extent[1]))
        .when(opacity < 1., |d| d.opacity(opacity))
        .child(AnyView::from(grid.area.clone()).cached(StyleRefinement::default().size_full()))
        .into_any_element()
}
