//! Design mode's color picker. While its keys are held, or after its menu row, the part of a
//! panel under the pointer is outlined and named with the color roles that draw it, and a click
//! opens that panel's settings on them.
//!
//! It reads what the window painted, so a panel does nothing to be covered: [`palette::trace`]
//! says which role a painted color came from, and [`probe`] which panel drew there. Colors that
//! no role had a part in, such as a cover's own, are said to be just that.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use gpui::{
    AnyElement, App, BorderStyle, Bounds, CursorStyle, Decorations, DispatchPhase, EntityId,
    Global, Hitbox, HitboxBehavior, Hsla, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Painted, PaintedKind, Pixels, Point, ShapedLine, SharedString, Size,
    Subscription, TextRun, TransformationMatrix, Window, WindowId, canvas, div, fill, point,
    prelude::*, px, quad, size,
};

use rox_core::settings;
use rox_design::assets::icons;
use rox_design::palette::{self, ROLES, Sources};
use rox_design::tokens;
use rox_dock::PanelView;
use rox_panel_kit::display_name;
use rox_panel_kit::ui::role_label;

use crate::actions::PickColor;
use crate::panel_settings;

/// The app settings' page and section that hold its colors.
const APP_PAGE: &str = "settings-page-appearance";
pub const APP_COLORS: &str = "app-colors";

/// Over every other deferred draw in the window.
const PRIORITY: usize = 1 << 16;

static HELD: RwLock<Vec<Modifiers>> = RwLock::new(Vec::new());

/// The keys that bring the picker out while they're held, from the keymap.
pub fn set_held(held: Vec<Modifiers>) {
    *HELD.write().unwrap_or_else(PoisonError::into_inner) = held;
}

fn held(modifiers: Modifiers) -> bool {
    HELD.read()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(&modifiers)
}

#[derive(Default)]
struct Picker {
    window: Option<WindowId>,
    /// Brought out from a menu, so it stays without its keys until a click or Escape.
    stays: bool,
    /// Its keys are still down from a pick that's over. They do nothing until they're let go.
    spent: bool,
    /// Some of its keys are still down, so what's left of them isn't a press of its own.
    trailing: bool,
    /// The press the picker took, whose release is its own as well.
    pressed: bool,
    clicked: bool,
    app_roles: u32,
    probes: HashMap<(WindowId, EntityId), Hitbox>,
    _escape: Option<Subscription>,
}

impl Global for Picker {}

fn window_id(window: &Window) -> WindowId {
    window.window_handle().window_id()
}

fn out(window: &Window, cx: &App) -> bool {
    cx.try_global::<Picker>()
        .is_some_and(|picker| picker.window == Some(window_id(window)))
}

/// Whether the modifiers held belong to the picker, so nothing else should read a tap or a hold
/// of Alt into them.
pub fn takes_modifiers(modifiers: Modifiers, cx: &mut App) -> bool {
    if !settings::design_mode() {
        return false;
    }

    let held = held(modifiers);
    let picker = cx.default_global::<Picker>();
    if held {
        picker.trailing = true;
    }

    let taken = picker.trailing;
    if !modifiers.modified() {
        picker.trailing = false;
    }
    taken
}

pub fn holds_modifiers(cx: &App) -> bool {
    cx.try_global::<Picker>()
        .is_some_and(|picker| picker.trailing || picker.window.is_some())
}

/// Brings the picker out until the next click, or puts it away.
pub fn pick(window: &mut Window, cx: &mut App) {
    if !settings::design_mode() {
        return;
    }
    if out(window, cx) {
        return stop(window, cx);
    }

    start(window, cx);
    cx.default_global::<Picker>().stays = true;
}

fn start(window: &mut Window, cx: &mut App) {
    let id = window_id(window);
    let escape = cx.intercept_keystrokes(move |event, window, cx| {
        if event.keystroke.key == "escape" && window_id(window) == id && out(window, cx) {
            stop(window, cx);
            cx.stop_propagation();
        }
    });

    let picker = cx.default_global::<Picker>();
    *picker = Picker {
        window: Some(id),
        trailing: picker.trailing,
        _escape: Some(escape),
        ..Default::default()
    };

    rox_dock::set_picking(true, cx);
    palette::trace(true, cx);
    window.refresh();
}

