#[cfg(debug_assertions)]
use std::path::PathBuf;

use gpui::App;
#[cfg(debug_assertions)]
use gpui::{
    Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
    MouseUpEvent, NavigationDirection, Pixels, PlatformInput, Point, ScrollDelta, ScrollWheelEvent,
    TouchPhase, point, px,
};
use serde_json::{Value, json};

use rox_ipc::RpcError;
use rox_panel_api::panel::AppState;
#[cfg(debug_assertions)]
use rox_panels::milkdrop::MilkdropPanel;

type Handler = fn(&AppState, &Value, &mut App) -> Result<Value, RpcError>;

/// Trust boundary: any process of the user's can reach the socket, and a synthetic click can press
/// a plugin's or renderer's consent card, so nothing here that acts is compiled into a release build.
pub fn handler(method: &str) -> Option<Handler> {
    let handler: Handler = match method {
        "debug.windows" => |_, _, cx| windows(cx),
        "debug.actions" => |_, params, cx| actions(params, cx),

        #[cfg(debug_assertions)]
        "debug.action" => |_, params, cx| action(params, cx),
        #[cfg(debug_assertions)]
        "debug.key" => |_, params, cx| key(params, cx),
        #[cfg(debug_assertions)]
        "debug.type" => |_, params, cx| type_text(params, cx),
        #[cfg(debug_assertions)]
        "debug.click" => |_, params, cx| click(params, cx),
        #[cfg(debug_assertions)]
        "debug.hover" => |_, params, cx| hover(params, cx),
        #[cfg(debug_assertions)]
        "debug.scroll" => |_, params, cx| scroll(params, cx),
        #[cfg(debug_assertions)]
        "debug.workspace" => |_, params, cx| workspace(params, cx),
        #[cfg(debug_assertions)]
        "debug.canvas_clock" => |_, params, cx| canvas_clock(params, cx),
        #[cfg(debug_assertions)]
        "debug.milkdrop" => |_, params, cx| milkdrop(params, cx),
        #[cfg(debug_assertions)]
        "debug.device_lost" => |state, _, cx| device_lost(state, cx),
        #[cfg(debug_assertions)]
        "debug.reload_plays" => |state, _, cx| reload_plays(state, cx),
        _ => return None,
    };
    Some(handler)
}

fn windows(cx: &mut App) -> Result<Value, RpcError> {
    let mut rows = Vec::new();
    for handle in cx.windows() {
        if rox_panel_api::share::mirror_window(handle.window_id()) {
            continue;
        }
        let id = handle.window_id().as_u64();
        let row = handle.update(cx, |_, window, _| {
            let size = window.viewport_size();
            json!({
                "id": id,
                "title": rox_panel_api::windows::window_title(id),
                "width": f64::from(size.width),
                "height": f64::from(size.height),
                "scale": window.scale_factor(),
                "active": window.is_window_active(),
            })
        });
        if let Ok(row) = row {
            rows.push(row);
        }
    }
    Ok(json!({ "windows": rows }))
}

#[cfg(debug_assertions)]
fn target(params: &Value, cx: &mut App) -> Result<gpui::AnyWindowHandle, RpcError> {
    if let Some(id) = params.get("window").and_then(Value::as_u64) {
        return cx
            .windows()
            .into_iter()
            .find(|handle| handle.window_id().as_u64() == id)
            .ok_or_else(|| RpcError::app(format!("no window {id} (see debug.windows)")));
    }
    cx.active_window()
        .or_else(|| cx.windows().into_iter().next())
        .ok_or_else(|| RpcError::app("no window open"))
}

#[cfg(debug_assertions)]
/// A compositor with no keyboard on its seat never activates a window.
fn target_in_front(params: &Value, cx: &mut App) -> Result<gpui::AnyWindowHandle, RpcError> {
    let window = target(params, cx)?;
    rox_panel_api::windows::note_activated(window, cx);

    Ok(window)
}

