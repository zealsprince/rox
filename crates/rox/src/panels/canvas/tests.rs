use super::*;
use rox_canvas::project;
use serde_json::json;

#[test]
fn a_render_told_its_box_lays_out_for_this_frame() {
    let rect = |x: f32, y: f32, w: f32, h: f32| Bounds {
        origin: point(px(x), px(y)),
        size: Size {
            width: px(w),
            height: px(h),
        },
    };

    let view = rect(100., 50., 800., 600.);
    let stage = rect(109., 59., 782., 582.);
    let inset = Inset::between(view, stage);

    let grown = rect(100., 50., 920., 640.);
    assert_eq!(
        laid_out(stage, Some(grown), Some(inset)),
        rect(109., 59., 902., 622.)
    );

    assert_eq!(laid_out(stage, None, Some(inset)), stage);
    assert_eq!(laid_out(stage, Some(grown), None), stage);

    let squeezed = rect(100., 50., 10., 10.);
    assert_eq!(
        laid_out(stage, Some(squeezed), Some(inset)).size,
        Size::default()
    );
}

fn layout() -> Value {
    json!({
        "version": 1,
        "center": {
            "panel_name": "StackPanel",
            "children": [{
                "panel_name": "TabPanel",
                "children": [{
                    "panel_name": "library",
                    "children": [],
                    "info": { "panel": { "locked": true, "columns": [1.5, 2.25] } },
                }],
                "info": { "tabs": { "active_index": 0 } },
            }],
            "info": { "stack": { "sizes": [480.0], "axis": 1 } },
        },
    })
}

#[gpui::test]
fn the_watched_bounds_start_where_the_layers_draw(cx: &mut gpui::TestAppContext) {
    let cx = cx.add_empty_window();
    let watched = Rc::new(Cell::new(Bounds::default()));
    let drawn = Rc::new(Cell::new(Bounds::default()));
    let (watch, layer) = (watched.clone(), drawn.clone());

    cx.draw(
        point(px(0.), px(0.)),
        gpui::size(px(200.), px(100.)),
        move |_, _| {
            div()
                .relative()
                .size_full()
                .p(px(2.))
                .child(pinned(canvas(
                    move |bounds, _, _| watch.set(bounds),
                    |_, _, _, _| {},
                )))
                .child(
                    canvas(move |bounds, _, _| layer.set(bounds), |_, _, _, _| {})
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .size(px(10.)),
                )
        },
    );

    assert_eq!(watched.get().origin, drawn.get().origin);
    assert_eq!(watched.get().size, gpui::size(px(200.), px(100.)));
}

#[test]
fn the_add_row_hides_with_no_renderer_installed() {
    assert!(target_choices(&[]).is_empty());

    let bars = rox_services::renderers::Renderer {
        id: "bars".into(),
        name: "Bars Deluxe".into(),
        label: "Bars".into(),
        approved: false,
        enabled: false,
        signals: Vec::new(),
        rests: false,
        resizes: false,
        settings: Vec::new(),
    };
    let unlabelled = rox_services::renderers::Renderer {
        id: "waves".into(),
        name: "Waves".into(),
        label: " ".into(),
        ..bars.clone()
    };

    assert_eq!(
        target_choices(&[bars, unlabelled]),
        [
            ("plugin:bars".to_string(), "Bars".to_string()),
            ("plugin:waves".to_string(), "Waves".to_string()),
        ],
        "listed whether or not it's switched on, under the owner a target saves"
    );
}

#[test]
fn converting_wraps_the_layout_and_loses_nothing() {
    let wrapped = serde_json::to_value(wrap_layout(layout(), 1)).expect("serializes");

    assert_eq!(wrapped["version"], 1);
    assert!(wrapped["center"]["info"]["stack"].is_object());

    let tabs = &wrapped["center"]["children"];
    assert_eq!(tabs.as_array().map(Vec::len), Some(1));
    let canvas = &tabs[0]["children"];
    assert_eq!(canvas.as_array().map(Vec::len), Some(1));
    assert_eq!(canvas[0]["panel_name"], PANEL_NAME);

    let info: PanelInfo = serde_json::from_value(canvas[0]["info"].clone()).expect("info parses");
    let config: CanvasConfig = panel::config_from_info(&info);
    assert_eq!(config.canvas.items.len(), 1);

    let item = &config.canvas.items[0];
    assert_eq!(item.place.anchor, Anchor::Center);
    assert_eq!(item.place.size, [Length::Stage(1.), Length::Stage(1.)]);

    let mut unlocked = layout();
    unlocked["center"]["children"][0]["children"][0]["info"]["panel"]
        .as_object_mut()
        .expect("a config")
        .remove("locked");
    match &item.content {
        Content::Grid { dock } => assert_eq!(dock, &unlocked),
        _ => panic!("the one item is a grid"),
    }
}

#[test]
fn converting_unlocks_the_layouts_panels_and_nothing_inside_them() {
    let mut dump = layout();
    let library = &mut dump["center"]["children"][0]["children"][0]["info"]["panel"];
    library["max_height"] = json!(24.0);
    library["items"] = json!([{ "id": "logo", "locked": true }]);

    let wrapped = serde_json::to_value(wrap_layout(dump, 1)).expect("serializes");
    let info: PanelInfo =
        serde_json::from_value(wrapped["center"]["children"][0]["children"][0]["info"].clone())
            .expect("info parses");
    let config: CanvasConfig = panel::config_from_info(&info);
    let Content::Grid { dock } = &config.canvas.items[0].content else {
        panic!("the one item is a grid");
    };

    let library = &dock["center"]["children"][0]["children"][0]["info"]["panel"];
    assert!(library.get("locked").is_none());
    assert_eq!(library["max_height"], 24.0);
    assert_eq!(library["items"][0]["locked"], true);
}

