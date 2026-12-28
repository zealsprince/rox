use std::panic::Location;

use gpui::{
    AnyElement, AnyView, App, Bounds, ContentMask, Context, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, SharedString, StyleRefinement, Window, div, prelude::*,
    px,
};
use rox_canvas::{
    CanvasItem, Content, Frame, Hit as HitTest, Viewport, child_frame, frame_corners, paint_order,
    project,
};

use super::{CanvasPanel, Draw, Shape, ShapeKind};
use crate::canvas::grid::Grid;
use crate::canvas::image;
use crate::canvas::reveal::{self, Veil};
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

impl Layer {
    /// Cuts the layer off at the box around `corners`. gpui clips to upright boxes only, so in a
    /// turned parent the overhang ends at the box around the turn.
    fn cut_to(&mut self, corners: &[[f32; 2]; 4], viewport: Viewport) {
        let (origin, extent) = canvas::bbox(corners);
        let clip = [
            origin[0],
            origin[1],
            origin[0] + extent[0],
            origin[1] + extent[1],
        ];
        for shape in &mut self.shapes {
            shape.cut_to(clip);
        }

        if self.elements.is_empty() {
            return;
        }
        self.elements = vec![clipped(
            origin,
            extent,
            viewport,
            std::mem::take(&mut self.elements),
        )];
    }

    /// The slide moves what's drawn and leaves the shapes, so an item can't slide out from under
    /// the pointer that called it up.
    fn wear(&mut self, veil: &Veil, viewport: Viewport) {
        if veil.slide > 0.
            && !self.elements.is_empty()
            && let Some(corners) = around(&self.shapes)
        {
            let (origin, extent) = canvas::bbox(&corners);
            let edges = [
                origin[0],
                origin[1],
                origin[0] + extent[0],
                origin[1] + extent[1],
            ];
            let way = reveal::way_out(edges, [viewport.width, viewport.height]);

            let moved = div()
                .absolute()
                .left(px(way[0] * veil.slide))
                .top(px(way[1] * veil.slide))
                .w(px(viewport.width))
                .h(px(viewport.height))
                .children(std::mem::take(&mut self.elements));
            self.elements = vec![moved.into_any_element()];
        }

        if let Some(stop) = &veil.stop {
            // In a group of its own, as a panel is: gpui orders a deeper group after a shallow one.
            let stop = div()
                .absolute()
                .size_0()
                .tab_group()
                .child(div().size_0().track_focus(stop));
            self.elements.insert(0, stop.into_any_element());
        }
    }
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
        let length = states::ease_length(item, draw.turn);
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

        let veil = draw.veils.get(&item.id);
        let gone = draw.gone || veil.is_some_and(|veil| veil.gone);
        let faint =
            draw.faint || (!at.design && veil.is_some_and(|veil| veil.opacity < reveal::TAKES));