fn actions(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let filter = params
        .get("filter")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_lowercase();
    let mut names: Vec<&str> = cx
        .all_action_names()
        .iter()
        .copied()
        .filter(|name| name.to_lowercase().contains(&filter))
        .collect();
    names.sort_unstable();
    Ok(json!({ "actions": names }))
}

#[cfg(debug_assertions)]
fn action(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let name = params.get("name").and_then(Value::as_str).ok_or_else(|| {
        RpcError::invalid_params("action takes {\"name\", \"data\"?, \"window\"?}")
    })?;
    let data = params.get("data").filter(|data| !data.is_null()).cloned();
    let action = cx
        .build_action(name, data)
        .map_err(|err| RpcError::app(format!("can't build {name}: {err}")))?;
    let window = target_in_front(params, cx)?;
    window
        .update(cx, |_, window, cx| window.dispatch_action(action, cx))
        .map_err(RpcError::app)?;
    Ok(Value::Null)
}

#[cfg(debug_assertions)]
fn key(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let keys = params
        .get("keys")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::invalid_params("key takes {\"keys\": \"..\", \"window\"?}"))?;
    let strokes = keys
        .split_whitespace()
        .map(Keystroke::parse)
        .collect::<Result<Vec<_>, _>>()
        .map_err(RpcError::invalid_params)?;
    if strokes.is_empty() {
        return Err(RpcError::invalid_params("key takes at least one keystroke"));
    }
    let window = target_in_front(params, cx)?;
    let handled = window
        .update(cx, |_, window, cx| {
            strokes
                .into_iter()
                .map(|stroke| window.dispatch_keystroke(stroke, cx))
                .collect::<Vec<bool>>()
        })
        .map_err(RpcError::app)?;
    Ok(json!({ "handled": handled }))
}

#[cfg(debug_assertions)]
fn type_text(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let text = params
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::invalid_params("type takes {\"text\": \"..\", \"window\"?}"))?;
    let window = target_in_front(params, cx)?;
    window
        .update(cx, |_, window, cx| {
            for ch in text.chars() {
                let stroke = match ch {
                    '\n' => Keystroke {
                        modifiers: Modifiers::default(),
                        key: "enter".into(),
                        key_char: None,
                    },
                    ch => Keystroke {
                        modifiers: Modifiers::default(),
                        key: ch.to_string(),
                        key_char: Some(ch.to_string()),
                    },
                };
                window.dispatch_keystroke(stroke, cx);
            }
        })
        .map_err(RpcError::app)?;
    Ok(json!({ "typed": text.chars().count() }))
}

#[cfg(debug_assertions)]
fn click(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let position = position(params)?;
    let modifiers = modifiers(params);
    let button = button(params)?.unwrap_or(MouseButton::Left);
    let phase = params.get("phase").and_then(Value::as_str);
    let pressed_button = (phase == Some("up")).then_some(button);
    let count = params
        .get("count")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .clamp(1, 3) as usize;
    let window = target_in_front(params, cx)?;
    window
        .update(cx, |_, window, cx| {
            window.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    pressed_button,
                    modifiers,
                }),
                cx,
            );
            for click_count in 1..=count {
                if phase != Some("up") {
                    window.dispatch_event(
                        PlatformInput::MouseDown(MouseDownEvent {
                            button,
                            position,
                            modifiers,
                            click_count,
                            first_mouse: false,
                        }),
                        cx,
                    );
                }
                if phase != Some("down") {
                    window.dispatch_event(
                        PlatformInput::MouseUp(MouseUpEvent {
                            button,
                            position,
                            modifiers,
                            click_count,
                        }),
                        cx,
                    );
                }
            }
        })
        .map_err(RpcError::app)?;
    Ok(Value::Null)
}

