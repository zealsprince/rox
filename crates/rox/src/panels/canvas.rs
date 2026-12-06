use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, AnyView, AnyWindowHandle, App, Axis, Bounds, Context, CursorStyle, DismissEvent,
    Div, Entity, EntityId, EventEmitter, ExternalPaths, FocusHandle, Focusable, HitboxBehavior,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, NavigationDirection, PathBuilder,
    PathPromptOptions, Pixels, Point, Rgba, ScrollDelta, ScrollWheelEvent, SharedString, Size,
    StyleRefinement, Subscription, WeakEntity, Window, actions, anchored, canvas, deferred, div,
    point, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Sizable as _};
use rox_canvas::{
    Anchor, Camera, CanvasItem, CanvasState, Content, Frame, Hit as HitTest, ImageFit, Length,
    Live, Place, Position, Viewport, child_frame, inside, paint_order, project, unit_point,
};
use rox_core::settings::AssetKind;
use rox_core::settings::assets;
use rox_dock::{
    DockArea, DockAreaState, Panel, PanelEvent, PanelInfo, PanelState, PanelView, StackPanel,
    TabPanel,
};
use rox_viz::signal::{Route, SignalHub};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::canvas::edit::{self, Edges, History};
use crate::canvas::fades::Fades;
use crate::canvas::grid::{self, Grid};
use crate::canvas::image::{self, Images};
use crate::canvas::overlay::Inspector;
use crate::canvas::pace::{self, Pace};
use crate::canvas::routes::{self, Snapshot};
use crate::canvas::selection::Selection;
use crate::canvas::shader::{self as shader_item, Shaders};
use crate::canvas::states::{self, Cases};
use crate::canvas::target::{self, Pointer, Status as TargetStatus, Targets};
use crate::canvas::text::{self, Values};
use crate::canvas::texture::{self, TextureView};
use crate::canvas::{self, Body, Placing};
use crate::enable_card::EnableCard;
use crate::keymap;
use crate::objects;
use crate::panels::controls;
use crate::workspace::{LAYOUT_VERSION, Workspace};
use rox_core::settings;
use rox_design::assets::icons;
use rox_design::palette;
use rox_panel_api::buttons;
use rox_panel_api::marks::MarkCache;
use rox_panel_api::panel::{self, AppState, PanelChrome, PanelSettings, Tone, ValueEdit};
use rox_panel_api::panel_settings;
use rox_panel_api::signal_ui::{RouteHost, SignalHost, SignalUi};
use rox_panel_api::toast::Toast;
use rox_panel_api::windows::WorkspaceWindows;
use rox_services::catalog::LibraryEvent;
use rox_services::player::EqChanged;

mod set;

pub const PANEL_NAME: &str = "canvas";

pub use rox_panel_api::actions::{Redo, Undo};

actions!(
    canvas,
    [
        DeleteItem,
        GroupItem,
        UngroupItem,
        NudgeLeft,
        NudgeRight,
        NudgeUp,
        NudgeDown,
        NudgeLeftFar,
        NudgeRightFar,
        NudgeUpFar,
        NudgeDownFar,
        StepOut,
        SelectAllItems,
    ]
);

pub const KEY_CONTEXT: &str = "Canvas";

pub const SELECTED_CONTEXT: &str = "CanvasSelected";

const STRIP_H: f32 = 18.;

const HANDLE: f32 = 8.;

const GRIP_REACH: f32 = 7.;

const SAME_SPOT: f32 = 4.;

const MIN_BOX: f32 = 16.;

const EDGE_REACH: f32 = 28.;
const EDGE_BAND: f32 = 120.;

thread_local! {
    static ACTIVE: Cell<Option<EntityId>> = const { Cell::new(None) };
}

#[derive(Clone)]
pub(crate) struct Shape {
    pub id: String,
    pub groups: Vec<String>,
    pub corners: [[f32; 2]; 4],
    pub label: SharedString,
    pub kind: ShapeKind,
    pub locked: bool,
    pub hidden: bool,
    pub pictures: Option<Vec<image::Picture>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShapeKind {
    Grid,
    Flat,
    Perspective,
    Group,
}

impl Shape {
    fn flat(&self) -> bool {
        matches!(self.kind, ShapeKind::Grid | ShapeKind::Flat)
    }

    fn turns(&self) -> bool {
        matches!(self.kind, ShapeKind::Perspective | ShapeKind::Group) && !self.locked
    }

    fn edges(&self) -> [f32; 4] {
        let (origin, extent) = canvas::bbox(&self.corners);
        [
            origin[0],
            origin[1],
            origin[0] + extent[0],
            origin[1] + extent[1],
        ]
    }

    fn center(&self) -> [f32; 2] {
        let c = &self.corners;
        [
            (c[0][0] + c[1][0] + c[2][0] + c[3][0]) / 4.,
            (c[0][1] + c[1][1] + c[2][1] + c[3][1]) / 4.,
        ]
    }

    fn chain(&self) -> Vec<String> {
        let mut chain = self.groups.clone();
        chain.push(self.id.clone());
        chain
    }
}

struct Gesture {
    id: String,
    before: CanvasState,
    item: CanvasItem,
    parent: Frame,
    camera: Camera,
    viewport: Viewport,
    from: [f32; 2],
    start_box: [f32; 4],
    flat: bool,
    kind: GestureKind,
    riders: Vec<set::Rider>,
    stack: Option<edit::StackDrag>,
    moving: bool,
}

enum GestureKind {
    Move([Vec<f32>; 2]),
    Resize {
        edges: Edges,
        floor: [f32; 2],
    },
    Turn {
        axis: usize,
        center: [f32; 2],
        radius: f32,
    },
}

#[derive(Clone)]
pub(crate) enum NewItem {
    Grid,
    Group,
    Image(String),
    Shader,
    Text,
    Target(String),
}

/// `shader` and `owner` are the dump walkers' keys everywhere: nothing else here may use them.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CanvasConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    #[serde(flatten)]
    pub canvas: CanvasState,

    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub routes: Vec<Route>,
}

pub(crate) fn is_active(id: EntityId) -> bool {
    ACTIVE.get() == Some(id)
}

pub(crate) fn selected_empty_grid(ws: &Workspace, cx: &App) -> Option<Entity<TabPanel>> {
    let active = ACTIVE.get()?;
    objects::canvases(ws, cx)
        .into_iter()
        .find(|canvas| canvas.entity_id() == active)?
        .read(cx)
        .selected_empty_group(cx)
}

fn unlock(node: &mut Value) {
    if node.get("panel_name").is_some() {
        if let Some(config) = node
            .pointer_mut("/info/panel")
            .and_then(Value::as_object_mut)
        {
            config.remove("locked");
        }
        if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
            children.iter_mut().for_each(unlock);
        }
        return;
    }

    match node {
        Value::Object(map) => map.values_mut().for_each(unlock),
        Value::Array(list) => list.iter_mut().for_each(unlock),
        _ => {}
    }
}

pub(crate) fn state_of(config: &CanvasConfig) -> PanelState {
    PanelState {
        panel_name: PANEL_NAME.to_string(),
        children: Vec::new(),
        info: PanelInfo::panel(serde_json::to_value(config).unwrap_or(Value::Null)),
    }
}

pub(crate) const WRAPPED_GRID: &str = "grid";