fn tabs(id: &str, panels: &[&str], active: usize) -> Value {
    let children: Vec<Value> = panels
        .iter()
        .map(|name| {
            json!({
                "panel_name": name,
                "children": [],
                "info": { "panel": { "locked": true, "from": id } },
            })
        })
        .collect();
    json!({
        "panel_name": "TabPanel",
        "children": children,
        "info": { "tabs": { "active_index": active } },
    })
}

fn split(axis: u64, sizes: &[f32], children: Vec<Value>) -> Value {
    json!({
        "panel_name": "StackPanel",
        "children": children,
        "info": { "stack": { "sizes": sizes, "axis": axis } },
    })
}

fn dump(center: Value) -> Value {
    json!({ "version": 1, "center": center })
}

fn edges(dump: &Value) -> Vec<[f32; 4]> {
    group_boxes(dump).into_iter().map(|g| g.edges).collect()
}

fn close(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
}

fn split_items(dump: Value, area: [f32; 2]) -> Vec<CanvasItem> {
    let state = split_layout(dump, area, 1);
    let info = state.center.children[0].children[0].info.clone();
    let config: CanvasConfig = panel::config_from_info(&info);
    assert_eq!(config.canvas.stage.width, area[0].round());
    config.canvas.items
}

fn drawn(item: &CanvasItem, area: [f32; 2]) -> [f32; 4] {
    let viewport = Viewport {
        width: area[0],
        height: area[1],
    };
    let frame = Frame::stage(&rox_canvas::Stage::default(), viewport);
    let camera = Camera {
        fov: 0.,
        parallax: 0.,
    };
    let face = project(
        item,
        &frame,
        &camera,
        viewport,
        None,
        true,
        &Live::default(),
    )
    .expect("in front of the camera");
    let [top_left, _, bottom_right, _] = face.corners;
    [top_left[0], top_left[1], bottom_right[0], bottom_right[1]]
}

fn at(fractions: [f32; 4], area: [f32; 2]) -> [f32; 4] {
    [
        fractions[0] * area[0],
        fractions[1] * area[1],
        fractions[2] * area[0],
        fractions[3] * area[1],
    ]
}

#[test]
fn a_split_shares_its_box_by_its_sizes() {
    let layout = dump(split(
        0,
        &[300., 700.],
        vec![tabs("a", &["library"], 0), tabs("b", &["queue"], 0)],
    ));

    let boxes = edges(&layout);
    assert_eq!(boxes.len(), 2);
    assert!(close(boxes[0], [0., 0., 0.3, 1.]), "{boxes:?}");
    assert!(close(boxes[1], [0.3, 0., 1., 1.]), "{boxes:?}");
}

#[test]
fn nested_splits_divide_their_parents_box() {
    let layout = dump(split(
        1,
        &[600., 200.],
        vec![
            split(
                0,
                &[250., 750.],
                vec![tabs("a", &["library"], 0), tabs("b", &["art"], 0)],
            ),
            tabs("c", &["playback", "seek"], 1),
        ],
    ));

    let boxes = edges(&layout);
    let want = [
        [0., 0., 0.25, 0.75],
        [0.25, 0., 1., 0.75],
        [0., 0.75, 1., 1.],
    ];
    assert_eq!(boxes.len(), 3);
    for (got, want) in boxes.iter().zip(want) {
        assert!(close(*got, want), "{got:?} against {want:?}");
    }

    let area = [1000., 800.];
    let items = split_items(layout, area);
    assert_eq!(items.len(), 3);
    for size in [area, [1600., 900.]] {
        for (item, want) in items.iter().zip(want) {
            let px = at(want, size);
            let got = drawn(item, size);
            assert!(
                got.iter().zip(px).all(|(a, b)| (a - b).abs() < 0.01),
                "{} at {got:?} in {size:?}, the group at {px:?}",
                item.id
            );
        }
    }

    let ids: Vec<&str> = items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["grid", "grid-2", "grid-3"]);
}

#[test]
fn an_off_centre_group_keeps_its_place_at_any_size() {
    let layout = dump(split(
        0,
        &[200., 300., 500.],
        vec![
            tabs("a", &["library"], 0),
            tabs("b", &["art"], 0),
            tabs("c", &["queue"], 0),
        ],
    ));
    let area = [1000., 600.];
    let items = split_items(layout, area);

    let middle = &items[1];
    assert_eq!(middle.place.anchor, Anchor::TopLeft);
    assert!(matches!(middle.place.size[0], Length::Stage(w) if (w - 0.3).abs() < 1e-6));
    assert!(matches!(middle.place.position.xy[0], Length::Stage(x) if (x - 0.2).abs() < 1e-6));

    for size in [area, [1400., 600.], [640., 900.]] {
        let got: Vec<[f32; 4]> = items.iter().map(|item| drawn(item, size)).collect();
        assert!((got[1][0] - 0.2 * size[0]).abs() < 0.01, "{got:?}");
        assert!((got[1][2] - 0.5 * size[0]).abs() < 0.01, "{got:?}");
        assert!((got[0][2] - got[1][0]).abs() < 0.01, "{got:?}");
        assert!((got[1][2] - got[2][0]).abs() < 0.01, "{got:?}");
    }
}