#[cfg(debug_assertions)]
fn hover(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let position = position(params)?;
    let modifiers = modifiers(params);
    let pressed_button = button(params)?;
    let leave = params.get("leave").and_then(Value::as_bool) == Some(true);
    let window = target(params, cx)?;
    window
        .update(cx, |_, window, cx| {
            let event = if leave {
                PlatformInput::MouseExited(MouseExitEvent {
                    position,
                    pressed_button,
                    modifiers,
                })
            } else {
                PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    pressed_button,
                    modifiers,
                })
            };
            window.dispatch_event(event, cx);
        })
        .map_err(RpcError::app)?;
    Ok(Value::Null)
}

#[cfg(debug_assertions)]
fn scroll(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let position = position(params)?;
    let modifiers = modifiers(params);
    let dx = params.get("dx").and_then(Value::as_f64).unwrap_or(0.0);
    let dy = params.get("dy").and_then(Value::as_f64).unwrap_or(0.0);
    if dx == 0.0 && dy == 0.0 {
        return Err(RpcError::invalid_params(
            "scroll takes {\"x\", \"y\", \"dx\"?, \"dy\"?} with a nonzero delta",
        ));
    }
    let window = target(params, cx)?;
    window
        .update(cx, |_, window, cx| {
            window.dispatch_event(
                PlatformInput::ScrollWheel(ScrollWheelEvent {
                    position,
                    delta: ScrollDelta::Lines(point(dx as f32, dy as f32)),
                    modifiers,
                    touch_phase: TouchPhase::Moved,
                }),
                cx,
            );
        })
        .map_err(RpcError::app)?;
    Ok(Value::Null)
}

#[cfg(debug_assertions)]
fn button(params: &Value) -> Result<Option<MouseButton>, RpcError> {
    match params.get("button").and_then(Value::as_str) {
        None => Ok(None),
        Some("left") => Ok(Some(MouseButton::Left)),
        Some("right") => Ok(Some(MouseButton::Right)),
        Some("middle") => Ok(Some(MouseButton::Middle)),
        Some("back") => Ok(Some(MouseButton::Navigate(NavigationDirection::Back))),
        Some("forward") => Ok(Some(MouseButton::Navigate(NavigationDirection::Forward))),
        Some(other) => Err(RpcError::invalid_params(format!(
            "unknown button {other:?}: left, right, middle, back, or forward"
        ))),
    }
}

#[cfg(debug_assertions)]
fn position(params: &Value) -> Result<Point<Pixels>, RpcError> {
    let x = params.get("x").and_then(Value::as_f64);
    let y = params.get("y").and_then(Value::as_f64);
    match (x, y) {
        (Some(x), Some(y)) => Ok(point(px(x as f32), px(y as f32))),
        _ => Err(RpcError::invalid_params(
            "takes {\"x\": px, \"y\": px} in window-local logical pixels",
        )),
    }
}

#[cfg(debug_assertions)]
fn modifiers(params: &Value) -> Modifiers {
    let flags = &params["modifiers"];
    let on = |name: &str| flags.get(name).and_then(Value::as_bool).unwrap_or(false);
    Modifiers {
        control: on("ctrl"),
        alt: on("alt"),
        shift: on("shift"),
        platform: on("cmd"),
        function: on("fn"),
    }
}

#[cfg(debug_assertions)]
fn workspace(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| RpcError::invalid_params("workspace takes {\"name\"}"))?;
    if crate::workspaces::resolve(name).is_none() {
        return Err(RpcError::app(format!("no workspace named {name}")));
    }
    crate::workspace::apply_workspace_to_front(name, cx);
    Ok(Value::Null)
}

#[cfg(debug_assertions)]
fn canvas_clock(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let seconds = match params.get("seconds") {
        None | Some(Value::Null) => None,
        Some(value) => Some(value.as_f64().filter(|s| s.is_finite()).ok_or_else(|| {
            RpcError::invalid_params("canvas_clock takes {\"seconds\": number|null}")
        })?),
    };
    crate::canvas::routes::hold_clock(seconds);
    cx.refresh_windows();
    Ok(Value::Null)
}