pub(crate) fn wrap_layout(mut dump: Value, version: usize) -> DockAreaState {
    unlock(&mut dump);

    let grid = CanvasItem {
        id: WRAPPED_GRID.to_string(),
        place: Place {
            anchor: Anchor::Center,
            size: [Length::Stage(1.), Length::Stage(1.)],
            ..Place::default()
        },
        content: Content::Grid { dock: dump },
        ..CanvasItem::default()
    };
    let config = CanvasConfig {
        canvas: CanvasState {
            items: vec![grid],
            ..CanvasState::default()
        },
        ..CanvasConfig::default()
    };

    full_window(&config, version)
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GroupBox {
    pub(crate) edges: [f32; 4],
    pub(crate) node: Value,
}

pub(crate) fn group_boxes(dump: &Value) -> Vec<GroupBox> {
    let mut out = Vec::new();
    if let Some(center) = dump.get("center") {
        boxes_in(center, [0., 0., 1., 1.], &mut out);
    }
    out
}

fn boxes_in(node: &Value, edges: [f32; 4], out: &mut Vec<GroupBox>) {
    let stack = node.pointer("/info/stack");
    let children = node.get("children").and_then(Value::as_array);
    let (Some(stack), Some(children)) = (stack, children) else {
        // The dock draws a group with nothing in it at no size, and an item of no size has
        // nothing to show or fill.
        if edges[2] - edges[0] <= 0. || edges[3] - edges[1] <= 0. {
            return;
        }

        out.push(GroupBox {
            edges,
            node: node.clone(),
        });
        return;
    };

    let across = stack.get("axis").and_then(Value::as_u64) == Some(0);
    let sizes: Vec<f32> = stack
        .get("sizes")
        .and_then(Value::as_array)
        .map(|sizes| {
            sizes
                .iter()
                .map(|size| size.as_f64().unwrap_or(0.).max(0.) as f32)
                .collect()
        })
        .unwrap_or_default();

    let total: f32 = sizes.iter().sum();
    let shares: Vec<f32> = match sizes.len() == children.len() && total > 0. {
        true => sizes.iter().map(|size| size / total).collect(),
        false => vec![1. / children.len().max(1) as f32; children.len()],
    };

    let (start, end) = match across {
        true => (edges[0], edges[2]),
        false => (edges[1], edges[3]),
    };
    let mut at = start;
    for (i, (child, share)) in children.iter().zip(&shares).enumerate() {
        let next = match i + 1 == children.len() {
            true => end,
            false => at + (end - start) * share,
        };
        let child_edges = match across {
            true => [at, edges[1], next, edges[3]],
            false => [edges[0], at, edges[2], next],
        };
        boxes_in(child, child_edges, out);
        at = next;
    }
}

pub(crate) fn split_layout(mut dump: Value, area: [f32; 2], version: usize) -> DockAreaState {
    unlock(&mut dump);

    let mut canvas = CanvasState {
        stage: rox_canvas::Stage {
            width: area[0].round().max(1.),
            height: area[1].round().max(1.),
            ..rox_canvas::Stage::default()
        },
        ..CanvasState::default()
    };

    for group in group_boxes(&dump) {
        let [left, top, right, bottom] = group.edges;

        let root = PanelState {
            panel_name: "StackPanel".to_string(),
            children: Vec::new(),
            info: PanelInfo::stack(Vec::new(), Axis::Vertical),
        };
        let mut root = serde_json::to_value(root).unwrap_or(Value::Null);
        root["children"] = Value::Array(vec![group.node]);

        let item = CanvasItem {
            id: canvas.fresh_id(WRAPPED_GRID),
            place: Place {
                anchor: Anchor::TopLeft,
                position: Position {
                    xy: [Length::Stage(left), Length::Stage(top)],
                    z: 0.,
                },
                size: [
                    Length::Stage((right - left).max(0.)),
                    Length::Stage((bottom - top).max(0.)),
                ],
                ..Place::default()
            },
            content: Content::Grid {
                dock: serde_json::json!({ "version": version, "center": root }),
            },
            ..CanvasItem::default()
        };
        canvas.items.push(item);
    }

    let config = CanvasConfig {
        canvas,
        ..CanvasConfig::default()
    };
    full_window(&config, version)
}

fn full_window(config: &CanvasConfig, version: usize) -> DockAreaState {
    let tabs = PanelState {
        panel_name: "TabPanel".to_string(),
        children: vec![state_of(config)],
        info: PanelInfo::tabs(0),
    };
    let root = PanelState {
        panel_name: "StackPanel".to_string(),
        children: vec![tabs],
        info: PanelInfo::stack(Vec::new(), Axis::Vertical),
    };

    DockAreaState {
        version: Some(version),
        center: root,
        ..DockAreaState::default()
    }
}

pub struct CanvasPanel {
    state: AppState,
    workspace: WeakEntity<Workspace>,
    pub(crate) config: CanvasConfig,
    bodies: Vec<Body<Grid>>,
    spare: HashMap<String, Grid>,
    depth: canvas::Depth,
    images: Images,
    pub(crate) shaders: Shaders,
    textures: HashMap<String, Entity<TextureView>>,
    targets: Targets,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    watched: Rc<Cell<Bounds<Pixels>>>,
    view_box: Rc<Cell<Option<Bounds<Pixels>>>>,
    inset: Rc<Cell<Option<Inset>>>,
    settle: Rc<Cell<u8>>,
    pointer: Rc<Cell<Option<Point<Pixels>>>>,
    near_edge: Rc<Cell<bool>>,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    pub(crate) selected: Selection,
    marquee: Option<set::Marquee>,
    pending: Option<(String, [f32; 2])>,
    history: History<Snapshot>,
    seen_routes: Vec<Route>,
    motion: routes::Motion,
    pace: Pace,
    signal_ui: SignalUi,
    gesture: Option<Gesture>,
    last_press: Option<([f32; 2], Vec<String>)>,
    shapes: Vec<Shape>,
    design: bool,
    window: Option<AnyWindowHandle>,
    pub(crate) inspector: Inspector,
    menu: Option<(Point<Pixels>, Entity<PopupMenu>, Subscription)>,
    text_values: Option<Rc<Values>>,
    pressed: Option<String>,
    pointing: Rc<Cell<bool>>,
    hovered: Option<String>,
    looks: canvas::looks::Looks,
    fades: Fades,
    rooms: Fades,
    pub(crate) object_dialog: Option<objects::Dialog>,
    marks: MarkCache,
    cases: Cases,
    shape: Option<states::Shape>,
    _player: Subscription,
    _player_view: Subscription,
    _cover: Subscription,
    _library: Subscription,
    _states: [Subscription; 6],
}

impl CanvasPanel {
    pub fn restore(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: CanvasConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let player = rox_services::player::observe_clock(
            &state.player,
            cx,
            |this: &mut Self, player, cx| {
                let player = player.read(cx);
                let running = routes::playback_running(player.is_playing(), player.queue_ended());
                if routes::running(&this.config.routes) && this.motion.wants(running) {
                    cx.notify();
                }
            },
        );

        let mut last = state.player.read(cx).view();
        let player_view = cx.observe(&state.player, move |this: &mut Self, player, cx| {
            let now = player.read(cx).view();
            if now == last {
                return;
            }

            last = now;
            this.text_values = None;
            if text::holds_text(&this.config.canvas) {
                cx.notify();
            }
        });

        let mut was_running = None;
        let cover = cx.observe(&state.player, move |this: &mut Self, player, cx| {
            if !target::holds_targets(&this.config.canvas) {
                return;
            }

            if let Some(ask) = this.playing_cover(cx) {
                this.targets.follow_cover(ask);
            }
            if let Some(tempo) = target::playing_tempo(&this.state, cx) {
                this.targets.follow_tempo(tempo);
            }

            let player = player.read(cx);
            let running = routes::playback_running(player.is_playing(), player.queue_ended());
            if was_running.replace(running) != Some(running)
                && target::holds_resting(&this.config.canvas)
            {
                cx.notify();
            }
        });

        let library = cx.subscribe(
            &state.library,
            |this: &mut Self, library, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Updated) {
                    this.text_values = None;
                    let canvas = &this.config.canvas;
                    if text::holds_text(canvas) || states::needs_values(canvas) {
                        cx.notify();
                    }
                }

                if states::needs_marks(&this.config.canvas)
                    && this.marks.apply(event, library.read(cx))
                {
                    cx.notify();
                }
            },
        );

        let followed = [
            cx.observe_in(&state.player, window, |this: &mut Self, _, window, cx| {
                this.recheck_states(window, cx)
            }),
            cx.observe_in(
                &state.scrobbler,
                window,
                |this: &mut Self, _, window, cx| this.recheck_states(window, cx),
            ),
            cx.observe_in(&state.discord, window, |this: &mut Self, _, window, cx| {
                this.recheck_states(window, cx)
            }),
            cx.observe_global_in::<EqChanged>(window, |this: &mut Self, window, cx| {
                this.recheck_states(window, cx)
            }),
            cx.observe_in(&state.library, window, |this: &mut Self, _, window, cx| {
                this.recheck_states(window, cx)
            }),
            cx.observe_in(&state.now_art, window, |this: &mut Self, _, window, cx| {
                this.recheck_states(window, cx)
            }),
        ];

        let seen_routes = config.routes.clone();
        let mut this = CanvasPanel {
            state,
            workspace,
            config,
            bodies: Vec::new(),
            spare: HashMap::new(),
            depth: canvas::depth_here(),
            images: Images::default(),
            shaders: Shaders::default(),
            textures: HashMap::new(),
            targets: Targets::default(),
            bounds: Rc::default(),
            watched: Rc::default(),
            view_box: Rc::default(),
            inset: Rc::default(),
            settle: Rc::default(),
            pointer: Rc::default(),
            near_edge: Rc::default(),
            focus: cx.focus_handle(),
            tab_panel: None,
            selected: Selection::default(),
            marquee: None,
            pending: None,
            history: History::default(),
            seen_routes,
            motion: routes::Motion::default(),
            pace: Pace::default(),
            signal_ui: SignalUi::default(),
            gesture: None,
            last_press: None,
            shapes: Vec::new(),
            design: settings::design_mode(),
            window: None,
            inspector: Inspector::default(),
            menu: None,
            text_values: None,
            pressed: None,
            pointing: Rc::default(),
            hovered: None,
            looks: canvas::looks::Looks::default(),
            fades: Fades::default(),
            rooms: Fades::default(),
            object_dialog: None,
            marks: MarkCache::default(),
            cases: Cases::new(),
            shape: None,
            _player: player,
            _player_view: player_view,
            _cover: cover,
            _library: library,
            _states: followed,
        };
        this.build(HashMap::new(), window, cx);
        this
    }

    pub fn grids(&self) -> Vec<Entity<DockArea>> {
        let mut out = Vec::new();
        canvas::each_grid(&self.config.canvas.items, &self.bodies, &mut |_, grid| {
            out.push(grid.area.clone())
        });
        out
    }

    fn panels_on(&self, cx: &App) -> Vec<EntityId> {
        fn walk(node: &Arc<dyn PanelView>, cx: &App, out: &mut Vec<EntityId>) {
            let view = node.view();
            if let Ok(stack) = view.clone().downcast::<StackPanel>() {
                for child in stack.read(cx).panels() {
                    walk(child, cx, out);
                }
                return;
            }
            if let Ok(tabs) = view.downcast::<TabPanel>() {
                for child in tabs.read(cx).panels() {
                    walk(child, cx, out);
                }
                return;
            }

            out.push(node.panel_id(cx));
            for child in crate::composite::hosted_children(node, cx)
                .into_iter()
                .flatten()
                .flatten()
            {
                walk(&child, cx, out);
            }
        }

        let mut out = Vec::new();
        for area in self.grids() {
            walk(&area.read(cx).items().view(), cx, &mut out);
        }
        out
    }

    pub(crate) fn grid_names(&self) -> Vec<String> {
        let mut out = Vec::new();
        canvas::each_grid(&self.config.canvas.items, &self.bodies, &mut |item, _| {
            out.push(if item.name.is_empty() {
                item.id.clone()
            } else {
                item.name.clone()
            })
        });
        out
    }

    pub(crate) fn change(
        &mut self,
        edit: impl FnOnce(&mut CanvasState),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_keyed(None, edit, window, cx);
    }

    pub(crate) fn change_keyed(
        &mut self,
        key: Option<&str>,
        edit: impl FnOnce(&mut CanvasState),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_with_routes(key, |canvas, _| edit(canvas), window, cx);
    }

    pub(crate) fn change_routed(
        &mut self,
        edit: impl FnOnce(&mut CanvasState, &mut Vec<Route>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_with_routes(None, edit, window, cx);
    }

    fn change_with_routes(
        &mut self,
        key: Option<&str>,
        edit: impl FnOnce(&mut CanvasState, &mut Vec<Route>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config = self.saved(cx);
        let before = self.snapshot();

        let view = self.edit_view(cx);
        let mut routes = std::mem::take(&mut self.config.routes);
        self.rebuild_with(
            |canvas| states::edit_drawn(canvas, &view, |canvas| edit(canvas, &mut routes)),
            window,
            cx,
        );
        self.config.routes = routes;
        routes::prune(&mut self.config.routes, &self.config.canvas);
        self.seen_routes = self.config.routes.clone();

        self.history
            .record(before, self.snapshot(), key, Instant::now());
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            canvas: self.config.canvas.clone(),
            routes: self.config.routes.clone(),
        }
    }

    fn restore_snapshot(&mut self, to: Snapshot, window: &mut Window, cx: &mut Context<Self>) {
        self.config.routes = to.routes;
        self.seen_routes = self.config.routes.clone();
        self.rebuild_with(move |canvas| *canvas = to.canvas, window, cx);
    }

    fn absorb_route_edits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if routes::same(&self.config.routes, &self.seen_routes) {
            return;
        }

        self.config = self.saved(cx);
        let before = Snapshot {
            canvas: self.config.canvas.clone(),
            routes: std::mem::take(&mut self.seen_routes),
        };

        routes::sway_new(&before.routes, &self.config.routes, &mut self.config.canvas);
        self.seen_routes = self.config.routes.clone();
        self.inspector.reweigh();
        self.history
            .record(before, self.snapshot(), Some("routes"), Instant::now());

        cx.defer_in(window, |this, window, cx| this.save_soon(window, cx));
    }

    pub(crate) fn change_later(
        &mut self,
        key: &'static str,
        edit: impl FnOnce(&mut CanvasState) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(handle) = self.window else {
            return;
        };

        let me = cx.entity().downgrade();
        let app: &mut App = cx;
        app.defer(move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    me.update(cx, |this, cx| {
                        this.change_keyed(Some(key), edit, window, cx);
                    })
                    .ok();
                })
                .ok();
        });
    }

    pub(crate) fn refocus_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(window, |this, window, cx| {
            window.focus(&this.focus);
            cx.notify();
        });
    }

    fn rebuild_with(
        &mut self,
        edit: impl FnOnce(&mut CanvasState),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut keep = std::mem::take(&mut self.spare);
        canvas::take_grids(
            &self.config.canvas.items,
            std::mem::take(&mut self.bodies),
            &mut keep,
        );

        edit(&mut self.config.canvas);
        self.build(keep, window, cx);
        self.inspector.reweigh();

        let canvas = &self.config.canvas;
        self.selected.retain(|id| canvas.find(id).is_some());

        self.save_soon(window, cx);
        cx.notify();
    }

    pub(crate) fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.gesture = None;
        self.config = self.saved(cx);

        if let Some(state) = self.history.undo() {
            self.restore_snapshot(state, window, cx);
        }
    }

    pub(crate) fn redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.gesture = None;
        self.config = self.saved(cx);

        if let Some(state) = self.history.redo() {
            self.restore_snapshot(state, window, cx);
        }
    }

    pub(crate) fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub(crate) fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub(crate) fn images_mut(&mut self) -> &mut Images {
        &mut self.images
    }

    pub(crate) fn images(&self) -> &Images {
        &self.images
    }

    pub(crate) fn drawn_asset<'a>(&self, item: &'a CanvasItem) -> Option<&'a str> {
        let Content::Image { asset, .. } = &item.content else {
            return None;
        };

        let preview = self
            .inspector
            .preview()
            .filter(|(id, _)| *id == item.id)
            .map(|(_, case)| case);
        Some(
            states::resolve(item, &self.cases, preview)
                .asset
                .unwrap_or(asset),
        )
    }

    pub(crate) fn target_status(&self, item: &CanvasItem) -> Option<TargetStatus> {
        self.targets.status(item)
    }

    pub(crate) fn target_drawn(&self, id: &str) -> Option<[u32; 2]> {
        self.targets.drawn(id)
    }

    pub(crate) fn start_target_again(&mut self, id: &str) {
        self.targets.start_again(id);
    }

    fn answer_target_prompt(
        &mut self,
        id: &str,
        ask: target::Ask,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = match self.config.canvas.find(id).map(|item| &item.content) {
            Some(Content::Target { owner, .. }) => owner.clone(),
            _ => return,
        };

        match ask {
            target::Ask::Pick => self.open_target_picker(id, window, cx),
            target::Ask::Fix(target::Fix::SwitchOn) => self.ask_enable(&owner, false, window, cx),
            target::Ask::Fix(target::Fix::Settings) => {
                panel_settings::open_app_page(RENDERERS_PAGE, window, cx)
            }
            target::Ask::Fix(target::Fix::StartAgain) => {
                self.start_target_again(id);
                cx.notify();
            }
            target::Ask::Fix(target::Fix::Catalog) => {
                if let Some(renderer) = target::renderer_id(&owner) {
                    crate::catalog_window::open_package(renderer, cx);
                }
            }
        }
    }

    fn open_target_picker(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let choices = target::renderer_choices(&rox_services::renderers::all());
        let (me, id) = (cx.entity().downgrade(), id.to_string());

        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for choice in &choices {
                let (me, id, picked) = (me.clone(), id.clone(), choice.owner.clone());
                menu = menu.item(PopupMenuItem::new(choice.shown()).on_click(
                    move |_, window, cx| {
                        me.update(cx, |this, cx| {
                            this.pick_target_renderer(&id, picked.clone(), window, cx)
                        })
                        .ok();
                    },
                ));
            }
            menu
        });
        self.open_menu(window.mouse_position(), menu, window, cx);
    }

    fn pick_target_renderer(
        &mut self,
        id: &str,
        owner: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;

        let (id, picked) = (id.to_string(), owner.clone());
        self.change_keyed(
            Some("target.owner"),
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
            window,
            cx,
        );

        if target::renderer_id(&owner).map(target::Readiness::of) == Some(target::Readiness::Off) {
            self.ask_enable(&owner, true, window, cx);
        }
    }

    /// Workspace window only: a pop-out's save would record its frame as the window's.
    pub(crate) fn save_soon(&self, window: &mut Window, cx: &mut App) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };

        let home = cx.try_global::<WorkspaceWindows>().and_then(|windows| {
            windows
                .open
                .iter()
                .find(|open| open.workspace.entity_id() == workspace.entity_id())
                .map(|open| open.handle)
        });
        if home != Some(window.window_handle()) {
            return;
        }

        workspace.update(cx, |workspace, cx| workspace.save_layout_soon(window, cx));
    }

    fn build(
        &mut self,
        mut keep: HashMap<String, Grid>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = self.state.clone();
        self.bodies = canvas::build_bodies(
            &self.config.canvas.items,
            self.depth,
            &mut |item, dock, depth| match keep.remove(&item.id) {
                Some(grid) => Some(grid),
                None => grid::restore(&item.id, dock, depth, &state, window, cx),
            },
        );

        let canvas = &self.config.canvas;
        self.shaders.keep(canvas);
        self.targets.keep(canvas, window, cx);
        self.textures.retain(|id, view| {
            let kept = canvas
                .find(id)
                .is_some_and(|item| texture::is_test(&item.content));
            if !kept {
                view.update(cx, |view, cx| view.release(window, cx));
            }
            kept
        });
    }

    fn playing_cover(&self, cx: &App) -> Option<target::CoverAsk> {
        let player = self.state.player.read(cx);
        let now = player.now_playing();
        if now.is_none() && player.is_active() && !player.queue_ended() {
            return None;
        }

        let track = now.map(|now| now.key.path);
        let store = self.state.thumbs.read(cx).store_conn();
        Some(target::CoverAsk::new(track, store))
    }

    pub(crate) fn is_flat(&self, item: &CanvasItem, cx: &App) -> bool {
        shader_item::sits_flat(&item.content, self.shaders.painted_flat(&item.id, cx))
    }

    pub(crate) fn saved(&self, cx: &App) -> CanvasConfig {
        let mut config = self.config.clone();
        canvas::fold_dumps(&mut config.canvas.items, &self.bodies, &|grid: &Grid| {
            grid::dump(grid, cx)
        });
        config
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let view_box = window.render_bounds(cx.entity_id());
        self.view_box.set(view_box);
        let bounds = laid_out(self.watched.get(), view_box, self.inset.get());
        self.bounds.set(bounds);

        let camera = self.config.canvas.camera;
        let parallax = camera.parallax > 0.;
        let design = self.design;

        let at = Placing {
            camera,
            viewport: Viewport {
                width: f32::from(bounds.size.width),
                height: f32::from(bounds.size.height),
            },
            pointer: parallax.then(|| {
                let at = window.mouse_position() - bounds.origin;
                [f32::from(at.x), f32::from(at.y)]
            }),
            design,
        };
        let stage = Frame::stage(&self.config.canvas.stage, at.viewport);

        let still = settings::reduce_motion();
        let mut drifts = false;
        let lives = if routes::running(&self.config.routes) {
            let player = self.state.player.read(cx);
            let running = routes::playback_running(player.is_playing(), player.queue_ended());
            let pose = routes::pose(
                &mut self.motion,
                &self.config.canvas,
                &self.config.routes,
                running,
                still,
                &self.state.signals,
            );

            if pose.more {
                window.request_animation_frame();
            }
            drifts = pose.drifts;
            pose.lives
        } else {
            HashMap::new()
        };

        let docked = self
            .tab_panel
            .as_ref()
            .and_then(WeakEntity::upgrade)
            .is_some_and(|tabs| {
                // By id alone: reading a panel's visibility would read this canvas mid render.
                let me = cx.entity_id();
                tabs.read(cx)
                    .panels()
                    .iter()
                    .any(|held| held.view().entity_id() == me)
            });
        let solid = docked && palette::surfaces_opaque();
        let ground = solid.then(palette::bg_root);

        if target::holds_targets(&self.config.canvas) {
            self.targets.window(window);
            if let Some(ask) = self.playing_cover(cx) {
                self.targets.follow_cover(ask);
            }
            if let Some(tempo) = target::playing_tempo(&self.state, cx) {
                self.targets.follow_tempo(tempo);
            }

            let art = palette::art_theming()
                .then(|| palette::seed(self.state.player.entity_id()))
                .flatten();
            let settled = palette::settled();
            let stage = solid.then_some(settled.bg_root);
            let colours = target::palette_line(&settled, art.as_ref(), stage);

            let player = self.state.player.read(cx);
            let running = routes::playback_running(player.is_playing(), player.queue_ended());
            let time = || player.now_playing().map_or(0., |now| now.position_secs);
            self.targets
                .read(&self.state.signals, running, time, colours);
        }

        let values = self.values(cx);

        self.shape = states::Shape::next(self.shape, at.viewport);
        let was = std::mem::take(&mut self.cases);
        self.cases = if states::follows(&self.config.canvas) {
            self.read_cases(window, cx)
        } else {
            self.marks.clear();
            Cases::new()
        };

        if self.cases != was && states::moves_any(&self.config.canvas) {
            self.settle.set(2);
        }

        let active = design && self.is_active(cx);
        let changed = if active {
            panel::cover_with_inspector(cx.entity_id(), self.panels_on(cx))
        } else {
            panel::uncover_inspector(cx.entity_id())
        };
        if !changed.is_empty() {
            cx.defer(move |cx| {
                for id in changed {
                    cx.notify(id);
                }
            });
        }

        let view = self.view(active);
        let preview = view
            .preview
            .as_ref()
            .map(|(id, case)| (id.as_str(), case.as_str()));

        let looks = canvas::looks::this_frame(&mut self.looks, self.design, preview, still, window);

        let mut draw = Draw {
            at: &at,
            lives: &lives,
            values: &values,
            cases: &view.cases,
            looks: &looks,
            inherited: None,
            preview,
            ghost: false,
            through: false,
            fades: &mut self.fades,
            rooms: &mut self.rooms,
            now: Instant::now(),
            still: still || design,
            images: &mut self.images,
            shaders: &mut self.shaders,
            textures: &mut self.textures,
            targets: &mut self.targets,
            layers: Vec::new(),
            shapes: Vec::new(),
        };
        if at.viewport.width > 0. && at.viewport.height > 0. {
            place(
                &self.config.canvas.items,
                &self.bodies,
                &vec![stage; self.config.canvas.items.len()],
                &[],
                &mut draw,
                cx,
            );
        }
        let Draw { layers, shapes, .. } = draw;
        self.shapes = shapes;
        self.images.wake_when_due(cx);

        if self.fades.settle() | self.rooms.settle() {
            window.request_animation_frame();
        }

        if drifts {
            let seen = self
                .shapes
                .iter()
                .map(|shape| {
                    let opacity = lives.get(&shape.id).map_or(1., |live| live.opacity);
                    let seen = pace::Seen {
                        corners: shape.corners,
                        opacity,
                    };
                    (shape.id.clone(), seen)
                })
                .collect();
            self.pace.follow(seen, Instant::now(), cx);
        } else {
            self.pace.stop();
        }

        // gpui drops a notify made while the window draws, so it's deferred.
        let me = cx.entity_id();
        let captured = self.bounds.clone();
        let watched = self.watched.clone();
        let inset = self.inset.clone();
        let settle = self.settle.clone();
        let grids = self.grids();
        let pointer = self.pointer.clone();
        let near_edge = self.near_edge.clone();
        let left = self.inspector.on_left();
        let watch = canvas(
            move |bounds, _, cx| {
                if let Some(view) = view_box {
                    inset.set(Some(Inset::between(view, bounds)));
                }
                #[cfg(debug_assertions)]
                if crate::canvas::target::tracing() && captured.get() != bounds {
                    log::info!(
                        "canvas {me:?}: painted {:?} laid out for {:?}",
                        bounds.size,
                        captured.get().size
                    );
                }

                captured.set(bounds);
                if watched.get() != bounds {
                    watched.set(bounds);
                    settle.set(2);
                }
                if settle.get() > 0 {
                    settle.set(settle.get() - 1);
                    cx.defer(move |cx| {
                        cx.notify(me);
                        for area in &grids {
                            grid::refresh_splits(area, cx);
                        }
                    });
                }
            },
            move |bounds, _, window, _| {
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if !phase.bubble() {
                        return;
                    }

                    let inside = bounds.contains(&event.position);
                    pointer.set(inside.then_some(event.position));
                    if parallax && inside {
                        cx.notify(me);
                    }

                    let near = design && inside && edge_band(bounds, event.position, left);
                    if near != near_edge.get() {
                        near_edge.set(near);
                        cx.notify(me);
                    }
                });
            },
        );
        let watch = pinned(watch);

        if active {
            shader_item::absorb_hot(self, cx);
        }
        let chrome = design.then(|| self.chrome_layer(active, cx));
        let canvas = &self.config.canvas;
        let clicks = (!design && (has_commands(canvas) || target::holds_targets(canvas)))
            .then(|| self.click_layer(cx));
        let inspector = active.then(|| crate::canvas::overlay::render(self, window, cx));
        let tab = (design && !active && self.near_edge.get()).then(|| self.edge_tab(cx));
        let toggle = self
            .shows_inspector_toggle()
            .then(|| self.inspector_toggle(cx));
        let menu = self.menu_overlay(window);
        let dialog = crate::canvas::overlay::object_dialog(self, window, cx);

        let scoped = design && self.focus.is_focused(window);
        let mut context = gpui::KeyContext::default();
        context.add(KEY_CONTEXT);
        if !self.selected.is_empty() {
            context.add(SELECTED_CONTEXT);
        }

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .when_some(ground, |d, ground| d.bg(ground))
            .track_focus(&self.focus)
            .when(scoped, |d| d.key_context(context))
            .on_action(cx.listener(|this, _: &Undo, window, cx| this.undo(window, cx)))
            .on_action(cx.listener(|this, _: &Redo, window, cx| this.redo(window, cx)))
            .on_action(
                cx.listener(|this, _: &DeleteItem, window, cx| this.delete_selected(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &GroupItem, window, cx| this.group_selected(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &UngroupItem, window, cx| this.ungroup_selected(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NudgeLeft, window, cx| this.nudge([-1., 0.], window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NudgeRight, window, cx| this.nudge([1., 0.], window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NudgeUp, window, cx| this.nudge([0., -1.], window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NudgeDown, window, cx| this.nudge([0., 1.], window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NudgeLeftFar, window, cx| {
                    this.nudge([-10., 0.], window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &NudgeRightFar, window, cx| {
                    this.nudge([10., 0.], window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &NudgeUpFar, window, cx| this.nudge([0., -10.], window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NudgeDownFar, window, cx| this.nudge([0., 10.], window, cx)),
            )
            .on_action(cx.listener(|this, _: &StepOut, window, cx| this.step_out(window, cx)))
            .on_action(
                cx.listener(|this, _: &SelectAllItems, window, cx| this.select_all(window, cx)),
            )
            .when(!design, |d| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|_, event: &MouseDownEvent, window, cx| {
                        let (canvas, event) = (cx.entity().downgrade(), event.clone());
                        gpui_component::menu::offer_menu(window, cx, move |window, cx| {
                            canvas
                                .update(cx, |this, cx| this.open_panel_menu(&event, window, cx))
                                .is_ok()
                        });
                    }),
                )
            })
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                for path in paths.paths().iter().filter(|path| is_object_file(path)) {
                    objects::offer_file(this, path, window, cx);
                }
            }))
            .child(watch)
            .children(layers)
            .children(clicks)
            .children(chrome)
            .children(inspector)
            .children(tab)
            .children(toggle)
            .children(menu)
            .children(dialog)
    }

    fn read_cases(&mut self, window: &Window, cx: &mut Context<Self>) -> Cases {
        let wanted = states::needs_marks(&self.config.canvas);
        let marks = controls::playing_marks(&mut self.marks, &self.state, wanted, cx);
        let values = self.values(cx);

        let live = buttons::Live {
            player: self.state.player.read(cx),
            library: self.state.library.read(cx),
            scrobbler: self.state.scrobbler.read(cx),
            discord: self.state.discord.read(cx),
            marks,
            shell: buttons::Shell {
                mini: crate::workspace::mini_showing(window, cx),
            },
        };
        let sense = states::Sense {
            values: &values,
            art: self.state.now_art.read(cx).has_art(),
            shape: self.shape,
        };
        states::read(&self.config.canvas, &live, &sense)
    }

    fn values(&mut self, cx: &App) -> Rc<Values> {
        let canvas = &self.config.canvas;
        if !text::holds_text(canvas) && !states::needs_values(canvas) {
            return Rc::default();
        }

        self.text_values
            .get_or_insert_with(|| Rc::new(text::now_playing(&self.state, cx)))
            .clone()
    }

    pub(crate) fn view(&self, active: bool) -> states::View {
        let mut view = states::View {
            cases: self.cases.clone(),
            ..states::View::default()
        };
        let Some((id, case)) = self.inspector.preview().filter(|_| active) else {
            return view;
        };
        let Some(item) = self.config.canvas.find(id) else {
            return view;
        };

        if item.state == states::SHAPE {
            let named = case.split(':').next().unwrap_or(case);
            let known = states::spec(states::SHAPE)
                .and_then(|spec| spec.cases.iter().find(|known| known.id == named));
            if let Some(known) = known {
                view.cases.insert(states::SHAPE, known.id);
                view.across = Some(states::SHAPE);
            }
        }
        if self.selected.primary() == Some(id) {
            view.preview = Some((id.to_string(), case.to_string()));
        }
        view
    }

    fn edit_view(&self, cx: &Context<Self>) -> states::View {
        self.view(self.design && self.is_active(cx))
    }

    pub(crate) fn drawn_canvas(&self, cx: &Context<Self>) -> Cow<'_, CanvasState> {
        states::drawn(&self.config.canvas, &self.edit_view(cx))
    }

    pub(crate) fn previewing(&self, item: &CanvasItem, case: &str) -> bool {
        match self.inspector.preview() {
            Some((id, held)) if id == item.id => held == case,
            Some((id, held)) if item.state == states::SHAPE => {
                held == case
                    && self
                        .config
                        .canvas
                        .find(id)
                        .is_some_and(|other| other.state == states::SHAPE)
            }
            _ => false,
        }
    }

    fn recheck_states(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !states::follows(&self.config.canvas) {
            return;
        }

        if self.read_cases(window, cx) != self.cases {
            cx.notify();
        }
    }

    pub(crate) fn viewport(&self) -> Viewport {
        let size = self.bounds.get().size;
        Viewport {
            width: f32::from(size.width),
            height: f32::from(size.height),
        }
    }

    pub(crate) fn levels_left(&self) -> usize {
        edit::levels_left(self.depth.level)
    }

    fn is_active(&self, cx: &Context<Self>) -> bool {
        ACTIVE.get() == Some(cx.entity_id())
    }
}

struct Draw<'a> {
    at: &'a Placing,
    lives: &'a HashMap<String, Live>,
    values: &'a Values,
    cases: &'a Cases,
    looks: &'a canvas::looks::Shown,
    inherited: Option<[f32; 2]>,
    preview: Option<(&'a str, &'a str)>,
    ghost: bool,
    through: bool,
    fades: &'a mut Fades,
    rooms: &'a mut Fades,
    now: Instant,
    still: bool,
    images: &'a mut Images,
    shaders: &'a mut Shaders,
    textures: &'a mut HashMap<String, Entity<TextureView>>,
    targets: &'a mut Targets,
    layers: Vec<AnyElement>,
    shapes: Vec<Shape>,
}

struct Layer {
    depth: f32,
    elements: Vec<AnyElement>,
    shapes: Vec<Shape>,
}

fn place(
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

                if let Some(bound) = around(&shapes) {
                    shapes.push(shape(bound, ShapeKind::Group));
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
                    font,
                    size,
                    color,
                    align,
                    ..
                },
            ) => {
                let Some(projected) = projected() else {
                    continue;
                };
                let paint = text::Paint {
                    text: SharedString::from(line.render(draw.values)),
                    family: font.clone(),
                    size: size * parent.k * projected.scale,
                    color: text::mixed(&faded.colors, color),
                    opacity: projected.opacity,
                    align: *align,
                };
                let element = canvas::on_stage(&projected.corners, at.viewport)
                    .then(|| text::element(paint, &projected.corners));

                layers.push(Layer {
                    depth: projected.depth,
                    elements: element.into_iter().collect(),
                    shapes: vec![shape(projected.corners, ShapeKind::Flat)],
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

// ── Editing ──

impl CanvasPanel {
    pub(crate) fn select(
        &mut self,
        id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected.set(id);
        self.activate(window, cx);
        cx.notify();
    }

    fn selected_empty_group(&self, cx: &App) -> Option<Entity<TabPanel>> {
        fn kept(node: &Arc<dyn PanelView>, cx: &App) -> Option<Entity<TabPanel>> {
            let view = node.view();
            if let Ok(tabs) = view.clone().downcast::<TabPanel>() {
                return tabs.read(cx).keeps_place(cx).then_some(tabs);
            }
            let stack = view.downcast::<StackPanel>().ok()?;
            stack
                .read(cx)
                .panels()
                .iter()
                .find_map(|child| kept(child, cx))
        }

        if !self.design {
            return None;
        }
        let id = self.selected.primary()?;

        let mut area = None;
        canvas::each_grid(
            &self.config.canvas.items,
            &self.bodies,
            &mut |item, grid| {
                if item.id == id {
                    area = Some(grid.area.clone());
                }
            },
        );
        kept(&area?.read(cx).items().view(), cx)
    }

    pub(crate) fn close_object_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.object_dialog = None;
        cx.notify();

        cx.defer_in(window, |this, window, cx| {
            window.focus(&this.focus);
            cx.notify();
        });
    }

    fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus);

        let me = cx.entity_id();
        if let Some(previous) = ACTIVE.replace(Some(me))
            && previous != me
        {
            App::notify(cx, previous);
        }
    }

    pub(crate) fn put_away(&mut self, cx: &mut Context<Self>) {
        if ACTIVE.get() == Some(cx.entity_id()) {
            ACTIVE.set(None);
        }

        self.selected.clear();
        self.gesture = None;
        self.pending = None;
        self.marquee = None;
        cx.notify();
    }

    fn shape(&self, id: &str) -> Option<&Shape> {
        self.shapes.iter().find(|shape| shape.id == id)
    }

    fn chrome_layer(&self, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.entity().downgrade();
        let selected = (active && !self.selected.several())
            .then(|| self.selected.primary().and_then(|id| self.shape(id)))
            .flatten()
            .cloned();
        let members = self.set_shapes(active);
        let marquee = self.marquee_rect();

        let paint_selected = selected.clone();
        let canvas = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                if let Some(shape) = &paint_selected {
                    paint_outline(shape, bounds.origin, window);
                    if shape.turns() {
                        paint_turn_handles(shape, bounds.origin, window);
                    }
                }
                set::paint_set(&members, bounds.origin, window);
                if let Some(rect) = marquee {
                    set::paint_marquee(rect, bounds.origin, window);
                }

                // Popovers sit outside the inspector's press guard, so a press on one stops here.
                let down = me.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if !phase.bubble() || !hitbox.is_hovered(window) {
                        return;
                    }

                    let local = local_point(event.position, bounds.origin);
                    down.update(cx, |this, cx| this.press(local, event, window, cx))
                        .ok();
                });

                let moving = me.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if !phase.bubble() {
                        return;
                    }

                    let local = local_point(event.position, bounds.origin);
                    let held = event.pressed_button == Some(MouseButton::Left);
                    moving
                        .update(cx, |this, cx| {
                            if let Some((_, at)) = &this.pending
                                && (!held || (at[0] - local[0]).hypot(at[1] - local[1]) > SAME_SPOT)
                            {
                                this.pending = None;
                            }

                            if this.gesture.is_some() {
                                if held {
                                    this.drag_to(local, event.modifiers.shift, cx);
                                } else {
                                    this.gesture = None;
                                    cx.notify();
                                }
                            } else if this.marquee.is_some() {
                                this.marquee_to(local, held, cx);
                            }
                        })
                        .ok();
                });

                let up = me.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if !phase.bubble() || event.button != MouseButton::Left {
                        return;
                    }

                    up.update(cx, |this, cx| this.release(window, cx)).ok();
                });
            },
        )
        .absolute()
        .size_full();

        let strips = self
            .shapes
            .iter()
            .filter(|shape| shape.flat())
            .filter_map(|shape| {
                let lit = active && self.selected.contains(&shape.id);
                let flush = shape.edges()[1] < STRIP_H;
                (lit || !flush).then(|| self.strip(shape, lit, cx))
            })
            .collect::<Vec<_>>();

        let handles = selected
            .filter(|shape| shape.flat() && !shape.locked)
            .map(|shape| self.resize_handles(&shape, cx))
            .unwrap_or_default();

        pinned(div())
            .child(canvas)
            .children(strips)
            .children(handles)
            .into_any_element()
    }

    pub(crate) fn shows_inspector_toggle(&self) -> bool {
        self.design
    }

    fn inspector_toggle(&self, cx: &mut Context<Self>) -> AnyElement {
        let level = crate::composite::level(cx.entity_id(), cx);
        let me = cx.entity().downgrade();

        crate::composite::corner_controls(level)
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("canvas-inspector-toggle")
                    .icon(Icon::default().path(icons::LAYERS))
                    .small()
                    .ghost()
                    .tooltip(rox_i18n::t!("canvas-inspector-toggle"))
                    .on_click(move |_, window, cx| {
                        me.update(cx, |this, cx| {
                            if this.is_active(cx) {
                                this.put_away(cx);
                            } else {
                                this.select(None, window, cx);
                            }
                        })
                        .ok();
                    }),
            )
            .into_any_element()
    }

    fn edge_tab(&self, cx: &mut Context<Self>) -> AnyElement {
        let left = self.inspector.on_left();
        let height = self.viewport().height;

        div()
            .id("canvas-edge-tab")
            .absolute()
            .top(px((height - 48.) / 2.))
            .when(left, |d| d.left_0().rounded_r(px(6.)).border_r_1())
            .when(!left, |d| d.right_0().rounded_l(px(6.)).border_l_1())
            .w(px(22.))
            .h(px(48.))
            .flex()
            .items_center()
            .justify_center()
            .bg(palette::bg_menu_opaque())
            .border_t_1()
            .border_b_1()
            .border_color(palette::accent())
            .cursor_pointer()
            .occlude()
            .child(
                gpui::svg()
                    .path(icons::LAYERS)
                    .size(px(14.))
                    .text_color(palette::accent()),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.select(None, window, cx);
                }),
            )
            .into_any_element()
    }

    fn strip(&self, shape: &Shape, lit: bool, cx: &mut Context<Self>) -> AnyElement {
        let [left, top, right, _] = shape.edges();

        let y = if top >= STRIP_H { top - STRIP_H } else { top };
        let accent = palette::accent();
        let chain = shape.chain();

        div()
            .id(SharedString::from(format!("canvas-strip-{}", shape.id)))
            .absolute()
            .left(px(left))
            .top(px(y))
            .w(px((right - left).max(STRIP_H)))
            .h(px(STRIP_H))
            .px(px(6.))
            .flex()
            .items_center()
            .overflow_hidden()
            .text_xs()
            .bg(palette::alpha(accent, if lit { 0xd0 } else { 0x55 }))
            .text_color(if lit {
                palette::text_on_accent()
            } else {
                palette::text()
            })
            .cursor(if shape.locked {
                CursorStyle::Arrow
            } else {
                CursorStyle::OpenHand
            })
            .child(div().truncate().child(shape.label.clone()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    let local = local_point(event.position, this.bounds.get().origin);
                    this.pick(local, &chain, event.modifiers, window, cx);
                }),
            )
            .into_any_element()
    }

    fn resize_handles(&self, shape: &Shape, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let [left, top, right, bottom] = shape.edges();
        let mid = [(left + right) / 2., (top + bottom) / 2.];
        let held = edit::held_by_growth(&self.config.canvas, &shape.id);

        Edges::ALL
            .iter()
            .enumerate()
            .map(|(ix, &edges)| {
                let x = if edges.left {
                    left
                } else if edges.right {
                    right
                } else {
                    mid[0]
                };
                let y = if edges.top {
                    top
                } else if edges.bottom {
                    bottom
                } else {
                    mid[1]
                };
                let cursor = match (edges.left || edges.right, edges.top || edges.bottom) {
                    (true, false) => CursorStyle::ResizeLeftRight,
                    (false, true) => CursorStyle::ResizeUpDown,
                    _ if edges.left == edges.top => CursorStyle::ResizeUpLeftDownRight,
                    _ => CursorStyle::ResizeUpRightDownLeft,
                };
                let id = shape.id.clone();
                let handle = div()
                    .id(("canvas-resize", ix))
                    .absolute()
                    .left(px(x - HANDLE / 2.))
                    .top(px(y - HANDLE / 2.))
                    .size(px(HANDLE))
                    .bg(palette::bg_panel())
                    .border_1();

                let moves = [edges.left || edges.right, edges.top || edges.bottom];
                if (moves[0] && held[0]) || (moves[1] && held[1]) {
                    return handle
                        .border_color(palette::text_muted())
                        .tooltip(|window, cx| {
                            gpui_component::tooltip::Tooltip::new(rox_i18n::t!(
                                "canvas-stack-grow-held"
                            ))
                            .build(window, cx)
                        })
                        .into_any_element();
                }

                handle
                    .border_color(palette::accent())
                    .cursor(cursor)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            let local = local_point(event.position, this.bounds.get().origin);
                            this.begin(&id, local, Begin::Resize(edges), cx);
                        }),
                    )
                    .into_any_element()
            })
            .collect()
    }

    fn press(
        &mut self,
        local: [f32; 2],
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.design
            && self.is_active(cx)
            && let Some(turn) = self.turn_handle_at(local)
        {
            cx.stop_propagation();
            let id = self.selected.primary().unwrap_or_default().to_string();
            self.begin(&id, local, Begin::Turn(turn), cx);
            return;
        }

        let hit = self
            .shapes
            .iter()
            .rev()
            .filter(|shape| shape.kind != ShapeKind::Group)
            .find(|shape| inside(&shape.corners, local))
            .cloned();

        if hit
            .as_ref()
            .is_some_and(|shape| shape.kind == ShapeKind::Grid)
        {
            return;
        }

        cx.stop_propagation();

        if event.button == MouseButton::Right {
            if hit.is_none() {
                self.open_add_menu(event.position, Some(local), window, cx);
            }
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }

        match hit {
            Some(shape) => self.pick(local, &shape.chain(), event.modifiers, window, cx),
            None => self.start_marquee(local, event.modifiers, window, cx),
        }
    }

    fn again(&mut self, local: [f32; 2], chain: &[String]) -> bool {
        let again = self.last_press.as_ref().is_some_and(|(at, last)| {
            (at[0] - local[0]).hypot(at[1] - local[1]) <= SAME_SPOT && last == chain
        });

        self.last_press = Some((local, chain.to_vec()));
        again
    }

    fn turn_handle_at(&self, local: [f32; 2]) -> Option<usize> {
        if self.selected.several() {
            return None;
        }
        let shape = self.shape(self.selected.primary()?)?;
        if !shape.turns() {
            return None;
        }

        let handles = TurnHandles::of(shape);
        let near = |p: [f32; 2]| (p[0] - local[0]).hypot(p[1] - local[1]) <= GRIP_REACH;

        if near(handles.right) {
            return Some(1);
        }
        if near(handles.top) {
            return Some(0);
        }

        let off_center = (local[0] - handles.center[0]).hypot(local[1] - handles.center[1]);
        ((off_center - handles.ring).abs() <= GRIP_REACH / 1.5).then_some(2)
    }

    fn begin(&mut self, id: &str, local: [f32; 2], begin: Begin, cx: &mut Context<Self>) {
        self.config = self.saved(cx);

        let viewport = self.viewport();
        let drawn = self.drawn_canvas(cx).into_owned();
        let canvas = &drawn;
        let (Some(item), Some(parent), Some(shape)) = (
            canvas.find(id).cloned(),
            edit::parent_frame(canvas, id, viewport),
            self.shape(id).cloned(),
        ) else {
            return;
        };
        if item.locked {
            return;
        }

        let mut riders = match begin {
            Begin::Move => self.riders(id, cx),
            _ => Vec::new(),
        };
        for rider in &mut riders {
            if let Some(placed) = canvas.find(&rider.id) {
                rider.item = placed.clone();
            }
        }
        let skip: Vec<String> = riders.iter().map(|rider| rider.id.clone()).collect();
        let start_box = self.start_box(&shape, &skip);

        let kind = match begin {
            Begin::Move => GestureKind::Move(self.snap_lines(&shape, &skip, &parent, viewport)),
            Begin::Resize(edges) => GestureKind::Resize {
                edges,
                floor: self.floor(id, cx),
            },
            Begin::Turn(axis) => {
                let handles = TurnHandles::of(&shape);
                let reach = if axis == 1 {
                    handles.right
                } else {
                    handles.top
                };
                GestureKind::Turn {
                    axis,
                    center: handles.center,
                    radius: (reach[0] - handles.center[0]).hypot(reach[1] - handles.center[1]),
                }
            }
        };

        let stack = match begin {
            Begin::Move => edit::StackDrag::at(canvas, id, viewport, riders.is_empty()),
            _ => None,
        };

        let flat = self.is_flat(&item, cx);
        self.gesture = Some(Gesture {
            id: id.to_string(),
            before: self.config.canvas.clone(),
            item,
            parent,
            camera: self.config.canvas.camera,
            viewport,
            from: local,
            start_box,
            flat,
            kind,
            riders,
            stack,
            moving: false,
        });
    }

    fn snap_lines(
        &self,
        moving: &Shape,
        skip: &[String],
        parent: &Frame,
        viewport: Viewport,
    ) -> [Vec<f32>; 2] {
        let mut xs = Vec::new();
        let mut ys = Vec::new();

        let parent_box = CanvasItem {
            place: Place {
                anchor: Anchor::TopLeft,
                size: [Length::Units(parent.size[0]), Length::Units(parent.size[1])],
                ..Place::default()
            },
            ..CanvasItem::default()
        };
        let camera = self.config.canvas.camera;
        if let Some(projected) = project(
            &parent_box,
            &parent.without_cell(),
            &camera,
            viewport,
            None,
            false,
            &Live::default(),
        ) {
            let (origin, extent) = canvas::bbox(&projected.corners);
            xs.extend([origin[0], origin[0] + extent[0] / 2., origin[0] + extent[0]]);
            ys.extend([origin[1], origin[1] + extent[1] / 2., origin[1] + extent[1]]);
        }

        for sibling in &self.shapes {
            if sibling.id == moving.id
                || skip.contains(&sibling.id)
                || sibling.groups != moving.groups
                || !sibling.flat()
            {
                continue;
            }

            let [left, top, right, bottom] = sibling.edges();
            xs.extend([left, right]);
            ys.extend([top, bottom]);
        }

        [xs, ys]
    }

    fn floor(&self, id: &str, cx: &App) -> [f32; 2] {
        let mut floor = [MIN_BOX, MIN_BOX];
        canvas::each_grid(
            &self.config.canvas.items,
            &self.bodies,
            &mut |item, grid| {
                if item.id == id {
                    let min = grid.area.read(cx).items().view().min_size(cx);
                    floor = [f32::from(min.width), f32::from(min.height)];
                }
            },
        );
        floor
    }

    fn drag_to(&mut self, local: [f32; 2], shift: bool, cx: &mut Context<Self>) {
        let Some(gesture) = &mut self.gesture else {
            return;
        };

        let delta = [local[0] - gesture.from[0], local[1] - gesture.from[1]];
        if matches!(gesture.kind, GestureKind::Move(_)) && !gesture.moving {
            if delta[0].hypot(delta[1]) <= SAME_SPOT {
                return;
            }
            gesture.moving = true;
        }
        let g = &*gesture;
        let mut place = g.item.place;
        let mut carried = Vec::new();
        let mut slot = None;

        match &g.kind {
            GestureKind::Move([xs, ys]) => {
                let b = g.start_box;
                let moved = [
                    b[0] + delta[0],
                    b[1] + delta[1],
                    b[2] + delta[0],
                    b[3] + delta[1],
                ];
                let mut pull = edit::snap(moved, xs, ys, edit::SNAP_REACH);
                if let Some(stack) = &g.stack {
                    pull[stack.along] = 0.;
                }
                let delta = [delta[0] + pull[0], delta[1] + pull[1]];

                place.position = edit::moved(
                    &g.item,
                    &g.parent,
                    &g.camera,
                    g.viewport,
                    g.item.place.position,
                    delta,
                    g.flat,
                );
                carried = set::carry(g, delta);

                if let Some(stack) = &g.stack {
                    let along = stack.along;
                    let start = g.item.place.position.xy[along];
                    let span = g.parent.size[along];
                    slot = stack.slot(place.position.xy[along].resolve(span) - start.resolve(span));

                    place.position.xy[along] = start;
                    for ((_, position), rider) in carried.iter_mut().zip(&g.riders) {
                        position.xy[along] = rider.item.place.position.xy[along];
                    }
                }
            }

            GestureKind::Resize { edges, floor } => {
                place = edit::resized(
                    &g.item,
                    &g.parent,
                    &g.camera,
                    g.viewport,
                    g.start_box,
                    *edges,
                    delta,
                    *floor,
                    g.flat,
                );
            }

            GestureKind::Turn {
                axis,
                center,
                radius,
            } => {
                let swept = match axis {
                    2 => edit::ring_turn(*center, g.from, local),
                    1 => edit::grip_turn(-delta[0], *radius),
                    _ => edit::grip_turn(delta[1], *radius),
                };
                place.rotation[*axis] = edit::snapped(g.item.place.rotation[*axis] + swept, shift);
            }
        }

        let id = g.id.clone();
        let view = self.edit_view(cx);
        states::edit_drawn(&mut self.config.canvas, &view, |canvas| {
            if let Some(item) = canvas.find_mut(&id) {
                item.place = place;
            }
            if let Some(slot) = slot {
                edit::reorder(canvas, &id, slot);
            }
            for (id, position) in carried {
                if let Some(item) = canvas.find_mut(&id) {
                    item.place.position = position;
                }
            }
        });
        cx.notify();
    }

    fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.marquee.take().is_some() {
            cx.notify();
            return;
        }

        if let Some((id, _)) = self.pending.take() {
            self.select(Some(id), window, cx);
        }
        let Some(gesture) = self.gesture.take() else {
            return;
        };

        let routes = self.config.routes.clone();
        let before = Snapshot {
            canvas: gesture.before,
            routes: routes.clone(),
        };
        let after = Snapshot {
            canvas: self.saved(cx).canvas,
            routes,
        };
        self.history.record(before, after, None, Instant::now());

        self.save_soon(window, cx);
        cx.notify();
    }

    fn menu_overlay(&self, window: &Window) -> Option<AnyElement> {
        let (position, menu, _) = self.menu.as_ref()?;
        let size = window.bounds().size;

        Some(
            deferred(
                anchored().child(
                    div().w(size.width).h(size.height).occlude().child(
                        anchored()
                            .position(*position)
                            .snap_to_window_with_margin(px(8.))
                            .child(menu.clone()),
                    ),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    pub(crate) fn open_add_menu(
        &mut self,
        position: Point<Pixels>,
        at: Option<[f32; 2]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let me = cx.entity().downgrade();
        let pick = move |what: NewItem| {
            let me = me.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                me.update(cx, |this, cx| this.add(what.clone(), at, window, cx))
                    .ok();
            }
        };

        let images = image_assets();
        let image_menu = {
            let pick = pick.clone();
            let me = cx.entity().downgrade();
            PopupMenu::build(window, cx, move |mut menu, _, _| {
                for (id, file) in images {
                    menu = menu.item(
                        PopupMenuItem::new(SharedString::from(file))
                            .on_click(pick(NewItem::Image(id))),
                    );
                }

                menu.separator().item(
                    PopupMenuItem::new(rox_i18n::t!("canvas-add-file"))
                        .icon(Icon::default().path(icons::FOLDER))
                        .on_click(move |_, window, cx| {
                            me.update(cx, |this, cx| this.add_file(at, window, cx)).ok();
                        }),
                )
            })
        };

        let object_menu = crate::canvas::overlay::objects_menu(window, cx);

        let renderers = target::renderer_choices(&rox_services::renderers::all());
        let target_menu = (!renderers.is_empty()).then(|| {
            let pick = pick.clone();
            PopupMenu::build(window, cx, move |mut menu, _, _| {
                for choice in renderers {
                    menu = menu.item(
                        PopupMenuItem::new(choice.shown())
                            .on_click(pick(NewItem::Target(choice.owner))),
                    );
                }
                menu
            })
        });

        let (panel, tab_panel, state) = (cx.entity(), self.tab_panel.clone(), self.state.clone());
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            let menu = menu
                .item(
                    PopupMenuItem::new(rox_i18n::t!("canvas-add-grid"))
                        .icon(Icon::default().path(icons::LAYOUT_GRID))
                        .on_click(pick(NewItem::Grid)),
                )
                .item(
                    PopupMenuItem::new(rox_i18n::t!("canvas-add-group"))
                        .icon(Icon::default().path(icons::LAYERS))
                        .on_click(pick(NewItem::Group)),
                )
                .item(
                    PopupMenuItem::submenu(rox_i18n::t!("canvas-add-image"), image_menu)
                        .icon(Icon::default().path(icons::IMAGE)),
                )
                .item(
                    PopupMenuItem::new(rox_i18n::t!("canvas-add-shader"))
                        .icon(Icon::default().path(icons::BLEND))
                        .on_click(pick(NewItem::Shader)),
                )
                .item(
                    PopupMenuItem::new(rox_i18n::t!("canvas-add-text"))
                        .icon(Icon::default().path(icons::A_LARGE_SMALL))
                        .on_click(pick(NewItem::Text)),
                );

            let menu = match target_menu {
                Some(targets) => menu.item(
                    PopupMenuItem::submenu(rox_i18n::t!("canvas-add-target"), targets)
                        .icon(Icon::default().path(icons::MONITOR_PLAY)),
                ),
                None => menu,
            };

            let menu = menu.separator().item(
                PopupMenuItem::submenu(rox_i18n::t!("canvas-add-objects"), object_menu)
                    .icon(Icon::default().path(icons::BOOKMARK)),
            );
            panel_tail(menu, &panel, tab_panel, state, window, cx)
        });
        self.open_menu(position, menu, window, cx);
    }

    fn open_panel_menu(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let local = local_point(event.position, self.bounds.get().origin);
        if matches!(self.hit_at(local), Hit::Grid | Hit::Target { .. }) {
            return;
        }

        let (panel, tab_panel, state) = (cx.entity(), self.tab_panel.clone(), self.state.clone());
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            panel_tail(menu, &panel, tab_panel, state, window, cx)
        });
        self.open_menu(event.position, menu, window, cx);
    }

    pub(crate) fn close_menu(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        cx.notify();
    }

    pub(crate) fn open_menu(
        &mut self,
        position: Point<Pixels>,
        menu: Entity<PopupMenu>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        menu.focus_handle(cx).focus(window);

        let dismissed = cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        });
        self.menu = Some((position, menu, dismissed));
        cx.notify();
    }

    fn add(
        &mut self,
        what: NewItem,
        at: Option<[f32; 2]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;

        let placed = match &what {
            NewItem::Target(owner) => Some(owner.clone()),
            _ => None,
        };

        let (stem, content, size) = match what {
            NewItem::Grid => ("grid", Content::Grid { dock: empty_dock() }, None),
            NewItem::Group => ("group", Content::Group { items: Vec::new() }, None),
            NewItem::Image(asset) => (
                "image",
                Content::Image {
                    asset,
                    fit: ImageFit::Contain,
                    slice: None,
                },
                Some([400., 300.]),
            ),
            NewItem::Shader => (
                "shader",
                Content::Shader {
                    shader: serde_json::to_value(panel::PanelShader::default())
                        .unwrap_or(Value::Null),
                },
                Some([400., 300.]),
            ),
            NewItem::Text => (
                "text",
                Content::Text {
                    text: text::NEW_TEXT.to_string(),
                    font: None,
                    size: 32.,
                    color: "text".to_string(),
                    align: rox_canvas::Align::Center,
                },
                Some([480., 64.]),
            ),
            NewItem::Target(owner) => (
                "target",
                Content::Target {
                    rests: suggests_rest(&owner),
                    owner,
                    width: TARGET_PIXELS[0],
                    height: TARGET_PIXELS[1],
                    config: Value::Null,
                    aside: Default::default(),
                    sizing: rox_canvas::TargetSize::Follow,
                    scale: 100,
                    fit: rox_canvas::ImageFit::Cover,
                    prompt: true,
                },
                Some(TARGET_UNITS),
            ),
        };

        let id = self.config.canvas.fresh_id(stem);
        let mut item = CanvasItem {
            id: id.clone(),
            content,
            ..CanvasItem::default()
        };
        if let Some([w, h]) = size {
            item.place.size = [Length::Units(w), Length::Units(h)];
        }

        if let Content::Target { owner, .. } = &item.content {
            item.name = target_choices(&rox_services::renderers::all())
                .into_iter()
                .find(|(choice, _)| choice == owner)
                .map(|(_, label)| label)
                .unwrap_or_default();
        }

        let viewport = self.viewport();
        if let Some(at) = at {
            let stage = Frame::stage(&self.config.canvas.stage, viewport);
            let camera = self.config.canvas.camera;
            let flat = edit::is_flat(&item.content);
            if let Some(projected) = project(
                &item,
                &stage,
                &camera,
                viewport,
                None,
                flat,
                &Live::default(),
            ) {
                let (origin, extent) = canvas::bbox(&projected.corners);
                let shift = [
                    at[0] - (origin[0] + extent[0] / 2.),
                    at[1] - (origin[1] + extent[1] / 2.),
                ];
                item.place.position = edit::moved(
                    &item,
                    &stage,
                    &camera,
                    viewport,
                    item.place.position,
                    shift,
                    flat,
                );
            }
        }

        let cascade = at.is_none();
        let stage = Frame::stage(&self.config.canvas.stage, viewport).size;
        self.change(
            move |canvas| {
                if cascade {
                    item.place.position = edit::cascaded(&canvas.items, &item.place, stage);
                }
                canvas.items.push(item);
            },
            window,
            cx,
        );
        self.select(Some(id), window, cx);

        if let Some(owner) = placed {
            match target::renderer_id(&owner).map(target::Readiness::of) {
                Some(target::Readiness::Off) => self.ask_enable(&owner, true, window, cx),
                _ => self.offer_signals(&owner, window, cx),
            }
        }
    }

    pub(crate) fn ask_enable(
        &mut self,
        owner: &str,
        offer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(card) = target::renderer_id(owner).and_then(EnableCard::for_renderer) else {
            panel_settings::open_app_page(RENDERERS_PAGE, window, cx);
            return;
        };

        let focus = cx.focus_handle();
        focus.focus(window);
        self.object_dialog = Some(objects::Dialog::Enable {
            card: Box::new(card),
            then_offer: offer.then(|| owner.to_string()),
            focus,
        });
        cx.notify();
    }

    pub(crate) fn ask_enable_later(&mut self, owner: String, cx: &mut Context<Self>) {
        let Some(handle) = self.window else {
            return;
        };

        let me = cx.entity().downgrade();
        let app: &mut App = cx;
        app.defer(move |cx| {
            handle
                .update(cx, |_, window, cx| {
                    me.update(cx, |this, cx| this.ask_enable(&owner, false, window, cx))
                        .ok();
                })
                .ok();
        });
    }

    /// The only approval on this path.
    pub(crate) fn confirm_enable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(objects::Dialog::Enable {
            card, then_offer, ..
        }) = self.object_dialog.take()
        else {
            return;
        };
        self.close_object_dialog(window, cx);

        card.accept(cx);
        if let Some(owner) = then_offer {
            self.offer_signals(&owner, window, cx);
        }
    }

    pub(crate) fn missing_signals(
        &self,
        owner: &str,
        renderers: &[rox_services::renderers::Renderer],
    ) -> Vec<rox_viz::signal::Signal> {
        let renderer = target::renderer_id(owner)
            .and_then(|id| renderers.iter().find(|r| r.id == id && r.approved));

        match renderer {
            Some(renderer) => rox_services::renderers::signals_to_add(
                &renderer.signals,
                &self.state.signals.pool(),
            ),
            None => Vec::new(),
        }
    }

    fn offer_signals(&mut self, owner: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.design {
            return;
        }

        let renderers = rox_services::renderers::all();
        let missing = self.missing_signals(owner, &renderers);
        if missing.is_empty() {
            return;
        }

        let name = target::renderer_id(owner)
            .and_then(|id| renderers.iter().find(|r| r.id == id))
            .map(|renderer| renderer.name.clone())
            .unwrap_or_default();
        let words = target::words_for(&missing, &self.state.signals.pool());

        let focus = cx.focus_handle();
        focus.focus(window);
        self.object_dialog = Some(objects::Dialog::Signals {
            name,
            owner: owner.to_string(),
            words,
            focus,
        });
        cx.notify();
    }

    pub(crate) fn confirm_signals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(objects::Dialog::Signals { owner, .. }) = self.object_dialog.take() else {
            return;
        };
        self.close_object_dialog(window, cx);

        self.add_wanted_signals(&owner, cx);
    }

    pub(crate) fn add_wanted_signals(&mut self, owner: &str, cx: &mut Context<Self>) {
        if !self.design {
            return;
        }

        let adding = self.missing_signals(owner, &rox_services::renderers::all());
        if adding.is_empty() {
            return;
        }

        let hub = self.state.signals.clone();
        hub.edit(|pool| {
            objects::merge_signals(pool, &adding);
        });
        rox_panel_api::signal_ui::persist_pool_soon(&hub, cx);

        log::info!("canvas: added {} signals {owner} asks for", adding.len());
        cx.notify();
    }

    fn add_file(&mut self, at: Option<[f32; 2]>, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;

        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "canvas: add file",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            },
        );

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };

            let staged = cx
                .background_executor()
                .spawn(stage_image(path.clone()))
                .await;

            this.update_in(cx, |this, window, cx| {
                match staged.and_then(assets::commit_staged) {
                    Ok(asset) => this.add(NewItem::Image(asset.id), at, window, cx),
                    Err(e) => {
                        log::warn!("canvas: adding {}: {e}", path.display());
                        Toast::new(Tone::Bad, e)
                            .title(rox_i18n::t!("canvas-add-image-failed"))
                            .show(window, cx);
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn add_object_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;

        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "canvas: add object from file",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            },
        );

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };

            this.update_in(cx, |this, window, cx| {
                objects::offer_file(this, &path, window, cx)
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.selected.ids().to_vec();
        if ids.is_empty() {
            return;
        }
        self.selected.clear();

        self.change(
            move |canvas| {
                for id in &ids {
                    drop(edit::remove(canvas, id));
                }
            },
            window,
            cx,
        );
    }

    pub(crate) fn group_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.several() {
            return self.group_set(window, cx);
        }
        let Some(id) = self.selected.primary().map(str::to_string) else {
            return;
        };

        let levels = self.levels_left();
        let viewport = self.viewport();
        let mut made = None;
        self.change(
            |canvas| made = edit::group(canvas, &id, viewport, levels),
            window,
            cx,
        );

        if made.is_some() {
            self.select(made, window, cx);
        }
    }

    pub(crate) fn ungroup_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.several() {
            return self.ungroup_set(window, cx);
        }
        let Some(id) = self.selected.primary().map(str::to_string) else {
            return;
        };
        if !matches!(
            self.config.canvas.find(&id).map(|item| &item.content),
            Some(Content::Group { .. })
        ) {
            return;
        }

        let viewport = self.viewport();
        self.change(
            |canvas| {
                edit::ungroup(canvas, &id, viewport);
            },
            window,
            cx,
        );
        self.select(None, window, cx);
    }

    pub(crate) fn move_into(
        &mut self,
        id: &str,
        group: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let viewport = self.viewport();
        let levels = self.levels_left();
        self.change(
            |canvas| {
                edit::move_into(canvas, id, group, viewport, levels);
            },
            window,
            cx,
        );
    }

    pub(crate) fn step_depth(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected.several() {
            let order = match forward {
                true => canvas::selection::Order::Forward,
                false => canvas::selection::Order::Backward,
            };
            return self.order_set(order, window, cx);
        }
        let Some(id) = self.selected.primary().map(str::to_string) else {
            return;
        };

        let viewport = self.viewport();
        self.change(
            |canvas| {
                let Some(parent) = edit::parent_frame(canvas, &id, viewport) else {
                    return;
                };
                let Some(siblings) = edit::siblings(&canvas.items, &id) else {
                    return;
                };
                let Some(index) = siblings.iter().position(|item| item.id == id) else {
                    return;
                };

                let depths = edit::depths(siblings, &parent);
                let Some(target) = edit::step_depth(&depths, index, forward) else {
                    return;
                };
                let z = edit::z_for_depth(&siblings[index], &parent, depths[index], target);

                if let Some(item) = canvas.find_mut(&id) {
                    item.place.position.z = z;
                }
            },
            window,
            cx,
        );
    }

    pub(crate) fn end_depth(&mut self, front: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.several() {
            let order = match front {
                true => canvas::selection::Order::Front,
                false => canvas::selection::Order::Back,
            };
            return self.order_set(order, window, cx);
        }
        let Some(id) = self.selected.primary().map(str::to_string) else {
            return;
        };

        let viewport = self.viewport();
        self.change(
            |canvas| {
                let Some(parent) = edit::parent_frame(canvas, &id, viewport) else {
                    return;
                };
                let Some(siblings) = edit::siblings(&canvas.items, &id) else {
                    return;
                };
                let Some(index) = siblings.iter().position(|item| item.id == id) else {
                    return;
                };

                let depths = edit::depths(siblings, &parent);
                let Some(target) = edit::end_depth(&depths, index, front) else {
                    return;
                };
                let z = edit::z_for_depth(&siblings[index], &parent, depths[index], target);

                if let Some(item) = canvas.find_mut(&id) {
                    item.place.position.z = z;
                }
            },
            window,
            cx,
        );
    }

    pub(crate) fn arrange_selected(
        &mut self,
        arrange: canvas::align::Arrange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected.several() {
            if let canvas::align::Arrange::Align(line) = arrange {
                self.align_set(line, window, cx);
            }
            return;
        }
        let Some(id) = self.selected.primary().map(str::to_string) else {
            return;
        };
        let Some(item) = self.config.canvas.find(&id).filter(|item| !item.locked) else {
            return;
        };

        let flat = self.is_flat(item, cx);
        let viewport = self.viewport();
        self.change(
            |canvas| {
                let Some(parent) = edit::parent_frame(canvas, &id, viewport) else {
                    return;
                };
                let stacked = edit::stack_of(canvas, &id);
                let Some(item) = canvas.find_mut(&id) else {
                    return;
                };
                if stacked.is_some_and(|stack| !canvas::align::free_in(arrange, stack)) {
                    return;
                }

                if let Some(place) =
                    canvas::align::arranged(&item.place, parent.size, parent.cell, flat, arrange)
                {
                    item.place = place;
                }
            },
            window,
            cx,
        );
    }

    fn nudge(&mut self, by: [f32; 2], window: &mut Window, cx: &mut Context<Self>) {
        let canvas = &self.config.canvas;
        let ids: Vec<String> = self
            .selected
            .ids()
            .iter()
            .filter(|id| canvas.find(id).is_some_and(|item| !item.locked))
            .cloned()
            .collect();
        if ids.is_empty() {
            return;
        }

        let viewport = self.viewport();
        self.change_keyed(
            Some("nudge"),
            |canvas| {
                for id in &ids {
                    let Some(parent) = edit::parent_frame(canvas, id, viewport) else {
                        continue;
                    };
                    if let Some(item) = canvas.find_mut(id) {
                        item.place.position = item.place.position.shifted(by, parent.size);
                    }
                }
            },
            window,
            cx,
        );
    }

    fn step_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.several() {
            return self.select(None, window, cx);
        }
        let parent = self.selected.primary().and_then(|id| {
            let mut path = edit::path_to(&self.config.canvas.items, id)?;
            path.pop();
            path.pop()
        });

        self.select(parent, window, cx);
    }
}