#[test]
fn a_single_group_fills_the_stage() {
    let items = split_items(layout(), [1280., 720.]);

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].place.anchor, Anchor::TopLeft);
    assert_eq!(items[0].place.position.resolve([1280., 720.]), [0.; 3]);
    assert_eq!(items[0].place.size, [Length::Stage(1.), Length::Stage(1.)]);
}

fn assert_drawn_at(items: &[CanvasItem], want: &[[f32; 4]], area: [f32; 2]) {
    assert_eq!(items.len(), want.len(), "{items:?}");

    for (item, want) in items.iter().zip(want) {
        let px = at(*want, area);
        let got = drawn(item, area);
        assert!(
            got.iter().zip(px).all(|(a, b)| (a - b).abs() < 0.01),
            "{} at {got:?}, the group at {px:?}",
            item.id
        );
    }
}

#[test]
fn one_panel_filling_the_window_fills_the_stage() {
    let area = [1600., 970.];
    let layout = dump(split(1, &[970.], vec![tabs("a", &["milkdrop"], 0)]));

    assert_drawn_at(&split_items(layout, area), &[[0., 0., 1., 1.]], area);
}

#[test]
fn a_split_of_two_keeps_both_where_they_were_drawn() {
    let area = [1600., 970.];
    let layout = dump(split(
        0,
        &[400., 1200.],
        vec![tabs("a", &["library"], 0), tabs("b", &["milkdrop"], 0)],
    ));

    assert_drawn_at(
        &split_items(layout, area),
        &[[0., 0., 0.25, 1.], [0.25, 0., 1., 1.]],
        area,
    );
}

#[test]
fn an_empty_group_drawn_at_no_size_becomes_no_item() {
    let area = [1600., 970.];
    let empty = tabs("empty", &[], 0);

    // The empty window's layout with one panel added below its empty group.
    let layout = dump(split(
        1,
        &[0., 970.],
        vec![
            empty.clone(),
            split(0, &[1600.], vec![tabs("a", &["milkdrop"], 0)]),
        ],
    ));
    let items = split_items(layout, area);
    assert_drawn_at(&items, &[[0., 0., 1., 1.]], area);

    let Content::Grid { dock } = &items[0].content else {
        panic!("a grid");
    };
    assert_eq!(
        dock["center"]["children"][0]["children"][0]["panel_name"],
        "milkdrop"
    );
    assert_eq!(items[0].id, "grid");

    let beside = dump(split(
        0,
        &[600., 0., 1000.],
        vec![
            tabs("a", &["library"], 0),
            empty,
            tabs("b", &["milkdrop"], 0),
        ],
    ));
    assert_drawn_at(
        &split_items(beside, area),
        &[[0., 0., 0.375, 1.], [0.375, 0., 1., 1.]],
        area,
    );
}

#[test]
fn each_group_keeps_its_tabs_active_tab_and_settings() {
    let layout = dump(split(
        0,
        &[1., 1.],
        vec![
            tabs("a", &["library", "queue", "lyrics"], 2),
            tabs("b", &["art"], 0),
        ],
    ));
    let items = split_items(layout, [800., 600.]);

    let Content::Grid { dock } = &items[0].content else {
        panic!("a grid");
    };
    assert!(grid::usable(dock).is_some(), "the grid's dump restores");
    assert_eq!(dock["center"]["info"]["stack"]["axis"], 1);

    let group = &dock["center"]["children"][0];
    assert_eq!(group["info"]["tabs"]["active_index"], 2);
    let names: Vec<&str> = group["children"]
        .as_array()
        .expect("tabs")
        .iter()
        .filter_map(|panel| panel["panel_name"].as_str())
        .collect();
    assert_eq!(names, ["library", "queue", "lyrics"]);

    let config = &group["children"][1]["info"]["panel"];
    assert_eq!(config["from"], "a");
    assert!(config.get("locked").is_none());

    let unlaid = dump(split(
        1,
        &[],
        vec![tabs("a", &["library"], 0), tabs("b", &["art"], 0)],
    ));
    assert!(close(edges(&unlaid)[1], [0., 0.5, 1., 1.]));
}

#[test]
fn a_canvas_dumps_no_children() {
    let state = wrap_layout(layout(), 1).center.children[0].children[0].clone();
    assert_eq!(state.panel_name, PANEL_NAME);
    assert!(state.children.is_empty());

    let round = state_of(&panel::config_from_info(&state.info));
    assert!(round.children.is_empty());
    assert_eq!(
        serde_json::to_value(&round.info).ok(),
        serde_json::to_value(&state.info).ok()
    );
}