#[cfg(debug_assertions)]
fn device_lost(state: &AppState, cx: &mut App) -> Result<Value, RpcError> {
    let faulted = state.player.read(cx).fault_output();
    if !faulted {
        return Err(RpcError::app("nothing is playing"));
    }
    Ok(json!({ "faulted": true }))
}

#[cfg(debug_assertions)]
fn reload_plays(state: &AppState, cx: &mut App) -> Result<Value, RpcError> {
    state
        .library
        .update(cx, |library, cx| library.reload_plays(cx));
    Ok(Value::Null)
}

#[cfg(debug_assertions)]
fn milkdrop(params: &Value, cx: &mut App) -> Result<Value, RpcError> {
    let op = params.get("op").and_then(Value::as_str).unwrap_or("status");
    let workspace = super::ipc::workspace_for(params.get("window").and_then(Value::as_u64), cx)?;

    let panel = workspace
        .read(cx)
        .docks(cx)
        .iter()
        .find_map(|dock| dock.read(cx).panel_named("milkdrop", cx))
        .and_then(|panel| panel.view().downcast::<MilkdropPanel>().ok())
        .ok_or_else(|| RpcError::app("no Milkdrop panel in the front workspace"))?;
    match op {
        "status" => {}
        "load" => {
            let path = params
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| RpcError::invalid_params("load takes {\"path\": \"..\"}"))?;
            let path = PathBuf::from(path);
            if !path.is_file() {
                return Err(RpcError::app(format!(
                    "no preset file at {}",
                    path.display()
                )));
            }
            panel.update(cx, |panel, cx| panel.load_preset(path, cx));
        }
        "lock" => {
            let on = params
                .get("on")
                .and_then(Value::as_bool)
                .ok_or_else(|| RpcError::invalid_params("lock takes {\"on\": true|false}"))?;
            panel.update(cx, |panel, cx| panel.set_locked(on, cx));
        }
        "rescan" => panel.update(cx, |panel, cx| panel.rescan_presets(cx)),
        "next" => panel.update(cx, |panel, cx| panel.next_preset(cx)),
        "prev" => panel.update(cx, |panel, cx| panel.previous_preset(cx)),
        "frame" => {
            let frame = panel
                .read(cx)
                .latest_frame()
                .ok_or_else(|| RpcError::app("no frame rendered yet"))?;
            let png = rox_milkdrop::thumbs::encode_png(&frame).map_err(RpcError::app)?;
            use base64::Engine as _;
            return Ok(json!({
                "width": frame.width,
                "height": frame.height,
                "seq": frame.seq,
                "mime": "image/png",
                "data_base64": base64::engine::general_purpose::STANDARD.encode(png),
            }));
        }
        other => {
            return Err(RpcError::invalid_params(format!(
                "unknown op {other:?}: status, load, lock, rescan, next, prev, or frame"
            )));
        }
    }
    let snapshot = panel.update(cx, |panel, _| panel.snapshot());
    serde_json::to_value(snapshot).map_err(RpcError::app)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything that clicks, types, dispatches or changes state as a gesture would.
    const ACTING: &[&str] = &[
        "debug.action",
        "debug.key",
        "debug.type",
        "debug.click",
        "debug.hover",
        "debug.scroll",
        "debug.workspace",
        "debug.canvas_clock",
        "debug.milkdrop",
        "debug.device_lost",
        "debug.reload_plays",
    ];

    #[test]
    fn a_release_build_answers_no_method_that_acts() {
        for method in ACTING {
            assert_eq!(
                handler(method).is_some(),
                cfg!(debug_assertions),
                "{method} in a {} build",
                if cfg!(debug_assertions) {
                    "debug"
                } else {
                    "release"
                }
            );
        }
    }

    #[test]
    fn the_reading_methods_answer_in_every_build() {
        for method in ["debug.windows", "debug.actions"] {
            assert!(handler(method).is_some(), "{method}");
        }
        assert!(handler("debug.nothing").is_none());
    }
}