// ── Commands ──

#[derive(Debug, PartialEq)]
pub(crate) enum Hit {
    Grid,
    Command { id: String, action: String },
    Target { id: String, at: [f32; 2] },
    Nothing,
}

pub(crate) fn hit(shapes: &[Shape], canvas: &CanvasState, point: [f32; 2]) -> Hit {
    let front = shapes
        .iter()
        .rev()
        .filter(|shape| shape.kind != ShapeKind::Group && !shape.hidden)
        .filter(|shape| canvas.find(&shape.id).is_some_and(|item| item.visible))
        .find(|shape| {
            inside(&shape.corners, point)
                && shape
                    .pictures
                    .as_ref()
                    .is_none_or(|pictures| pictures.iter().any(|p| p.hits(point)))
        });
    let Some(front) = front else {
        return Hit::Nothing;
    };

    if front.kind == ShapeKind::Grid {
        return Hit::Grid;
    }

    let commanded = front
        .chain()
        .iter()
        .rev()
        .filter_map(|id| canvas.find(id))
        .find(|item| commands(item));
    if let Some(item) = commanded {
        return Hit::Command {
            id: item.id.clone(),
            action: item.action.clone(),
        };
    }

    let target = canvas
        .find(&front.id)
        .is_some_and(|item| matches!(item.content, Content::Target { .. }));
    match unit_point(&front.corners, point) {
        Some([x, y]) if target => Hit::Target {
            id: front.id.clone(),
            at: [x.clamp(0., 1.), y.clamp(0., 1.)],
        },
        _ => Hit::Nothing,
    }
}