#[test]
fn a_grid_item_with_a_stale_dump_is_kept_as_it_was() {
    let stale = [
        json!({ "version": 0, "center": layout()["center"].clone() }),
        json!({ "version": 1, "center": { "panel_name": "TabPanel", "children": [], "info": { "tabs": { "active_index": 0 } } } }),
        json!("not a dump"),
    ];

    for dock in stale {
        assert!(grid::usable(&dock).is_none(), "{dock}");

        let item =
            json!({ "id": "old", "name": "Kept", "content": { "kind": "grid", "dock": dock } });
        let mut state: CanvasState =
            serde_json::from_value(json!({ "items": [item.clone()] })).expect("parses");
        let bodies =
            canvas::build_bodies(&state.items, canvas::Depth::default(), &mut |_, dock, _| {
                grid::usable(dock).map(|_| ())
            });
        assert!(matches!(bodies[0], Body::Unknown));

        canvas::fold_dumps(&mut state.items, &bodies, &|_| Some(json!("fresh")));
        let saved = serde_json::to_value(&state.items[0]).expect("serializes");
        assert_eq!(saved["content"], item["content"]);
        assert_eq!(saved["name"], "Kept");
    }

    assert!(grid::usable(&layout()).is_some());
}

#[test]
fn an_empty_grid_dump_still_builds_a_grid() {
    let kept = json!({
        "version": 1,
        "center": {
            "panel_name": "StackPanel",
            "children": [{
                "panel_name": "TabPanel",
                "children": [],
                "info": { "tabs": { "active_index": 0 } },
            }],
            "info": { "stack": { "sizes": [480.0], "axis": 1 } },
        },
    });
    let bare = json!({
        "version": 1,
        "center": {
            "panel_name": "StackPanel",
            "children": [],
            "info": { "stack": { "sizes": [], "axis": 1 } },
        },
    });

    for dock in [kept, bare] {
        assert!(grid::usable(&dock).is_some(), "{dock}");

        let item = json!({ "id": "empty", "content": { "kind": "grid", "dock": dock } });
        let state: CanvasState =
            serde_json::from_value(json!({ "items": [item] })).expect("parses");
        let bodies =
            canvas::build_bodies(&state.items, canvas::Depth::default(), &mut |_, dock, _| {
                grid::usable(dock).map(|_| ())
            });
        assert!(matches!(bodies[0], Body::Grid(())), "{dock}");
    }
}

fn square(x: f32, y: f32, side: f32) -> [[f32; 2]; 4] {
    [[x, y], [x + side, y], [x + side, y + side], [x, y + side]]
}

fn shape(id: &str, groups: &[&str], corners: [[f32; 2]; 4], kind: ShapeKind) -> Shape {
    Shape {
        id: id.to_string(),
        groups: groups.iter().map(|g| g.to_string()).collect(),
        corners,
        label: SharedString::from(id.to_string()),
        kind,
        locked: false,
        hidden: false,
        pictures: None,
        anchor: rox_canvas::Anchor::Center,
        own: corners,
        pivot: [0.5, 0.5],
        clip: None,
    }
}

#[test]
fn whats_cut_off_a_filled_item_takes_no_press_and_no_marquee() {
    let mut cut = shape("cut", &[], square(-50., 0., 200.), ShapeKind::Flat);
    cut.cut_to([0., 0., 100., 200.]);

    assert!(cut.holds([50., 50.]));
    assert!(!cut.holds([-20., 50.]));
    assert!(!cut.holds([120., 50.]));

    assert!(cut.touches([90., 0., 130., 50.]));
    assert!(!cut.touches([110., 0., 130., 50.]));

    // An item filling a filled group is cut by both.
    cut.cut_to([40., 0., 300., 200.]);
    assert_eq!(cut.clip, Some([40., 0., 100., 200.]));
}

#[test]
fn a_groups_outline_goes_around_what_shows_of_a_filled_child() {
    let mut cut = shape("cut", &["g"], square(-50., -50., 200.), ShapeKind::Flat);
    cut.cut_to([0., 0., 100., 60.]);
    let beside = shape("beside", &["g"], square(120., 10., 20.), ShapeKind::Flat);

    assert_eq!(
        super::place::around(&[cut.clone(), beside]),
        Some([[0., 0.], [140., 0.], [140., 60.], [0., 60.]])
    );

    cut.cut_to([500., 500., 600., 600.]);
    assert_eq!(super::place::around(&[cut]), None);
}

#[test]
fn a_press_past_a_filled_items_parent_reaches_whats_behind() {
    let canvas = canvas_of(json!([
        picture("back", "toggle_playback"),
        picture("front", "next_track")
    ]));
    let mut front = shape("front", &[], square(0., 0., 200.), ShapeKind::Perspective);
    front.cut_to([0., 0., 100., 200.]);
    let shapes = [
        shape("back", &[], square(0., 0., 300.), ShapeKind::Perspective),
        front,
    ];

    assert_eq!(
        hit(&shapes, &canvas, [50., 50.]),
        command("front", "next_track")
    );
    assert_eq!(
        hit(&shapes, &canvas, [150., 50.]),
        command("back", "toggle_playback")
    );
}

fn picture(id: &str, action: &str) -> Value {
    json!({ "id": id, "action": action, "content": { "kind": "image", "asset": "a" } })
}

fn canvas_of(items: Value) -> CanvasState {
    serde_json::from_value(json!({ "items": items })).expect("a canvas parses")
}

fn command(id: &str, action: &str) -> Hit {
    Hit::Command {
        id: id.to_string(),
        action: action.to_string(),
    }
}

