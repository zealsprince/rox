use std::collections::HashSet;

use gpui::SharedString;
use rox_canvas::{CanvasItem, CanvasState, Content, Cost, TargetSize};
use rox_core::settings::roxo::ObjectBundle;
use rox_core::settings::{self, PostShaderConfig, WorkspaceBundle};
use rox_viz::signal::Route;
use serde::Deserialize as _;
use serde_json::{Value, json};

use crate::panels::canvas::PANEL_NAME;

// Mean main-thread cost crossed 8.3 ms, half a 60 Hz frame, here on a 5950X + RX 6800 XT.
const GRIDS: usize = 70;
const SHADER_SURFACES: usize = 68;

// Measured on the same machine: 8.2 ms at 18.7 megapixels of targets, 8.8 ms at 19.4.
const TARGET_PIXELS: u64 = 18_800_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Weight {
    pub cost: Cost,
    pub shader_surfaces: usize,
    pub moving_grids: usize,
    pub time_routes: usize,
    pub following: usize,
}

impl Weight {
    fn max(self, other: Weight) -> Weight {
        Weight {
            cost: Cost {
                items: self.cost.items.max(other.cost.items),
                grids: self.cost.grids.max(other.cost.grids),
                shaders: self.cost.shaders.max(other.cost.shaders),
                depth: self.cost.depth.max(other.cost.depth),
                targets: self.cost.targets.max(other.cost.targets),
                target_pixels: self.cost.target_pixels.max(other.cost.target_pixels),
            },
            shader_surfaces: self.shader_surfaces.max(other.shader_surfaces),
            moving_grids: self.moving_grids.max(other.moving_grids),
            time_routes: self.time_routes.max(other.time_routes),
            following: self.following.max(other.following),
        }
    }
}

pub(crate) fn weigh(dump: &Value, bundle: &WorkspaceBundle) -> Weight {
    let mut weight = weigh_dump(dump);

    let on = |pass: &Option<PostShaderConfig>| pass.as_ref().is_some_and(|pass| pass.enabled);
    weight.shader_surfaces +=
        usize::from(on(&bundle.post_shader)) + usize::from(on(&bundle.backdrop_shader));

    weight
}

pub(crate) fn heaviest(bundle: &WorkspaceBundle) -> Weight {
    bundle
        .layouts
        .iter()
        .map(|layout| weigh(&layout.dump, bundle))
        .fold(weigh(&Value::Null, bundle), Weight::max)
}

pub(crate) fn weigh_object(bundle: &ObjectBundle) -> Weight {
    weigh_dump(&canvas_node(json!({
        "items": [bundle.item],
        "routes": bundle.routes,
    })))
}

pub(crate) fn weigh_canvas(config: Value) -> Weight {
    weigh_dump(&canvas_node(config))
}

fn canvas_node(config: Value) -> Value {
    json!({ "panel_name": PANEL_NAME, "info": { "panel": config } })
}

fn weigh_dump(dump: &Value) -> Weight {
    let mut tally = Tally::default();
    find_canvases(dump, 0, &mut tally);

    let sources = settings::dump_shader_sources(dump).len();
    tally.weight.shader_surfaces = sources.saturating_sub(tally.item_sources);

    tally.weight
}

#[derive(Default)]
struct Tally {
    weight: Weight,
    item_sources: usize,
}

fn find_canvases(value: &Value, level: usize, tally: &mut Tally) {
    match value {
        Value::Object(map) => {
            if map.get("panel_name").and_then(Value::as_str) == Some(PANEL_NAME) {
                if let Some(config) = map.get("info").and_then(|info| info.get("panel")) {
                    canvas(config, level, tally);
                }
                return;
            }

            map.values()
                .for_each(|child| find_canvases(child, level, tally));
        }

        Value::Array(items) => items
            .iter()
            .for_each(|item| find_canvases(item, level, tally)),

        _ => {}
    }
}