pub fn stop(window: &mut Window, cx: &mut App) {
    if !out(window, cx) {
        return;
    }
    put_away(held(window.modifiers()), cx);
    window.refresh();
}

fn put_away(spent: bool, cx: &mut App) {
    let picker = cx.default_global::<Picker>();
    *picker = Picker {
        spent,
        trailing: picker.trailing,
        ..Default::default()
    };

    rox_dock::set_picking(false, cx);
    palette::trace(false, cx);
}

/// Brings the picker out or puts it away as its keys go down and up. The pointer's events carry
/// the modifiers as well, which covers keys let go while another window had the keyboard.
fn follow_keys(window: &mut Window, cx: &mut App) {
    let id = window_id(window);
    let down = held(window.modifiers());
    let dragging = cx.has_active_drag();

    let picker = cx.default_global::<Picker>();
    if !down {
        picker.spent = false;
    }
    let (at, spent) = (picker.window, picker.spent);
    let keeps = at == Some(id) && (picker.stays || picker.pressed);

    let wanted = keeps || (down && !spent && !dragging);
    match (at == Some(id), wanted) {
        (false, true) => start(window, cx),

        (true, false) => {
            put_away(false, cx);
            window.refresh();
        }

        _ => {
            let gone = at.is_some_and(|at| {
                at != id && !cx.windows().iter().any(|open| open.window_id() == at)
            });
            if gone {
                put_away(false, cx);
            }
        }
    }
}

/// Notes where the view being drawn is, for a panel's root to call as it's placed.
pub(crate) fn probe(bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    if !rox_dock::picking() {
        return;
    }

    let view = window.current_view();
    let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
    cx.default_global::<Picker>()
        .probes
        .insert((window_id(window), view), hitbox);
}

/// A window's body with the picker over it. Outside design mode the body comes back as it was.
pub fn over(body: AnyElement, window: &mut Window, cx: &mut App) -> AnyElement {
    let out = out(window, cx);
    if !settings::design_mode() {
        if out {
            window.defer(cx, stop);
        }
        return body;
    }

    div()
        .size_full()
        .relative()
        .on_modifiers_changed(|_, window, cx| follow_keys(window, cx))
        .on_action(|_: &PickColor, window, cx| pick(window, cx))
        .child(guard())
        .child(body)
        .when(out, |d| d.child(layer()))
        .into_any_element()
}