#[test]
fn a_click_goes_to_the_front_item() {
    let canvas = canvas_of(json!([
        picture("back", "stop_playback"),
        picture("front", "toggle_playback")
    ]));
    let shapes = [
        shape("back", &[], square(0., 0., 100.), ShapeKind::Perspective),
        shape("front", &[], square(50., 50., 100.), ShapeKind::Perspective),
    ];

    assert_eq!(
        hit(&shapes, &canvas, [75., 75.]),
        command("front", "toggle_playback")
    );
    assert_eq!(
        hit(&shapes, &canvas, [10., 10.]),
        command("back", "stop_playback")
    );
    assert_eq!(hit(&shapes, &canvas, [300., 300.]), Hit::Nothing);
}

#[test]
fn a_grid_stops_the_walk() {
    let canvas = canvas_of(json!([
        picture("back", "toggle_playback"),
        { "id": "grid", "action": "stop_playback", "content": { "kind": "grid", "dock": null } },
    ]));
    let shapes = [
        shape("back", &[], square(0., 0., 100.), ShapeKind::Perspective),
        shape("grid", &[], square(20., 20., 40.), ShapeKind::Grid),
    ];

    assert_eq!(hit(&shapes, &canvas, [30., 30.]), Hit::Grid);
    assert_eq!(
        hit(&shapes, &canvas, [90., 90.]),
        command("back", "toggle_playback")
    );
    assert!(!has_commands(&canvas_of(json!([
        { "id": "grid", "action": "stop_playback", "content": { "kind": "grid", "dock": null } },
    ]))));
}

#[test]
fn a_groups_command_covers_a_child_without_one() {
    let canvas = canvas_of(json!([{
        "id": "outer",
        "action": "next_track",
        "content": { "kind": "group", "items": [{
            "id": "inner",
            "content": { "kind": "group", "items": [picture("a", "")] },
        }] },
    }]));
    let shapes = [
        shape(
            "a",
            &["outer", "inner"],
            square(0., 0., 50.),
            ShapeKind::Perspective,
        ),
        shape("inner", &["outer"], square(0., 0., 50.), ShapeKind::Group),
        shape("outer", &[], square(0., 0., 50.), ShapeKind::Group),
    ];

    assert_eq!(
        hit(&shapes, &canvas, [10., 10.]),
        command("outer", "next_track")
    );
}

#[test]
fn a_childs_own_command_wins() {
    let canvas = canvas_of(json!([{
        "id": "group",
        "action": "next_track",
        "content": { "kind": "group", "items": [picture("a", "stop_playback"), picture("b", "")] },
    }]));
    let shapes = [
        shape("a", &["group"], square(0., 0., 50.), ShapeKind::Perspective),
        shape("b", &["group"], square(60., 0., 50.), ShapeKind::Flat),
        shape("group", &[], square(0., 0., 110.), ShapeKind::Group),
    ];

    assert_eq!(
        hit(&shapes, &canvas, [10., 10.]),
        command("a", "stop_playback")
    );
    assert_eq!(
        hit(&shapes, &canvas, [70., 10.]),
        command("group", "next_track")
    );

    assert_eq!(hit(&shapes, &canvas, [55., 80.]), Hit::Nothing);
}

#[test]
fn an_invisible_item_is_passed_through() {
    let mut canvas = canvas_of(json!([
        picture("back", "stop_playback"),
        picture("front", "toggle_playback")
    ]));
    if let Some(front) = canvas.find_mut("front") {
        front.visible = false;
    }
    let shapes = [
        shape("back", &[], square(0., 0., 100.), ShapeKind::Perspective),
        shape("front", &[], square(0., 0., 100.), ShapeKind::Perspective),
    ];

    assert_eq!(
        hit(&shapes, &canvas, [50., 50.]),
        command("back", "stop_playback")
    );
}

#[test]
fn an_item_hidden_by_its_case_is_passed_through() {
    let canvas = canvas_of(json!([
        picture("back", "stop_playback"),
        {
            "id": "group",
            "action": "next_track",
            "state": "player.mute",
            "cases": [{ "when": "unmuted", "visible": false }],
            "content": { "kind": "group", "items": [picture("child", "toggle_playback")] },
        },
    ]));
    let mut shapes = [
        shape("back", &[], square(0., 0., 100.), ShapeKind::Perspective),
        shape("child", &["group"], square(0., 0., 100.), ShapeKind::Flat),
        shape("group", &[], square(0., 0., 100.), ShapeKind::Group),
    ];

    assert_eq!(
        hit(&shapes, &canvas, [50., 50.]),
        command("child", "toggle_playback")
    );

    for shape in &mut shapes[1..] {
        shape.hidden = true;
    }
    assert_eq!(
        hit(&shapes, &canvas, [50., 50.]),
        command("back", "stop_playback")
    );
}

fn render_target(id: &str, action: &str) -> Value {
    json!({
        "id": id,
        "action": action,
        "content": { "kind": "target", "owner": "plugin:bars", "width": 64, "height": 64 },
    })
}

fn on_target(id: &str, at: [f32; 2]) -> Hit {
    Hit::Target {
        id: id.to_string(),
        at,
    }
}