        let mut live = routes::live_for(draw.lives, item);
        if applied.visible || !at.design {
            live = states::fold(live, faded.opacity);
        } else if !draw.ghost {
            live.opacity *= states::GHOST;
        }
        if let Some(veil) = veil {
            live = states::fold(live, veil.opacity);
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
            hidden: ghost || through || faint,
            pictures: None,
            anchor: item.place.anchor,
            own: corners,
            pivot: item.place.pivot(),
            clip: None,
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

        let first = layers.len();
        match (body, &own.content) {
            (Body::Grid(grid), _) => {
                let Some(projected) = projected() else {
                    continue;
                };
                let mut elements = Vec::new();
                if !gone {
                    let grid = grid_element(item, grid, projected.corners, projected.opacity);
                    elements.push(Untouched::when(faint, grid));
                    if ghost && !at.design {
                        elements.push(blocker(projected.corners));
                    }
                }
                layers.push(Layer {
                    depth: projected.depth,
                    elements,
                    shapes: vec![shape(projected.corners, ShapeKind::Grid)],
                });
            }

            (Body::Group(children), Content::Group { items }) => {
                let parent = &canvas::stack::placed_in(
                    item, items, parent, draw.cases, at.design, draw.turn, draw.rooms, draw.now,
                );
                let frame = child_frame(item, parent, &live);
                let center = [frame.size[0] / 2., frame.size[1] / 2., 0.];
                let depth = frame.transform.point(center)[2];
                let laid = states::placed_children(items, draw.cases, draw.preview);
                let frames = canvas::stack::frames(
                    item, &frame, &laid, items, draw.cases, at.design, draw.turn, draw.rooms,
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
                    veils: draw.veils,
                    gone,
                    faint,
                    fades: &mut *draw.fades,
                    rooms: &mut *draw.rooms,
                    now: draw.now,
                    turn: draw.turn,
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

            (Body::Image, Content::Image { asset, .. }) if gone => {
                // Asked for all the same, so it's decoded by the time it's called up.
                draw.images.look(asset, cx);
                let Some(projected) = projected() else {
                    continue;
                };
                layers.push(Layer {
                    depth: projected.depth,
                    elements: Vec::new(),
                    shapes: vec![shape(projected.corners, ShapeKind::Perspective)],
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
                let element = (!gone && canvas::on_stage(&projected.corners, at.viewport))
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
                let (shown, stand_in) =
                    text::in_design(line.render(draw.values), pattern, at.design);
                let paint = text::Paint {
                    id: item.id.clone(),
                    text: SharedString::from(shown),
                    family: font.clone(),
                    size: size * parent.rest * item.place.scale,
                    color: text::mixed(&faded.colors, color),
                    opacity: projected.opacity * if stand_in { text::FAINT } else { 1. },
                    align: *align,
                };
                let rest = rox_canvas::rest_size(item, parent);
                let element = (!gone && canvas::on_stage(&projected.corners, at.viewport))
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
                let element = if gone {
                    draw.targets.hold(&item.id);
                    Vec::new()
                } else {
                    draw.targets.element(
                        item,
                        seen.then_some(projected),
                        rest,
                        at.design,
                        CanvasPanel::answer_target_prompt,
                        cx,
                    )
                };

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

        if let Some(veil) = veil {
            for layer in &mut layers[first..] {
                layer.wear(veil, at.viewport);
            }
        }

        if item.place.fills()
            && let Some(corners) = frame_corners(parent, &at.camera, at.viewport, at.pointer)
        {
            for layer in &mut layers[first..] {
                layer.cut_to(&corners, at.viewport);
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

/// The inner box puts the elements back on the canvas's own origin, which they're placed from.
fn clipped(
    origin: [f32; 2],
    extent: [f32; 2],
    viewport: Viewport,
    elements: Vec<AnyElement>,
) -> AnyElement {
    div()
        .absolute()
        .left(px(origin[0]))
        .top(px(origin[1]))
        .w(px(extent[0]))
        .h(px(extent[1]))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left(px(-origin[0]))
                .top(px(-origin[1]))
                .w(px(viewport.width))
                .h(px(viewport.height))
                .children(elements),
        )
        .into_any_element()
}

/// Paints its child without letting it have the pointer, which goes to what's behind it.
struct Untouched(AnyElement);

impl Untouched {
    fn when(untouched: bool, child: AnyElement) -> AnyElement {
        if untouched {
            Untouched(child).into_any_element()
        } else {
            child
        }
    }
}

impl IntoElement for Untouched {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Untouched {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.0.request_layout(window, cx), ())
    }

    /// A hitbox keeps the mask it was made under, and nothing is inside an empty one.
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let nothing = ContentMask {
            bounds: Bounds::default(),
        };
        window.with_content_mask(Some(nothing), |window| self.0.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.paint(window, cx);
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

/// The box around what shows of the shapes.
pub(super) fn around(shapes: &[Shape]) -> Option<[[f32; 2]; 4]> {
    let edges = shapes.iter().filter_map(|shape| {
        let edges = shape.edges();
        let Some(clip) = shape.clip else {
            return Some(edges);
        };

        let shown = canvas::shared(edges, clip);
        (shown[0] <= shown[2] && shown[1] <= shown[3]).then_some(shown)
    });

    let [left, top, right, bottom] = edges.reduce(|a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })?;

    Some([[left, top], [right, top], [right, bottom], [left, bottom]])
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