fn canvas(config: &Value, level: usize, tally: &mut Tally) {
    let Ok(state) = CanvasState::deserialize(config) else {
        return;
    };
    let routes = config
        .get("routes")
        .and_then(|routes| Vec::<Route>::deserialize(routes).ok())
        .unwrap_or_default();

    let cost = state.cost();
    let (following, kept) = following(&state);
    let sum = &mut tally.weight.cost;
    sum.items += cost.items;
    sum.grids += cost.grids;
    sum.shaders += cost.shaders;
    sum.depth = sum.depth.max(level + cost.depth);
    sum.targets += cost.targets;
    sum.target_pixels = sum
        .target_pixels
        .saturating_add(cost.target_pixels.saturating_sub(kept));
    tally.weight.following += following;

    tally.weight.time_routes += routes
        .iter()
        .filter(|route| route.enabled && route.time.is_some())
        .count();

    let routed: HashSet<&str> = routes
        .iter()
        .filter(|route| route.enabled)
        .filter_map(|route| route.target.rsplit_once('.').map(|(id, _)| id))
        .collect();

    items(&state.items, &routed, false, level, tally);
}

fn items(
    items: &[CanvasItem],
    routed: &HashSet<&str>,
    moved: bool,
    level: usize,
    tally: &mut Tally,
) {
    for item in items {
        let moved = moved || routed.contains(item.id.as_str());

        match &item.content {
            Content::Grid { dock } => {
                tally.weight.moving_grids += usize::from(moved);
                find_canvases(dock, level + 1, tally);
            }

            Content::Group { items: children } => {
                self::items(children, routed, moved, level + 1, tally);
            }

            Content::Shader { shader } => {
                tally.item_sources +=
                    usize::from(shader.get("source").is_some_and(Value::is_string));
            }

            _ => {}
        }
    }
}

fn pixels([width, height]: [u32; 2]) -> u64 {
    u64::from(width) * u64::from(height)
}

fn following(canvas: &CanvasState) -> (usize, u64) {
    let mut out = (0, 0u64);
    canvas.walk(&mut |item, _| {
        if let Content::Target {
            sizing: TargetSize::Follow,
            width,
            height,
            ..
        } = &item.content
        {
            out.0 += 1;
            out.1 = out.1.saturating_add(pixels([*width, *height]));
        }
    });

    out
}

pub(crate) fn drawing(
    mut weight: Weight,
    canvas: &CanvasState,
    drawn: impl Fn(&str) -> Option<[u32; 2]>,
) -> Weight {
    canvas.walk(&mut |item, _| {
        if let Content::Target {
            sizing: TargetSize::Follow,
            ..
        } = &item.content
        {
            let now = drawn(&item.id).map_or(0, pixels);
            let sum = &mut weight.cost.target_pixels;
            *sum = sum.saturating_add(now);
            weight.following = weight.following.saturating_sub(1);
        }
    });

    weight
}

pub(crate) fn tally(weight: &Weight) -> SharedString {
    let cost = &weight.cost;
    if cost.items == 0 {
        return rox_i18n::t!("canvas-weight-empty");
    }

    let count = |n: usize| n as u64;
    let mut parts: Vec<String> = Vec::new();
    if cost.grids > 0 {
        parts.push(
            match weight.moving_grids {
                0 => rox_i18n::t!("canvas-weight-grids", count = count(cost.grids)),
                moving => rox_i18n::t!(
                    "canvas-weight-grids-moving",
                    count = count(cost.grids),
                    moving = count(moving)
                ),
            }
            .to_string(),
        );
    }
    if cost.shaders > 0 {
        parts.push(rox_i18n::t!("canvas-weight-shaders", count = count(cost.shaders)).to_string());
    }
    if weight.shader_surfaces > 0 {
        parts.push(
            rox_i18n::t!(
                "canvas-weight-surfaces",
                count = count(weight.shader_surfaces)
            )
            .to_string(),
        );
    }
    if cost.depth > 0 {
        parts.push(rox_i18n::t!("canvas-weight-depth", count = count(cost.depth)).to_string());
    }

    let items = rox_i18n::t!("canvas-weight-items", count = count(cost.items));
    if parts.is_empty() {
        return items;
    }

    let joiner = rox_i18n::t!("canvas-weight-joiner");
    rox_i18n::t!(
        "canvas-weight-tally",
        items = items.to_string(),
        parts = parts.join(joiner.as_ref())
    )
}

pub(crate) fn target_counts(weight: &Weight) -> Option<SharedString> {
    if weight.cost.targets == 0 {
        return None;
    }

    Some(rox_i18n::t!(
        "canvas-weight-targets",
        count = weight.cost.targets as u64,
        megapixels = megapixels(weight.cost.target_pixels)
    ))
}

pub(crate) fn animates(weight: &Weight, still: bool) -> Option<SharedString> {
    let key = if still {
        "canvas-weight-held-still"
    } else {
        "canvas-weight-animates"
    };
    (weight.time_routes > 0).then(|| rox_i18n::t!(key, count = weight.time_routes as u64))
}