/// Takes presses before the body does. Capture runs in paint order, so this goes in first.
fn guard() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |_, _, window, _| {
            let view = window.current_view();

            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                follow_keys(window, cx);
                if out(window, cx) {
                    cx.notify(view);
                }
            });

            window.on_mouse_event(|event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || !out(window, cx) {
                    return;
                }
                cx.stop_propagation();

                match event.button {
                    MouseButton::Left => cx.default_global::<Picker>().pressed = true,

                    MouseButton::Right => stop(window, cx),

                    _ => {}
                }
            });

            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || !out(window, cx) {
                    return;
                }

                // A release whose press came before the picker still ends what it started.
                let picker = cx.default_global::<Picker>();
                if event.button == MouseButton::Left && std::mem::take(&mut picker.pressed) {
                    picker.clicked = true;
                    cx.stop_propagation();
                    cx.notify(view);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Drawn last, when everything it reads back is painted.
fn layer() -> impl IntoElement {
    palette::deferred(
        canvas(
            // What's under it draws as it does at rest, and still scrolls.
            |bounds, window, _| {
                window.insert_hitbox(bounds, HitboxBehavior::BlockMouseExceptScroll)
            },
            |_, hitbox, window, cx| {
                window.set_cursor_style(CursorStyle::Crosshair, &hitbox);

                let found = look(window, cx);
                if std::mem::take(&mut cx.default_global::<Picker>().clicked) {
                    window.defer(cx, move |window, cx| {
                        // The panels are forgotten with the picker, so this one is looked up
                        // first.
                        let row = found.and_then(|found| found.rows.into_iter().next());
                        let panel = row
                            .as_ref()
                            .and_then(|row| rox_dock::shown_panel(row.panel?, cx));
                        stop(window, cx);

                        if let Some(row) = row {
                            open(&row, panel, window, cx);
                        }
                    });
                    return;
                }

                if let Some(found) = found {
                    draw(&found, window, cx);
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    )
    .with_priority(PRIORITY)
}

/// What a color does where it's drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    Text,
    Background,
    Border,
    Line,
    Shape,
    Picture,
    Shader,
}

impl Use {
    fn label(self) -> SharedString {
        match self {
            Use::Text => rox_i18n::t!("picker-text"),
            Use::Background => rox_i18n::t!("picker-background"),
            Use::Border => rox_i18n::t!("picker-border"),
            Use::Line => rox_i18n::t!("picker-line"),
            Use::Shape => rox_i18n::t!("picker-shape"),
            Use::Picture => rox_i18n::t!("picker-picture"),
            Use::Shader => rox_i18n::t!("picker-shader"),
        }
    }

    /// Stands where the swatch would, for pixels that aren't a color of their own.
    fn icon(self) -> &'static str {
        match self {
            Use::Shader => icons::BLEND,
            _ => icons::IMAGE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Paint {
    used: Use,
    /// None for pixels that aren't a color of their own.
    color: Option<Hsla>,
    /// Where it was drawn, which tells whose it is.
    place: Bounds<Pixels>,
}

/// The part under the pointer. The first paint is what the pointer is on.
#[derive(Debug)]
struct Part {
    bounds: Bounds<Pixels>,
    paints: Vec<Paint>,
}

const CLEAR: f32 = 0.02;
const SOLID: f32 = 0.99;

/// A line this thin is taken as a divider, and is caught a little off it.
const THIN: Pixels = px(4.);
const REACH: Pixels = px(3.);

/// A box up to this size is one thing with its text and border: a button, a chip, a field. A
/// list's row is wider, and its cells are parts of their own.
const SMALL_WIDTH: Pixels = px(360.);
const SMALL_HEIGHT: Pixels = px(48.);

fn thin(bounds: &Bounds<Pixels>) -> bool {
    bounds.size.width < THIN || bounds.size.height < THIN
}

fn shows(color: &Hsla) -> bool {
    color.a > CLEAR
}

fn same_place(a: &Bounds<Pixels>, b: &Bounds<Pixels>) -> bool {
    holds(a, b) && holds(b, a)
}

fn holds(outer: &Bounds<Pixels>, inner: &Bounds<Pixels>) -> bool {
    let slack = px(0.75);
    inner.left() >= outer.left() - slack
        && inner.top() >= outer.top() - slack
        && inner.right() <= outer.right() + slack
        && inner.bottom() <= outer.bottom() + slack
}

fn has_border(item: &Painted) -> bool {
    match &item.kind {
        PaintedKind::Fill {
            border,
            border_widths: w,
            ..
        } => {
            shows(border)
                && [w.top, w.right, w.bottom, w.left]
                    .iter()
                    .any(|w| *w > px(0.))
        }

        _ => false,
    }
}

fn on_border(item: &Painted, at: Point<Pixels>) -> bool {
    let PaintedKind::Fill {
        border_widths: widths,
        ..
    } = &item.kind
    else {
        return false;
    };
    if !has_border(item) || !item.visible.dilate(px(1.)).contains(&at) {
        return false;
    }

    let near = |width: Pixels, off: Pixels| width > px(0.) && off <= width.max(REACH);
    near(widths.top, at.y - item.bounds.top())
        || near(widths.bottom, item.bounds.bottom() - at.y)
        || near(widths.left, at.x - item.bounds.left())
        || near(widths.right, item.bounds.right() - at.x)
}

fn in_triangle(at: Point<Pixels>, [a, b, c]: &[Point<Pixels>; 3]) -> bool {
    let side = |p: &Point<Pixels>, q: &Point<Pixels>| {
        f32::from(q.x - p.x) * f32::from(at.y - p.y) - f32::from(q.y - p.y) * f32::from(at.x - p.x)
    };
    let sides = [side(a, b), side(b, c), side(c, a)];

    sides.iter().all(|side| *side >= 0.) || sides.iter().all(|side| *side <= 0.)
}

/// What of `item` the pointer is on.
fn hit(item: &Painted, at: Point<Pixels>) -> Option<Paint> {
    let paint = |used, color| {
        Some(Paint {
            used,
            color,
            place: item.visible,
        })
    };
    let inside = item.visible.contains(&at);

    match &item.kind {
        PaintedKind::Glyph(color) => {
            (shows(color) && item.visible.dilate(REACH).contains(&at)).then_some(())?;
            paint(Use::Text, Some(*color))
        }

        PaintedKind::Line(color) => {
            (shows(color) && item.visible.dilate(REACH).contains(&at)).then_some(())?;
            paint(Use::Line, Some(*color))
        }

        PaintedKind::Path(colors, triangles) => {
            let color = colors.iter().find(|color| shows(color))?;
            (inside && triangles.iter().any(|corners| in_triangle(at, corners))).then_some(())?;
            paint(Use::Shape, Some(*color))
        }

        PaintedKind::Fill {
            background, border, ..
        } => {
            if on_border(item, at) {
                return paint(Use::Border, Some(*border));
            }

            let color = background.iter().find(|color| shows(color))?;
            if thin(&item.visible) {
                item.visible.dilate(REACH).contains(&at).then_some(())?;
                return paint(Use::Line, Some(*color));
            }

            inside.then_some(())?;
            paint(Use::Background, Some(*color))
        }

        PaintedKind::Picture => {
            inside.then_some(())?;
            paint(Use::Picture, None)
        }

        PaintedKind::Shader => {
            inside.then_some(())?;
            paint(Use::Shader, None)
        }
    }
}

/// The line of text a glyph is in: the glyphs of its color beside it, up to a gap wider than a
/// space.
fn text_run(items: &[Painted], glyph: &Painted, color: Hsla) -> Bounds<Pixels> {
    let mut run = glyph.visible;

    loop {
        let gap = (run.size.height * 0.75).max(px(8.));
        let reach = Bounds::from_corners(
            point(run.left() - gap, run.top()),
            point(run.right() + gap, run.bottom()),
        );
        let grown = items
            .iter()
            .filter(|item| matches!(item.kind, PaintedKind::Glyph(own) if own == color))
            .filter(|item| item.visible.intersects(&reach))
            .fold(run, |run, item| run.union(&item.visible));

        if grown == run {
            return run;
        }
        run = grown;
    }
}

fn part_at(items: &[Painted], at: Point<Pixels>) -> Option<Part> {
    let mut hits = items
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(ix, item)| hit(item, at).map(|paint| (ix, paint)));

    let (top, first) = hits.next()?;
    let mut paints = vec![first];

    // The ground under it, down to the first one nothing shows through.
    let solid = |paint: &Paint| {
        matches!(paint.used, Use::Picture | Use::Shader)
            || (paint.used == Use::Background && paint.color.is_some_and(|c| c.a >= SOLID))
    };
    let mut ground = (first.used == Use::Background).then_some(top);
    if !solid(&first) {
        for (ix, paint) in hits {
            if !matches!(paint.used, Use::Background | Use::Picture | Use::Shader) {
                continue;
            }
            ground.get_or_insert(ix);
            add(&mut paints, paint);
            if solid(&paint) {
                break;
            }
        }
    }

    // A small box is named whole, whichever bit of it the pointer is on.
    let small = ground.map(|ix| (ix, &items[ix])).filter(|(_, item)| {
        let size = item.visible.size;
        size.width <= SMALL_WIDTH && size.height <= SMALL_HEIGHT
    });
    if let Some((ix, item)) = small {
        for edge in items.iter().filter(|edge| has_border(edge)) {
            if let PaintedKind::Fill { border, .. } = &edge.kind
                && same_place(&edge.bounds, &item.bounds)
            {
                add(
                    &mut paints,
                    Paint {
                        used: Use::Border,
                        color: Some(*border),
                        place: edge.visible,
                    },
                );
            }
        }

        if first.used != Use::Text {
            let inside = items[ix..]
                .iter()
                .filter(|glyph| holds(&item.visible, &glyph.visible));
            for glyph in inside {
                if let PaintedKind::Glyph(color) = &glyph.kind
                    && shows(color)
                {
                    add(
                        &mut paints,
                        Paint {
                            used: Use::Text,
                            color: Some(*color),
                            place: glyph.visible,
                        },
                    );
                }
            }
        }
    }

    let bounds = match (first.used, first.color) {
        (Use::Text, Some(color)) => text_run(items, &items[top], color).dilate(px(2.)),
        _ => first.place,
    };
    Some(Part { bounds, paints })
}

/// Text in more colors than this is a list in a small box, not the box's own label.
const PAINTS_MAX: usize = 6;

fn add(paints: &mut Vec<Paint>, paint: Paint) {
    let known = paints
        .iter()
        .any(|held| held.used == paint.used && held.color == paint.color);
    if !known && paints.len() < PAINTS_MAX {
        paints.push(paint);
    }
}

struct Row {
    used: Use,
    color: Option<Hsla>,
    sources: Option<Sources>,
    panel: Option<EntityId>,
}

struct Found {
    bounds: Bounds<Pixels>,
    rows: Vec<Row>,
}

fn look(window: &Window, cx: &App) -> Option<Found> {
    let at = window.mouse_position();
    let items: Vec<Painted> = window.painted().collect();
    let part = part_at(&items, at)?;

    // Innermost first. A panel holds what it drew, so a ground that reaches past it is its host's.
    let here = window_id(window);
    let mut panels: Vec<(usize, EntityId, Bounds<Pixels>)> = cx
        .try_global::<Picker>()?
        .probes
        .iter()
        .filter(|((window, _), _)| *window == here)
        .filter_map(|((_, view), hitbox)| {
            let bounds = hitbox.bounds.intersect(&hitbox.content_mask.bounds);
            Some((window.hit_depth(hitbox.id)?, *view, bounds))
        })
        .collect();
    panels.sort_by_key(|(depth, ..)| *depth);
    let owner = |place: &Bounds<Pixels>| {
        panels
            .iter()
            .find(|(_, _, bounds)| holds(bounds, place))
            .map(|(_, view, _)| *view)
    };

    let mut rows: Vec<Row> = Vec::new();
    for paint in &part.paints {
        let row = Row {
            used: paint.used,
            color: paint.color,
            sources: paint.color.and_then(palette::sources),
            panel: owner(&paint.place),
        };

        // What a host paints under a panel's own ground says nothing about the panel.
        let elsewhere = rows.first().is_some_and(|first| first.panel != row.panel);
        let grounded = rows.iter().any(|row| row.used == Use::Background);
        if row.used == Use::Background && elsewhere && grounded {
            continue;
        }
        rows.push(row);
    }

    Some(Found {
        bounds: part.bounds,
        rows,
    })
}

fn open(row: &Row, panel: Option<Arc<dyn PanelView>>, window: &mut Window, cx: &mut App) {
    let sources = row.sources.unwrap_or_default();

    // The app's own colors are set in the app's settings, wherever they're drawn.
    let app = sources.panel == 0 && sources.app != 0;
    match panel {
        Some(panel) if !app => {
            panel_settings::request_roles(panel.view().entity_id(), sources.panel, cx);
            panel.open_settings(window, cx);
        }

        _ => {
            cx.default_global::<Picker>().app_roles = sources.panel | sources.app;
            panel_settings::open_app_section(APP_PAGE, APP_COLORS, window, cx)
        }
    }
}

/// The roles to mark in the app's settings for the pick that opened them.
pub fn take_app_roles(cx: &mut App) -> u32 {
    std::mem::take(&mut cx.default_global::<Picker>().app_roles)
}

fn panel_label(view: Option<EntityId>, cx: &App) -> SharedString {
    let Some(panel) = view.and_then(|view| rox_dock::shown_panel(view, cx)) else {
        return rox_i18n::t!("picker-window");
    };

    panel
        .tab_name(cx)
        .unwrap_or_else(|| display_name(panel.panel_name(cx)).into())
}

fn row_text(row: &Row, panel: Option<EntityId>, cx: &App) -> SharedString {
    let part = row.used.label();
    if row.color.is_none() {
        return part;
    }

    let names = |mask: u32| Sources::roles(mask).map(|ix| role_label(ROLES[ix].name));
    let sources = row.sources.unwrap_or_default();
    let mut roles: Vec<SharedString> = names(sources.panel).collect();
    roles.extend(names(sources.app).map(|role| match row.panel {
        Some(_) => rox_i18n::t!("picker-app-role", role = role.to_string()),
        None => role,
    }));

    let roles = match roles.is_empty() {
        true => rox_i18n::t!("picker-no-role"),
        false => SharedString::from(
            roles
                .iter()
                .map(SharedString::as_ref)
                .collect::<Vec<_>>()
                .join(" + "),
        ),
    };
    match row.panel == panel {
        true => rox_i18n::t!(
            "picker-row",
            part = part.to_string(),
            roles = roles.to_string()
        ),
        false => rox_i18n::t!(
            "picker-row-elsewhere",
            part = part.to_string(),
            roles = roles.to_string(),
            panel = panel_label(row.panel, cx).to_string()
        ),
    }
}

/// Where a card of `card` goes: beside `part` and clear of it, on the first side with room, so it
/// keeps its side while the pointer moves within the part. A part that leaves no room around it,
/// a panel's own ground, gets it off the pointer instead.
fn card_origin(
    part: Bounds<Pixels>,
    card: Size<Pixels>,
    at: Point<Pixels>,
    screen: Size<Pixels>,
) -> Point<Pixels> {
    let fit = |start: Pixels, length: Pixels, end: Pixels| {
        start
            .min(end - length - EDGE)
            .max(EDGE.min(end - length).max(px(0.)))
    };
    let across = fit(at.x - PAD, card.width, screen.width);
    let down = fit(at.y - PAD, card.height, screen.height);

    let sides = [
        (at.y - part.bottom(), point(across, part.bottom() + GAP)),
        (
            part.top() - at.y,
            point(across, part.top() - GAP - card.height),
        ),
        (at.x - part.right(), point(part.right() + GAP, down)),
        (
            part.left() - at.x,
            point(part.left() - GAP - card.width, down),
        ),
    ];
    let clear = sides
        .into_iter()
        .filter(|(off, _)| -*off < NEAR)
        .find(|(_, origin)| {
            origin.x >= px(0.)
                && origin.y >= px(0.)
                && origin.x + card.width <= screen.width
                && origin.y + card.height <= screen.height
        });
    if let Some((_, origin)) = clear {
        return origin;
    }

    let beside = |at: Pixels, length: Pixels, end: Pixels| match at + OFF_POINTER + length <= end {
        true => at + OFF_POINTER,
        false => fit(at - OFF_POINTER - length, length, end),
    };
    point(
        beside(at.x, card.width, screen.width),
        beside(at.y, card.height, screen.height),
    )
}

const EDGE: Pixels = px(4.);
const GAP: Pixels = px(6.);

/// How far from the pointer the card may land to stay clear of the part.
const NEAR: Pixels = px(120.);

const PAD: Pixels = px(8.);
const SWATCH: Pixels = px(10.);
const ICON: Pixels = px(12.);
const OFF_POINTER: Pixels = px(16.);

/// The window without the margin it draws its own shadow in.
fn frame(window: &Window) -> Bounds<Pixels> {
    let whole = Bounds {
        origin: Point::default(),
        size: window.viewport_size(),
    };
    let Decorations::Client { tiling } = window.window_decorations() else {
        return whole;
    };

    let inset = window.client_inset().unwrap_or_default();
    let margin = |tiled: bool| if tiled { px(0.) } else { inset };
    Bounds::from_corners(
        point(margin(tiling.left), margin(tiling.top)),
        point(
            whole.right() - margin(tiling.right),
            whole.bottom() - margin(tiling.bottom),
        ),
    )
}

fn draw(found: &Found, window: &mut Window, cx: &mut App) {
    let screen = Bounds {
        origin: Point::default(),
        size: window.viewport_size(),
    };

    // An accent line alone would vanish on a part drawn in the accent.
    let outline = found.bounds.intersect(&screen);
    let line = |bounds: Bounds<Pixels>, width: Pixels, color: Hsla| {
        quad(
            bounds,
            px(2.),
            gpui::transparent_black(),
            width,
            color,
            BorderStyle::Solid,
        )
    };
    window.paint_quad(line(
        outline.dilate(px(2.)).intersect(&screen),
        px(4.),
        palette::alpha(palette::text_on(palette::bg_root_solid()), 0xb0).into(),
    ));
    window.paint_quad(line(
        outline.dilate(px(1.)).intersect(&screen.dilate(px(-1.))),
        px(2.),
        palette::accent().into(),
    ));

    let panel = found.rows.first().and_then(|row| row.panel);
    let font = gpui::font(settings::app_font());
    let shape = |text: SharedString, color: Hsla, window: &mut Window| -> ShapedLine {
        let run = TextRun {
            len: text.len(),
            font: font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window
            .text_system()
            .shape_line(text, palette::scaled_px(12.), &[run], None)
    };

    let head = shape(
        panel_label(panel, cx),
        palette::text_muted_opaque().into(),
        window,
    );
    let rows: Vec<(Use, Option<Hsla>, ShapedLine)> = found
        .rows
        .iter()
        .enumerate()
        .map(|(ix, row)| {
            let color = match ix {
                0 => palette::text_bright(),
                _ => palette::text(),
            };
            let text = row_text(row, panel, cx);
            (row.used, row.color, shape(text, color.into(), window))
        })
        .collect();

    let line_height = palette::scaled_px(18.);
    let widest = rows
        .iter()
        .map(|(_, _, text)| text.width + SWATCH + px(6.))
        .fold(head.width, |widest, width| widest.max(width));
    let card = size(
        widest + PAD * 2.,
        line_height * (rows.len() + 1) as f32 + PAD * 2.,
    );

    let frame = frame(window);
    let card = Bounds {
        origin: frame.origin
            + card_origin(
                outline - frame.origin,
                card,
                window.mouse_position() - frame.origin,
                frame.size,
            ),
        size: card,
    };
    window.paint_quad(quad(
        card,
        tokens::RADIUS,
        palette::bg_menu_opaque(),
        px(1.),
        palette::border(),
        BorderStyle::Solid,
    ));

    let left = card.left() + PAD;
    let mut top = card.top() + PAD;
    head.paint(point(left, top), line_height, window, cx).ok();
    for (used, color, text) in rows {
        top += line_height;

        if let Some(color) = color {
            let swatch = Bounds {
                origin: point(left, top + (line_height - SWATCH) / 2.),
                size: size(SWATCH, SWATCH),
            };
            window.paint_quad(fill(swatch, color).corner_radii(px(2.)));
            window.paint_quad(line(swatch, px(1.), palette::text_faint().into()));
        } else {
            let icon = Bounds {
                origin: point(left - (ICON - SWATCH) / 2., top + (line_height - ICON) / 2.),
                size: size(ICON, ICON),
            };
            window
                .paint_svg(
                    icon,
                    used.icon().into(),
                    TransformationMatrix::unit(),
                    palette::text_muted_opaque().into(),
                    cx,
                )
                .ok();
        }

        let start = point(left + SWATCH + px(6.), top);
        text.paint(start, line_height, window, cx).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Edges, hsla};

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }

    fn bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds {
            origin: at(x, y),
            size: size(px(w), px(h)),
        }
    }

    fn painted(kind: PaintedKind, bounds: Bounds<Pixels>) -> Painted {
        Painted {
            kind,
            bounds,
            visible: bounds,
        }
    }

    fn ink(hue: f32) -> Hsla {
        hsla(hue, 0.5, 0.5, 1.)
    }

    fn filled(hue: f32, place: Bounds<Pixels>) -> Painted {
        painted(
            PaintedKind::Fill {
                background: [ink(hue); 2],
                border: gpui::transparent_black(),
                border_widths: Edges::default(),
            },
            place,
        )
    }

    fn edged(hue: f32, place: Bounds<Pixels>) -> Painted {
        painted(
            PaintedKind::Fill {
                background: [gpui::transparent_black(); 2],
                border: ink(hue),
                border_widths: Edges::all(px(1.)),
            },
            place,
        )
    }

    fn uses(part: &Part) -> Vec<Use> {
        part.paints.iter().map(|paint| paint.used).collect()
    }

    /// A panel with two words on one line, one below, a button and a divider.
    fn scene() -> Vec<Painted> {
        let glyph = |hue, x, y| painted(PaintedKind::Glyph(ink(hue)), bounds(x, y, 6., 10.));
        vec![
            filled(0.1, bounds(0., 0., 200., 200.)),
            glyph(0.2, 10., 10.),
            glyph(0.2, 17., 10.),
            glyph(0.2, 28., 10.),
            glyph(0.2, 10., 26.),
            glyph(0.2, 120., 10.),
            filled(0.3, bounds(10., 60., 60., 20.)),
            glyph(0.4, 20., 65.),
            edged(0.5, bounds(10., 60., 60., 20.)),
            filled(0.6, bounds(0., 100., 200., 1.)),
        ]
    }

    #[test]
    fn a_line_of_text_is_one_part_on_its_ground() {
        let part = part_at(&scene(), at(18., 14.)).unwrap();
        assert_eq!(uses(&part), [Use::Text, Use::Background]);
        assert_eq!(part.bounds, bounds(8., 8., 28., 14.));
    }

    #[test]
    fn the_card_stays_off_the_part_and_in_the_window() {
        let screen = size(px(300.), px(200.));
        let card = size(px(160.), px(60.));

        let corners = [(0., 0.), (250., 0.), (0., 180.), (250., 180.), (120., 90.)];
        for (x, y) in corners {
            let part = bounds(x, y, 50., 20.);
            let origin = card_origin(part, card, at(x + 25., y + 10.), screen);
            let placed = Bounds { origin, size: card };

            assert!(!placed.intersects(&part), "covers the part at {x},{y}");
            assert!(holds(&bounds(0., 0., 300., 200.), &placed), "{placed:?}");
        }

        let whole = bounds(0., 0., 300., 200.);
        for (x, y) in [(1., 1.), (299., 199.), (150., 100.)] {
            let origin = card_origin(whole, card, at(x, y), screen);
            let placed = Bounds { origin, size: card };
            assert!(!placed.contains(&at(x, y)), "under the pointer at {x},{y}");
            assert!(holds(&whole, &placed), "{placed:?}");
        }
    }

    #[test]
    fn open_ground_names_only_itself() {
        let part = part_at(&scene(), at(100., 150.)).unwrap();
        assert_eq!(uses(&part), [Use::Background]);
        assert_eq!(part.paints[0].color, Some(ink(0.1)));
    }

    #[test]
    fn a_button_is_named_whole_from_any_of_its_bits() {
        let on = |x, y| uses(&part_at(&scene(), at(x, y)).unwrap());
        assert_eq!(on(50., 70.), [Use::Background, Use::Border, Use::Text]);
        assert_eq!(on(22., 70.), [Use::Text, Use::Background, Use::Border]);
        assert_eq!(on(50., 60.5), [Use::Border, Use::Background, Use::Text]);
    }

    #[test]
    fn a_divider_is_caught_a_little_off_it() {
        for y in [98., 100.5, 103.] {
            let part = part_at(&scene(), at(100., y)).unwrap();
            assert_eq!(uses(&part), [Use::Line, Use::Background], "{y}");
        }
    }

    #[test]
    fn a_picture_covers_what_is_under_it() {
        let mut scene = scene();
        scene.push(painted(PaintedKind::Picture, bounds(0., 0., 200., 200.)));
        let part = part_at(&scene, at(18., 14.)).unwrap();
        assert_eq!(uses(&part), [Use::Picture]);
        assert_eq!(
            part_at(&scene, at(300., 300.)).map(|part| part.bounds),
            None
        );
    }

    #[test]
    fn a_path_is_hit_only_inside_its_triangles() {
        let corners = [at(0., 0.), at(100., 0.), at(0., 100.)];
        let path = PaintedKind::Path([ink(0.7); 2], vec![corners]);
        let scene = [
            filled(0.1, bounds(0., 0., 100., 100.)),
            painted(path, bounds(0., 0., 100., 100.)),
        ];
        let on = |x, y| uses(&part_at(&scene, at(x, y)).unwrap());
        assert_eq!(on(20., 20.), [Use::Shape, Use::Background]);
        assert_eq!(on(90., 90.), [Use::Background]);
    }
}