#[test]
fn a_target_with_a_command_keeps_the_click() {
    let canvas = canvas_of(json!([
        render_target("plain", ""),
        render_target("commanded", "toggle_playback"),
        {
            "id": "group",
            "action": "next_track",
            "content": { "kind": "group", "items": [render_target("held", "")] },
        },
    ]));
    let shapes = [
        shape("plain", &[], square(0., 0., 100.), ShapeKind::Perspective),
        shape(
            "commanded",
            &[],
            square(200., 0., 100.),
            ShapeKind::Perspective,
        ),
        shape(
            "held",
            &["group"],
            square(400., 0., 100.),
            ShapeKind::Perspective,
        ),
        shape("group", &[], square(400., 0., 100.), ShapeKind::Group),
    ];

    assert_eq!(
        hit(&shapes, &canvas, [25., 75.]),
        on_target("plain", [0.25, 0.75])
    );
    assert_eq!(
        hit(&shapes, &canvas, [250., 50.]),
        command("commanded", "toggle_playback")
    );
    assert_eq!(
        hit(&shapes, &canvas, [450., 50.]),
        command("group", "next_track"),
        "a group's command covers the target inside it"
    );

    let tilted = [[0., 0.], [100., 20.], [100., 80.], [0., 100.]];
    let shapes = [shape("plain", &[], tilted, ShapeKind::Perspective)];
    let Hit::Target { at, .. } = hit(&shapes, &canvas, [1., 50.]) else {
        panic!("the target is under the point");
    };
    assert!(at[0] < 0.05 && (at[1] - 0.5).abs() < 0.01, "{at:?}");
}

#[test]
fn an_unknown_command_claims_no_click() {
    let canvas = canvas_of(json!([
        render_target("target", "not_a_command"),
        picture("picture", "not_a_command"),
        {
            "id": "group",
            "action": "not_a_command",
            "content": { "kind": "group", "items": [picture("inner", "next_track")] },
        },
    ]));
    let shapes = [
        shape("target", &[], square(0., 0., 100.), ShapeKind::Perspective),
        shape(
            "picture",
            &[],
            square(200., 0., 100.),
            ShapeKind::Perspective,
        ),
        shape(
            "inner",
            &["group"],
            square(400., 0., 100.),
            ShapeKind::Perspective,
        ),
        shape("group", &[], square(400., 0., 100.), ShapeKind::Group),
    ];

    assert_eq!(
        hit(&shapes, &canvas, [50., 50.]),
        on_target("target", [0.5, 0.5]),
        "the target gets the pointer"
    );
    assert_eq!(hit(&shapes, &canvas, [250., 50.]), Hit::Nothing);
    assert_eq!(
        hit(&shapes, &canvas, [450., 50.]),
        command("inner", "next_track"),
    );
    assert!(!has_commands(&canvas_of(json!([picture(
        "a",
        "not_a_command"
    )]))));

    assert!(!has_commands(&canvas_of(json!([picture(
        "a",
        "canvas_undo"
    )]))));
}

#[test]
fn a_target_behind_another_item_gets_no_pointer() {
    let canvas = canvas_of(json!([render_target("back", ""), picture("front", "")]));
    let shapes = [
        shape("back", &[], square(0., 0., 100.), ShapeKind::Perspective),
        shape("front", &[], square(50., 50., 100.), ShapeKind::Perspective),
    ];

    assert_eq!(hit(&shapes, &canvas, [75., 75.]), Hit::Nothing);
    assert_eq!(
        hit(&shapes, &canvas, [10., 20.]),
        on_target("back", [0.1, 0.2])
    );
    assert_eq!(hit(&shapes, &canvas, [300., 300.]), Hit::Nothing);

    let mut shapes = shapes;
    shapes[1].hidden = true;
    assert_eq!(
        hit(&shapes, &canvas, [75., 75.]),
        on_target("back", [0.75, 0.75])
    );
}

#[test]
fn the_config_reads_routes_and_chrome_beside_the_canvas() {
    let config: CanvasConfig = serde_json::from_value(json!({
        "title": "Stage",
        "camera": { "fov": 0, "parallax": 12 },
        "routes": [{ "signal": 3, "target": "grid.opacity" }],
        "items": [],
    }))
    .expect("parses");

    assert_eq!(config.chrome.title.as_deref(), Some("Stage"));
    assert_eq!(config.canvas.camera.parallax, 12.);
    assert_eq!(config.routes[0].target, "grid.opacity");

    let empty = serde_json::to_value(CanvasConfig::default()).expect("serializes");
    assert!(empty.get("routes").is_none());
}

#[test]
fn a_right_press_on_a_grid_opens_its_item_menu() {
    let grid = shape("grid1", &[], square(0., 0., 100.), ShapeKind::Grid);

    assert!(!menus::passes_to_panel(MouseButton::Right, Some(&grid)));
    assert_eq!(
        menus::right_press(Some(&grid), &[]),
        menus::RightPress::Item("grid1".into())
    );
}

#[test]
fn a_left_press_in_a_grid_still_works_its_panel() {
    let grid = shape("grid1", &[], square(0., 0., 100.), ShapeKind::Grid);
    let image = shape("image1", &[], square(0., 0., 100.), ShapeKind::Flat);

    assert!(menus::passes_to_panel(MouseButton::Left, Some(&grid)));
    assert!(!menus::passes_to_panel(MouseButton::Left, Some(&image)));
    assert!(!menus::passes_to_panel(MouseButton::Left, None));
}

#[test]
fn a_right_press_picks_what_a_left_press_would() {
    let child = shape("child", &["outer"], square(0., 0., 100.), ShapeKind::Flat);

    assert_eq!(
        menus::right_press(Some(&child), &[]),
        menus::RightPress::Item("outer".into())
    );
    assert_eq!(
        menus::right_press(Some(&child), &["child".into()]),
        menus::RightPress::Item("child".into())
    );
    assert_eq!(menus::right_press(None, &[]), menus::RightPress::Stage);
}