pub(crate) fn button_name(button: MouseButton) -> &'static str {
    match button {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
        MouseButton::Navigate(NavigationDirection::Back) => "back",
        MouseButton::Navigate(NavigationDirection::Forward) => "forward",
    }
}

pub(crate) fn scroll_lines(delta: ScrollDelta) -> [f32; 2] {
    match delta {
        ScrollDelta::Lines(lines) => [lines.x, lines.y],
        ScrollDelta::Pixels(pixels) => [f32::from(pixels.x) / 20., f32::from(pixels.y) / 20.],
    }
}

pub(crate) fn commands(item: &CanvasItem) -> bool {
    keymap::dispatches(&item.action) && !matches!(item.content, Content::Grid { .. })
}

fn has_commands(canvas: &CanvasState) -> bool {
    let mut found = false;
    canvas.walk(&mut |item, _| found |= commands(item));
    found
}

impl CanvasPanel {
    fn click_layer(&self, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.entity().downgrade();
        let me_id = cx.entity_id();
        let pointing = self.pointing.clone();

        let clicks = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                if pointing.get() {
                    window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                }

                let (hover, moving) = (hitbox.clone(), me.clone());
                let pointing = pointing.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if !phase.bubble() {
                        return;
                    }

                    let local = local_point(event.position, bounds.origin);
                    let hovered = hover.is_hovered(window);
                    let (over, looked) = moving
                        .update(cx, |this, _| {
                            let hit = this.hit_over(hovered, local);
                            this.point_at(&hit, Pointer::Move);
                            (matches!(hit, Hit::Command { .. }), this.look_at(&hit))
                        })
                        .unwrap_or((false, false));
                    if over != pointing.get() || looked {
                        pointing.set(over);
                        cx.notify(me_id);
                    }
                });

                let (hover, down) = (hitbox.clone(), me.clone());
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if !phase.bubble() || !hover.is_hovered(window) {
                        return;
                    }

                    let local = local_point(event.position, bounds.origin);
                    let button = event.button;
                    down.update(cx, |this, cx| {
                        let hit = this.hit_at(local);
                        this.point_at(&hit, |at| Pointer::Down(at, button_name(button)));
                        if button != MouseButton::Left {
                            return;
                        }

                        this.pressed = match &hit {
                            Hit::Command { id, .. } => {
                                cx.stop_propagation();
                                Some(id.clone())
                            }
                            _ => None,
                        };
                        if this.look_at(&hit) {
                            cx.notify();
                        }
                    })
                    .ok();
                });

                let (hover, wheel) = (hitbox.clone(), me.clone());
                window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
                    if !phase.bubble() || !hover.is_hovered(window) {
                        return;
                    }

                    let local = local_point(event.position, bounds.origin);
                    let lines = scroll_lines(event.delta);
                    wheel
                        .update(cx, |this, _| {
                            let hit = this.hit_at(local);
                            this.point_at(&hit, |at| Pointer::Scroll(at, lines));
                        })
                        .ok();
                });

                let gone = me.clone();
                window.on_mouse_event(move |_: &gpui::MouseExitEvent, phase, _, cx| {
                    if !phase.bubble() {
                        return;
                    }

                    gone.update(cx, |this, cx| {
                        this.point_at(&Hit::Nothing, Pointer::Move);
                        if this.looks.clear(Instant::now()) {
                            cx.notify();
                        }
                    })
                    .ok();
                });

                let up = me.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if !phase.bubble() {
                        return;
                    }

                    let local = local_point(event.position, bounds.origin);
                    let over = hitbox.is_hovered(window);
                    let button = event.button;
                    up.update(cx, |this, cx| {
                        let hit = this.hit_over(over, local);
                        this.point_at(&hit, |at| Pointer::Up(at, button_name(button)));
                        if button != MouseButton::Left {
                            return;
                        }

                        let pressed = this.pressed.take();
                        if this.look_at(&hit) {
                            cx.notify();
                        }
                        if !over {
                            return;
                        }

                        // The id may be a stranger's: it only ever indexes the fixed command list.
                        if let Hit::Command { id, action } = this.hit_at(local)
                            && pressed.as_deref() == Some(id.as_str())
                        {
                            cx.stop_propagation();
                            keymap::dispatch(&action, window, cx);

                            if states::follows(&this.config.canvas) {
                                cx.defer_in(window, |this, window, cx| {
                                    this.recheck_states(window, cx)
                                });
                            }
                        }
                    })
                    .ok();
                });
            },
        );
        pinned(clicks).into_any_element()
    }

    fn hit_at(&self, local: [f32; 2]) -> Hit {
        hit(&self.shapes, &self.config.canvas, local)
    }

    fn hit_over(&self, hovered: bool, local: [f32; 2]) -> Hit {
        if hovered {
            self.hit_at(local)
        } else {
            Hit::Nothing
        }
    }

    fn point_at(&mut self, hit: &Hit, pointer: impl FnOnce([f32; 2]) -> Pointer) {
        let over = match hit {
            Hit::Target { id, at } => Some((id.as_str(), *at)),
            _ => None,
        };

        if self.hovered.as_deref() != over.map(|(id, _)| id) {
            if let Some(left) = self.hovered.take() {
                self.targets.point(&left, Pointer::Leave);
            }
            self.hovered = over.map(|(id, _)| id.to_string());
        }

        if let Some((id, at)) = over {
            self.targets.point(id, pointer(at));
        }
    }

    fn look_at(&mut self, hit: &Hit) -> bool {
        let over = match hit {
            Hit::Command { id, .. } => Some(id.as_str()),
            _ => None,
        };
        let over = over.filter(|id| self.config.canvas.find(id).is_some_and(canvas::looks::worn));

        self.looks
            .point(over, self.pressed.as_deref(), Instant::now())
    }

    pub(crate) fn text_error(&self, id: &str) -> Option<String> {
        text::line_of(&self.config.canvas.items, &self.bodies, id)
            .and_then(text::Line::error)
            .map(str::to_string)
    }
}