pub(crate) fn warnings(weight: &Weight) -> Vec<SharedString> {
    let over = [
        (weight.cost.grids, GRIDS, "canvas-weight-many-grids"),
        (
            weight.shader_surfaces,
            SHADER_SURFACES,
            "canvas-weight-many-shaders",
        ),
    ];

    let mut lines: Vec<SharedString> = over
        .into_iter()
        .filter(|(count, threshold, _)| count >= threshold)
        .map(|(count, _, key)| rox_i18n::t!(key, count = count as u64))
        .collect();

    if weight.cost.target_pixels >= TARGET_PIXELS {
        let megapixels = megapixels(weight.cost.target_pixels);
        lines.push(match weight.following {
            0 => rox_i18n::t!("canvas-weight-heavy-targets", megapixels = megapixels),
            count => rox_i18n::t!(
                "canvas-weight-heavy-targets-following",
                megapixels = megapixels,
                count = count as u64
            ),
        });
    }

    lines
}

fn megapixels(pixels: u64) -> String {
    rox_i18n::format::format_float(pixels as f64 / 1_000_000., 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(id: &str, dock: Value) -> Value {
        json!({ "id": id, "content": { "kind": "grid", "dock": dock } })
    }

    fn plain_dock() -> Value {
        json!({ "version": 1, "center": { "panel_name": "StackPanel", "children": [] } })
    }

    fn dock_with_canvas(items: Value, routes: Value) -> Value {
        json!({
            "version": 1,
            "center": {
                "panel_name": "StackPanel",
                "children": [{
                    "panel_name": "TabPanel",
                    "children": [{
                        "panel_name": PANEL_NAME,
                        "children": [],
                        "info": { "panel": { "items": items, "routes": routes } },
                    }],
                    "info": { "tabs": { "active_index": 0 } },
                }],
                "info": { "stack": { "sizes": [], "axis": 1 } },
            },
        })
    }

    fn route(target: &str, enabled: bool) -> Value {
        json!({ "enabled": enabled, "signal": 1, "target": target, "from": 0.0, "to": 1.0 })
    }

    fn bare() -> WorkspaceBundle {
        WorkspaceBundle::default()
    }

    #[test]
    fn a_following_target_weighs_what_it_draws() {
        let canvas: CanvasState = serde_json::from_value(json!({ "items": [
            { "id": "fixed", "content": {
                "kind": "target", "owner": "plugin:a", "width": 1920, "height": 1080, "sizing": "fixed"
            } },
            { "id": "follows", "content": {
                "kind": "target", "owner": "plugin:b", "width": 1280, "height": 720, "sizing": "follow"
            } },
            { "id": "group", "content": { "kind": "group", "items": [
                { "id": "inside", "content": {
                    "kind": "target", "owner": "plugin:c", "width": 1280, "height": 720, "sizing": "follow"
                } }
            ] } }
        ] }))
        .unwrap();
        let weight = weigh_canvas(serde_json::to_value(&canvas).unwrap());
        assert_eq!(
            weight.cost.target_pixels,
            1920 * 1080,
            "a following one's saved size isn't what it draws"
        );
        assert_eq!((weight.cost.targets, weight.following), (3, 2));

        let drawn = drawing(weight, &canvas, |id| match id {
            "follows" => Some([3840, 2144]),
            _ => None,
        });
        assert_eq!(drawn.cost.target_pixels, 1920 * 1080 + 3840 * 2144);
        assert_eq!((drawn.cost.targets, drawn.following), (3, 0));
    }

    #[test]
    fn a_card_warns_only_on_the_targets_it_can_size_and_names_the_rest() {
        rox_i18n::pin_thread_locale("en-CA");
        let target = |id: &str, width: u32, follow: bool| {
            let sizing = if follow { "follow" } else { "fixed" };
            let content = json!({
                "kind": "target", "owner": "plugin:a", "width": width, "height": 2160, "sizing": sizing
            });
            json!({ "id": id, "content": content })
        };

        let follows = weigh_canvas(json!({ "items": [
            target("a", 3840, true), target("b", 3840, true), target("c", 3840, true)
        ] }));
        assert_eq!(follows.cost.target_pixels, 0);
        assert!(warnings(&follows).is_empty());

        let mixed = weigh_canvas(json!({ "items": [
            target("a", 3840, false), target("b", 3840, false), target("c", 3840, false),
            target("d", 3840, true)
        ] }));
        assert_eq!(
            warnings(&mixed),
            [SharedString::from(
                "Render targets: 24.9 megapixels, more than draws smoothly. Following their item and not counted until they draw: 1"
            )]
        );
    }

    #[test]
    fn a_layout_with_no_canvas_weighs_nothing() {
        let dump = json!({
            "version": 1,
            "center": {
                "panel_name": "StackPanel",
                "children": [{ "panel_name": "playback", "children": [], "info": { "panel": {} } }],
            },
        });

        assert_eq!(weigh(&dump, &bare()), Weight::default());
        assert_eq!(heaviest(&bare()), Weight::default());
    }

    #[test]
    fn a_canvas_inside_a_canvas_is_counted_and_deepens() {
        let inner = dock_with_canvas(json!([grid("leaf", plain_dock())]), json!([]));
        let dump = dock_with_canvas(json!([grid("outer", inner)]), json!([]));

        let weight = weigh(&dump, &bare());
        assert_eq!(weight.cost.items, 2);
        assert_eq!(weight.cost.grids, 2);
        assert_eq!(weight.cost.depth, 1);
    }

    #[test]
    fn a_group_deepens_without_adding_a_grid() {
        let group = json!({
            "id": "g",
            "content": { "kind": "group", "items": [{ "id": "t", "content": {
                "kind": "text", "text": "a", "size": 12.0, "color": "text",
            } }] },
        });
        let weight = weigh(&dock_with_canvas(json!([group]), json!([])), &bare());

        assert_eq!(weight.cost.items, 2);
        assert_eq!(weight.cost.grids, 0);
        assert_eq!(weight.cost.depth, 1);
    }

    #[test]
    fn a_grid_on_a_route_is_a_moving_grid() {
        let group = json!({
            "id": "g",
            "content": { "kind": "group", "items": [grid("inside", plain_dock())] },
        });
        let items = json!([grid("a", plain_dock()), grid("b", plain_dock()), group]);
        let routes = json!([route("a.x", true), route("g.opacity", true)]);

        let weight = weigh(&dock_with_canvas(items, routes), &bare());
        assert_eq!(weight.cost.grids, 3);
        assert_eq!(
            weight.moving_grids, 2,
            "a, and the grid in the routed group"
        );
    }

    #[test]
    fn a_disabled_route_moves_nothing() {
        let items = json!([grid("a", plain_dock())]);
        let weight = weigh(
            &dock_with_canvas(items, json!([route("a.x", false)])),
            &bare(),
        );

        assert_eq!(weight.cost.grids, 1);
        assert_eq!(weight.moving_grids, 0);
    }

    #[test]
    fn a_time_route_says_the_canvas_animates() {
        let items = json!([{ "id": "logo", "content": { "kind": "image", "asset": "a" } }]);
        let mut timed = route("logo.y", true);
        timed["time"] = json!({ "period": 4.0, "shape": "sine" });
        let mut off = route("logo.x", false);
        off["time"] = json!({});

        let weight = weigh(
            &dock_with_canvas(
                items.clone(),
                json!([timed, off, route("logo.opacity", true)]),
            ),
            &bare(),
        );
        assert_eq!(weight.time_routes, 1, "only the switched-on time route");
        assert!(animates(&weight, false).is_some());
        assert_ne!(animates(&weight, true), animates(&weight, false));
        assert!(
            warnings(&weight).is_empty(),
            "animating isn't over anything"
        );

        let still = weigh(
            &dock_with_canvas(items, json!([route("logo.y", true)])),
            &bare(),
        );
        assert_eq!(still.time_routes, 0);
        assert!(animates(&still, false).is_none());
        assert!(animates(&still, true).is_none());
    }

    #[test]
    fn the_tally_names_only_what_a_canvas_has() {
        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(
            tally(&weigh_canvas(json!({ "items": [] }))),
            "Nothing on this canvas yet. Add an item with the + above."
        );

        let text = json!({ "id": "t", "content": {
            "kind": "text", "text": "a", "size": 12.0, "color": "text",
        } });
        assert_eq!(
            tally(&weigh_canvas(json!({ "items": [text.clone()] }))),
            "Draws 1 item"
        );

        let group = json!({ "id": "g", "content": { "kind": "group", "items": [
            grid("inside", plain_dock()), text
        ] } });
        let weight = weigh_canvas(json!({
            "items": [grid("a", plain_dock()), group],
            "routes": [route("a.x", true)],
        }));
        assert_eq!(
            tally(&weight),
            "Draws 4 items: 2 panel grids, 1 of them moving, nested 1 level deep"
        );
    }

    #[test]
    fn nothing_over_gives_no_lines() {
        assert!(warnings(&Weight::default()).is_empty());

        let mut weight = Weight {
            shader_surfaces: SHADER_SURFACES - 1,
            ..Weight::default()
        };
        weight.cost.grids = GRIDS - 1;
        weight.cost.shaders = 500;
        weight.moving_grids = 500;
        assert!(warnings(&weight).is_empty(), "only measured counts warn");

        weight.cost.grids = GRIDS;
        assert_eq!(warnings(&weight).len(), 1);
    }

    #[test]
    fn a_shader_item_is_not_also_a_surface() {
        let shader = json!({
            "id": "s",
            "content": { "kind": "shader", "shader": { "enabled": true, "source": "fn x() {}" } },
        });
        let panel = json!({
            "panel_name": "shader",
            "children": [],
            "info": { "panel": { "source": "fn y() {}" } },
        });
        let inner =
            json!({ "version": 1, "center": { "panel_name": "StackPanel", "children": [panel] } });
        let mut bundle = bare();
        bundle.post_shader = Some(PostShaderConfig {
            enabled: true,
            ..PostShaderConfig::default()
        });

        let weight = weigh(
            &dock_with_canvas(json!([shader, grid("p", inner)]), json!([])),
            &bundle,
        );
        assert_eq!(weight.cost.shaders, 1);
        assert_eq!(
            weight.shader_surfaces, 2,
            "the shader panel and the screen pass"
        );
    }

    #[test]
    fn an_object_weighs_as_its_own_canvas() {
        let item = json!({
            "id": "g",
            "content": { "kind": "group", "items": [grid("a", plain_dock())] },
        });
        let bundle = ObjectBundle {
            item,
            routes: vec![Route {
                target: "a.y".into(),
                ..Route::default()
            }],
            ..ObjectBundle::default()
        };

        let weight = weigh_object(&bundle);
        assert_eq!(weight.cost.items, 2);
        assert_eq!(weight.moving_grids, 1);
        assert_eq!(weight.cost.depth, 1);
    }

    fn target(id: &str, width: u32, height: u32) -> Value {
        json!({
            "id": id,
            "content": {
                "kind": "target", "owner": "plugin:bars", "width": width, "height": height, "sizing": "fixed"
            },
        })
    }

    #[test]
    fn a_target_adds_its_megapixels() {
        let inner = dock_with_canvas(json!([target("deep", 3840, 2160)]), json!([]));
        let group = json!({
            "id": "g",
            "content": { "kind": "group", "items": [target("b", 1280, 720)] },
        });
        let items = json!([target("a", 1920, 1080), group, grid("nest", inner)]);

        let weight = weigh(&dock_with_canvas(items, json!([])), &bare());
        assert_eq!(
            weight.cost.targets, 3,
            "in a group and in a nested canvas too"
        );
        assert_eq!(
            weight.cost.target_pixels,
            1920 * 1080 + 1280 * 720 + 3840 * 2160
        );

        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let line = target_counts(&weight).expect("a line for a canvas with targets");
        assert!(line.contains("11.3"), "{line}");
        assert_eq!(target_counts(&Weight::default()), None);
        assert!(warnings(&weight).is_empty(), "under the threshold");

        let mut heavy = weight;
        heavy.cost.target_pixels = 2 * 3840 * 2160 + 1920 * 1080;
        assert!(warnings(&heavy).is_empty());
        heavy.cost.target_pixels = 2 * 3840 * 2160 + 2240 * 1260;
        assert_eq!(warnings(&heavy).len(), 1);
    }

    #[test]
    fn the_heaviest_layout_sets_each_count() {
        let light = dock_with_canvas(json!([grid("a", plain_dock())]), json!([]));
        let heavy = dock_with_canvas(
            json!([grid("a", plain_dock()), grid("b", plain_dock())]),
            json!([]),
        );
        let mut bundle = bare();
        for (name, dump) in [("light", light), ("heavy", heavy)] {
            bundle.layouts.push(settings::NamedLayout {
                name: name.into(),
                dump,
                size: None,
            });
        }

        assert_eq!(heaviest(&bundle).cost.grids, 2);
    }
}