#[test]
fn only_an_empty_unlocked_grid_or_group_shows_a_plus() {
    let mut locked = shape("locked", &[], square(0., 0., 100.), ShapeKind::Grid);
    locked.locked = true;
    let shapes = [
        shape("empty-grid", &[], square(0., 0., 100.), ShapeKind::Grid),
        shape("full-grid", &[], square(200., 0., 100.), ShapeKind::Grid),
        shape("empty-group", &[], square(0., 200., 100.), ShapeKind::Group),
        shape("image", &[], square(200., 200., 100.), ShapeKind::Flat),
        locked,
    ];

    let spots = menus::plus_spots(&shapes, |shape| shape.id != "full-grid");
    let ids: Vec<_> = spots.iter().map(|(id, _, _)| id.as_str()).collect();
    assert_eq!(ids, ["empty-grid", "empty-group"]);
    assert_eq!(spots[0].2, [50., 50.]);
    assert!(spots[1].1 == ShapeKind::Group);
}

#[test]
fn a_strip_with_no_room_above_stays_under_the_hosts_buttons() {
    assert_eq!(strip_top(100., 0.), 100. - STRIP_H);
    assert_eq!(strip_top(0., 0.), 0.);
    assert_eq!(strip_top(0., 32.), 32.);
    assert_eq!(strip_top(STRIP_H + 4., 32.), 32.);
    assert_eq!(strip_top(STRIP_H + 40., 32.), 40.);
}

#[test]
fn a_blank_text_shows_its_pattern_faintly_in_design_mode() {
    use crate::canvas::text::in_design;

    assert_eq!(
        in_design(String::new(), "%title%", true),
        ("%title%".to_string(), true)
    );
    assert_eq!(
        in_design(String::new(), "%title%", false),
        (String::new(), false)
    );
    assert_eq!(
        in_design("Song".into(), "%title%", true),
        ("Song".to_string(), false)
    );
    assert_eq!(in_design(String::new(), "", true), (String::new(), false));
}

// ── Escape mid-drag ──

const VIEW: Viewport = Viewport {
    width: 1920.,
    height: 1080.,
};

fn held(
    canvas: &CanvasState,
    id: &str,
    flat: bool,
    from: [f32; 2],
    kind: impl FnOnce([[f32; 2]; 4]) -> GestureKind,
) -> Gesture {
    let item = canvas.find(id).cloned().expect("the item is on the canvas");
    let parent = edit::parent_frame(canvas, id, VIEW).expect("its parent has a frame");
    let corners = project(
        &item,
        &parent,
        &canvas.camera,
        VIEW,
        None,
        flat,
        &Live::default(),
    )
    .expect("it projects")
    .corners;
    let (origin, extent) = canvas::bbox(&corners);

    Gesture {
        id: id.to_string(),
        before: canvas.clone(),
        item,
        parent,
        camera: canvas.camera,
        viewport: VIEW,
        from,
        start_box: [
            origin[0],
            origin[1],
            origin[0] + extent[0],
            origin[1] + extent[1],
        ],
        flat,
        kind: kind(corners),
        riders: Vec::new(),
        stack: None,
        moving: false,
    }
}

/// Drags to `to` and checks the drag changed the canvas, then presses Escape. The canvas is
/// back as it was, and the release finds no drag to record and no selection to make.
fn escape_mid_drag(mut canvas: CanvasState, gesture: Gesture, to: [f32; 2]) -> CanvasState {
    let before = canvas.clone();
    let mut gesture = Some(gesture);
    let mut pending = Some(("held".to_string(), [0., 0.]));

    let moved = gesture.as_mut().expect("held").drag(
        &mut canvas,
        &states::View::default(),
        to,
        Modifiers::default(),
    );
    assert!(moved);
    assert_ne!(canvas, before, "the drag changed the canvas");
    let dragged = canvas.clone();

    assert!(cancel_drag(&mut gesture, &mut pending, &mut canvas));
    assert_eq!(canvas, before);
    assert!(gesture.is_none(), "a release records nothing");
    assert!(pending.is_none(), "a release selects nothing");

    dragged
}

#[test]
fn escape_mid_resize_puts_the_size_back() {
    let canvas = canvas_of(json!([{
        "id": "grid",
        "place": { "anchor": "top_left", "position": [100.0, 80.0, 0.0],
                   "size": [{ "units": 400.0 }, { "units": 300.0 }] },
        "content": { "kind": "grid", "dock": null },
    }]));
    let gesture = held(&canvas, "grid", true, [0., 0.], |_| GestureKind::Resize {
        edges: Edges {
            right: true,
            bottom: true,
            ..Edges::default()
        },
        floor: [MIN_BOX, MIN_BOX],
    });

    let dragged = escape_mid_drag(canvas, gesture, [60., 40.]);
    let grid = dragged.find("grid").expect("still there");
    assert_ne!(
        grid.place.size[0],
        Length::Units(400.),
        "the drag resized it"
    );
}