enum Begin {
    Move,
    Resize(Edges),
    Turn(usize),
}

struct TurnHandles {
    center: [f32; 2],
    ring: f32,
    right: [f32; 2],
    top: [f32; 2],
}

impl TurnHandles {
    fn of(shape: &Shape) -> TurnHandles {
        let c = &shape.corners;
        let mid = |a: [f32; 2], b: [f32; 2]| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
        let center = shape.center();
        let right = mid(c[1], c[2]);
        let top = mid(c[0], c[1]);

        let reach = (right[0] - center[0])
            .hypot(right[1] - center[1])
            .min((top[0] - center[0]).hypot(top[1] - center[1]));

        TurnHandles {
            center,
            ring: (reach * 0.5).clamp(14., 64.),
            right,
            top,
        }
    }
}

fn edge_band(bounds: Bounds<Pixels>, at: Point<Pixels>, left: bool) -> bool {
    let [x, y] = local_point(at, bounds.origin);
    let width = f32::from(bounds.size.width);
    let middle = f32::from(bounds.size.height) / 2.;

    let near = if left {
        x <= EDGE_REACH
    } else {
        x >= width - EDGE_REACH
    };
    near && (y - middle).abs() <= EDGE_BAND / 2.
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Inset {
    origin: Point<Pixels>,
    spare: Size<Pixels>,
}

impl Inset {
    fn between(view: Bounds<Pixels>, stage: Bounds<Pixels>) -> Inset {
        Inset {
            origin: stage.origin - view.origin,
            spare: view.size - stage.size,
        }
    }
}

fn laid_out(
    painted: Bounds<Pixels>,
    view: Option<Bounds<Pixels>>,
    inset: Option<Inset>,
) -> Bounds<Pixels> {
    let (Some(view), Some(inset)) = (view, inset) else {
        return painted;
    };

    let size = view.size - inset.spare;
    Bounds {
        origin: view.origin + inset.origin,
        size: Size {
            width: size.width.max(px(0.)),
            height: size.height.max(px(0.)),
        },
    }
}

fn pinned<E: Styled>(element: E) -> E {
    element.absolute().top_0().left_0().size_full()
}

fn local_point(position: Point<Pixels>, origin: Point<Pixels>) -> [f32; 2] {
    [
        f32::from(position.x - origin.x),
        f32::from(position.y - origin.y),
    ]
}

fn at_origin(p: [f32; 2], origin: Point<Pixels>) -> Point<Pixels> {
    point(origin.x + px(p[0]), origin.y + px(p[1]))
}

fn stroke(points: &[Point<Pixels>], width: f32, color: Rgba, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(width));
    path.add_polygon(points, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn disc(center: Point<Pixels>, radius: f32, color: Rgba, window: &mut Window) {
    let points: Vec<Point<Pixels>> = (0..16)
        .map(|ix| {
            let a = ix as f32 / 16. * std::f32::consts::TAU;
            point(
                center.x + px(radius * a.cos()),
                center.y + px(radius * a.sin()),
            )
        })
        .collect();

    let mut path = PathBuilder::fill();
    path.add_polygon(&points, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn paint_outline(shape: &Shape, origin: Point<Pixels>, window: &mut Window) {
    let color = if shape.locked {
        palette::text_faint()
    } else {
        palette::accent()
    };
    let points = shape.corners.map(|p| at_origin(p, origin));
    stroke(&points, 1.5, color, window);
}

fn paint_turn_handles(shape: &Shape, origin: Point<Pixels>, window: &mut Window) {
    let handles = TurnHandles::of(shape);
    let accent = palette::accent();

    let ring: Vec<Point<Pixels>> = (0..48)
        .map(|ix| {
            let a = ix as f32 / 48. * std::f32::consts::TAU;
            at_origin(
                [
                    handles.center[0] + handles.ring * a.cos(),
                    handles.center[1] + handles.ring * a.sin(),
                ],
                origin,
            )
        })
        .collect();
    stroke(&ring, 2., accent, window);

    for grip in [handles.right, handles.top] {
        disc(at_origin(grip, origin), 6., palette::bg_panel(), window);
        disc(at_origin(grip, origin), 4.5, accent, window);
    }
}

const TARGET_PIXELS: [u32; 2] = [1280, 720];
const TARGET_UNITS: [f32; 2] = [640., 360.];

pub(crate) fn target_choices(
    renderers: &[rox_services::renderers::Renderer],
) -> Vec<(String, String)> {
    renderers
        .iter()
        .map(|renderer| {
            (
                target::owner_of(&renderer.id),
                target::renderer_label(renderer),
            )
        })
        .collect()
}

pub(crate) const RENDERERS_PAGE: &str = "settings-page-renderers";

pub(crate) fn suggests_rest(owner: &str) -> bool {
    suggests_rest_in(owner, &rox_services::renderers::all())
}

pub(crate) fn suggests_rest_in(
    owner: &str,
    renderers: &[rox_services::renderers::Renderer],
) -> bool {
    target::renderer_id(owner).is_some_and(|id| {
        renderers
            .iter()
            .any(|renderer| renderer.id == id && renderer.rests)
    })
}

pub(crate) fn image_assets() -> Vec<(String, String)> {
    assets::all()
        .into_iter()
        .filter(|asset| asset.kind == AssetKind::Image)
        .map(|asset| (asset.id, asset.file))
        .collect()
}

fn is_object_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(rox_core::settings::roxo::EXT))
}

/// Only images, so a font or a clip can't come in through here.
async fn stage_image(path: PathBuf) -> Result<assets::Staged, String> {
    let file = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if assets::kind_for(&file) != Some(AssetKind::Image) {
        return Err(rox_i18n::t!("canvas-add-image-not-image").to_string());
    }

    assets::stage(&path, u64::MAX)
}

fn empty_dock() -> Value {
    let tabs = PanelState {
        panel_name: "TabPanel".to_string(),
        children: Vec::new(),
        info: PanelInfo::tabs(0),
    };
    let root = PanelState {
        panel_name: "StackPanel".to_string(),
        children: vec![tabs],
        info: PanelInfo::stack(Vec::new(), Axis::Vertical),
    };

    serde_json::to_value(DockAreaState {
        version: Some(LAYOUT_VERSION),
        center: root,
        ..DockAreaState::default()
    })
    .unwrap_or(Value::Null)
}

impl PanelSettings for CanvasPanel {
    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn chrome(&self) -> &PanelChrome {
        &self.config.chrome
    }

    fn chrome_mut(&mut self) -> &mut PanelChrome {
        &mut self.config.chrome
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.config.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }
}

impl SignalHost for CanvasPanel {
    fn hub(&self) -> &Arc<SignalHub> {
        &self.state.signals
    }

    fn routes(&self) -> &[Route] {
        &self.config.routes
    }

    fn signal_ui(&self) -> &SignalUi {
        &self.signal_ui
    }

    fn signal_ui_mut(&mut self) -> &mut SignalUi {
        &mut self.signal_ui
    }

    fn value_edit(&self) -> &ValueEdit {
        self.inspector.value_edit()
    }
}

impl RouteHost for CanvasPanel {
    fn routes_mut(&mut self) -> &mut Vec<Route> {
        &mut self.config.routes
    }

    fn span_lines(&self, target: &str) -> Option<(SharedString, SharedString)> {
        routes::sways(target).then(|| {
            (
                rox_i18n::t!("canvas-route-sway-quiet"),
                rox_i18n::t!("canvas-route-sway-loud"),
            )
        })
    }

    fn has_clock(&self) -> bool {
        true
    }

    fn signed(&self, target: &str) -> bool {
        routes::sways(target)
    }
}

impl EventEmitter<PanelEvent> for CanvasPanel {}

impl Focusable for CanvasPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for CanvasPanel {
    fn panel_name(&self) -> &'static str {
        PANEL_NAME
    }

    fn open_settings(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        panel_settings::open(cx.entity(), cx);
    }

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("canvas-panel-title"),
        )
    }

    fn tab_name(&self, _cx: &App) -> Option<SharedString> {
        self.config.chrome.title.clone().map(SharedString::from)
    }

    fn locked(&self, _cx: &App) -> bool {
        self.config.chrome.locked
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn accepts_drop(&self, cx: &App) -> bool {
        let Some(at) = self.pointer.get() else {
            return false;
        };

        self.grids()
            .iter()
            .any(|area| area.read(cx).accepts_drop_at(at, cx))
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<Pixels> {
        panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
    }

    fn max_size(&self, cx: &App) -> gpui::Size<Pixels> {
        panel::chrome_max_size(&self.config.chrome, self.min_size(cx))
    }

    fn dump(&self, cx: &App) -> PanelState {
        state_of(&self.saved(cx))
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self.menu = None;
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab_panel = None;

        // A new window draws the canvas before the click returns, so no menu may be held here.
        self.menu = None;

        self.images.clear(window);

        match rox_dock::panel_moving() {
            true => self.targets.carry(window, cx),
            false => self.targets.clear(window, cx),
        }

        for view in self.textures.values() {
            view.update(cx, |view, cx| view.release(window, cx));
        }
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        panel_tail(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            self.state.clone(),
            window,
            cx,
        )
    }
}

fn panel_tail(
    menu: PopupMenu,
    panel: &Entity<CanvasPanel>,
    tab_panel: Option<WeakEntity<TabPanel>>,
    state: AppState,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let menu = panel_settings::rename_item(menu, panel, tab_panel.clone(), window, cx);
    let menu = panel_settings::settings_item(menu, panel, cx);
    panel::popout_item(menu, panel, tab_panel, state, window)
}

impl Render for CanvasPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.images.follow_store(window);
        self.window = Some(window.window_handle());
        self.targets.arrive(window);

        let design = !self.config.chrome.controls_hidden();
        if design != self.design {
            self.design = design;
            self.pointing.set(false);
            self.pressed = None;
            self.looks.clear(Instant::now());
            if let Some(id) = self.hovered.take() {
                self.targets.point(&id, Pointer::Leave);
            }
            if !design {
                self.gesture = None;
                self.pending = None;
                self.menu = None;
            }
        }

        self.absorb_route_edits(window, cx);
        if self.focus.contains_focused(window, cx) {
            objects::note_focused(cx.entity_id());
        }

        let chrome = self.config.chrome.clone();
        let body = self.body(window, cx);
        panel::themed(&chrome, move || body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

        let info: PanelInfo =
            serde_json::from_value(canvas[0]["info"].clone()).expect("info parses");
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
        }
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
}