#[test]
fn escape_mid_anchor_move_puts_the_anchor_back() {
    let canvas = canvas_of(json!([{
        "id": "grid",
        "place": { "anchor": "top_left", "position": [100.0, 80.0, 0.0],
                   "size": [{ "units": 400.0 }, { "units": 300.0 }] },
        "content": { "kind": "grid", "dock": null },
    }]));
    let mut corners = [[0.; 2]; 4];
    let gesture = held(&canvas, "grid", true, [0., 0.], |own| {
        corners = own;
        GestureKind::Anchor(own)
    });

    let dragged = escape_mid_drag(canvas, gesture, corners[2]);
    let grid = dragged.find("grid").expect("still there");
    assert_eq!(grid.place.anchor, Anchor::BottomRight, "the drag moved it");
}

#[test]
fn escape_mid_pivot_move_puts_the_pivot_back() {
    let canvas = canvas_of(json!([{
        "id": "cover",
        "place": { "anchor": "center", "size": [{ "units": 300.0 }, { "units": 300.0 }],
                   "rotation": [0.0, 0.0, 20.0] },
        "content": { "kind": "image", "asset": "a" },
    }]));
    let mut corners = [[0.; 2]; 4];
    let gesture = held(&canvas, "cover", false, [0., 0.], |own| {
        corners = own;
        GestureKind::Pivot(own)
    });

    let dragged = escape_mid_drag(canvas, gesture, corners[0]);
    let cover = dragged.find("cover").expect("still there");
    assert_ne!(cover.place.pivot(), [0.5, 0.5], "the drag moved it");
}

#[test]
fn escape_mid_turn_puts_the_rotation_back() {
    let canvas = canvas_of(json!([{
        "id": "cover",
        "place": { "anchor": "center", "size": [{ "units": 300.0 }, { "units": 300.0 }] },
        "content": { "kind": "image", "asset": "a" },
    }]));
    let gesture = held(&canvas, "cover", false, [0., 0.], |_| GestureKind::Turn {
        axis: 1,
        center: [960., 540.],
        radius: 150.,
    });

    escape_mid_drag(canvas, gesture, [-80., 0.]);
}

#[test]
fn escape_mid_move_puts_the_set_back() {
    let canvas = canvas_of(json!([
        { "id": "a", "place": { "anchor": "top_left", "position": [100.0, 80.0, 0.0],
                                "size": [{ "units": 200.0 }, { "units": 100.0 }] },
          "content": { "kind": "grid", "dock": null } },
        { "id": "b", "place": { "anchor": "top_left", "position": [{ "stage": 0.5 }, 300.0, 0.0],
                                "size": [{ "units": 200.0 }, { "units": 100.0 }] },
          "content": { "kind": "grid", "dock": null } },
    ]));
    let mut gesture = held(&canvas, "a", true, [0., 0.], |_| {
        GestureKind::Move([Vec::new(), Vec::new()])
    });
    gesture.riders = vec![set::Rider {
        id: "b".into(),
        item: canvas.find("b").cloned().expect("b is there"),
        flat: true,
    }];

    let dragged = escape_mid_drag(canvas.clone(), gesture, [120., 90.]);
    for id in ["a", "b"] {
        assert_ne!(
            dragged.find(id).map(|item| item.place.position),
            canvas.find(id).map(|item| item.place.position),
            "{id} rode the drag"
        );
    }
}

#[test]
fn escape_mid_stack_drag_puts_the_order_back() {
    let canvas = canvas_of(json!([{
        "id": "deck",
        "place": { "anchor": "top_left", "size": [{ "units": 400.0 }, { "units": 900.0 }] },
        "stack": { "axis": "y", "gap": 10 },
        "content": { "kind": "group", "items": [
            { "id": "first", "place": { "size": [{ "units": 400.0 }, { "units": 100.0 }] },
              "content": { "kind": "grid", "dock": null } },
            { "id": "second", "place": { "size": [{ "units": 400.0 }, { "units": 100.0 }] },
              "content": { "kind": "grid", "dock": null } },
        ] },
    }]));
    let mut gesture = held(&canvas, "first", true, [0., 0.], |_| {
        GestureKind::Move([Vec::new(), Vec::new()])
    });
    gesture.stack = edit::StackDrag::at(&canvas, "first", VIEW, true);
    assert!(gesture.stack.is_some(), "a drag inside a stack");

    let dragged = escape_mid_drag(canvas, gesture, [0., 200.]);
    let order = |canvas: &CanvasState| match &canvas.find("deck").expect("deck").content {
        Content::Group { items } => items.iter().map(|item| item.id.clone()).collect::<Vec<_>>(),
        _ => Vec::new(),
    };
    assert_eq!(order(&dragged), ["second", "first"], "the drag reordered");
}

#[test]
fn escape_with_nothing_held_still_steps_out() {
    let mut canvas = canvas_of(json!([{
        "id": "deck",
        "content": { "kind": "group", "items": [
            { "id": "cover", "content": { "kind": "image", "asset": "a" } },
        ] },
    }]));
    let before = canvas.clone();
    let mut pending = None;

    assert!(!cancel_drag(&mut None, &mut pending, &mut canvas));
    assert_eq!(canvas, before);

    let mut selected = Selection::default();
    selected.set(Some("cover".into()));
    assert_eq!(
        stepped_out(&selected, &canvas.items).as_deref(),
        Some("deck")
    );

    selected.set(Some("deck".into()));
    assert_eq!(stepped_out(&selected, &canvas.items), None);

    selected.set(Some("cover".into()));
    selected.toggle("deck", true);
    assert!(selected.several());
    assert_eq!(stepped_out(&selected, &canvas.items), None);
}
