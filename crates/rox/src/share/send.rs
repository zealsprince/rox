//! Sending panels. A panel switched on to send gets a second instance, built from its saved
//! state in a window that's never shown, which draws with every surface cleared so only what
//! the panel shows goes out. That window's frames reach the sender as a texture of rox's own.
//!
//! The set of senders follows the layouts: every tick it's rebuilt from the panels in the open
//! workspaces whose key is switched on here. A panel that closes, or a workspace replaced by
//! one without it, stops its sender.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Bounds, Context, Element, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, ParentElement as _, Pixels, Render, SharedString,
    Styled as _, WeakEntity, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, div, point, px, size,
};
use gpui_component::ActiveTheme as _;
use rox_dock::{PanelRegistry, PanelState};
use rox_panel_api::share::{self, SendConfig, SendState};
use rox_panel_api::windows::WorkspaceWindows;
use rox_share::Sender;

use super::store;
use crate::workspace::{Workspace, register_panels};

const TICK: Duration = Duration::from_millis(250);

/// How long a rebuilt instance draws unseen before it replaces the old one, so a settings change
/// never shows a panel still loading.
const SWAP_AFTER: Duration = Duration::from_millis(400);

/// A frame export that hasn't made a texture by then won't.
const EXPORT_GRACE: Duration = Duration::from_secs(3);

/// The panels whose second instance shows the same thing and does nothing twice: no lookup,
/// save, plugin request or scrobble, and no decode of its own. Others send nothing.
const SENDABLE: &[&str] = &[
    "lyrics",
    "cover art",
    "track info",
    "seek",
    "status",
    "playback",
    "volume",
    "spectrum",
    "spectrogram",
    "oscilloscope",
    "vu meter",
    "shader",
    "greeting",
    "queue widget",
];

pub(super) struct Host;

impl share::Host for Host {
    fn system(&self) -> &'static str {
        super::SYSTEM
    }

    fn sendable(&self, panel: &str) -> bool {
        SENDABLE.contains(&panel)
    }

    fn config(&self, key: &str) -> Option<SendConfig> {
        store::config(key)
    }

    fn set(&self, key: &str, config: SendConfig, cx: &mut App) {
        store::set(key, config);
        cx.defer(reconcile);
    }

    fn state(&self, key: &str) -> SendState {
        STATES.with_borrow(|states| states.get(key).cloned().unwrap_or(SendState::Off))
    }
}

thread_local! {
    static STATES: std::cell::RefCell<HashMap<String, SendState>> = Default::default();
    static LIVE: std::cell::RefCell<HashMap<String, Sending>> = Default::default();
    static STATE_CHANGED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct Sending {
    /// The original's saved state this instance was built from.
    built_from: serde_json::Value,
    config: SendConfig,
    window: WindowHandle<SendRoot>,
    sender: Option<Sender>,
    generation: u64,
    started: Instant,
}

pub(super) fn start(cx: &mut App) {
    rox_dock::set_tab_marks(mark, cx);

    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            let done = cx.update(|cx| {
                reconcile(cx);

                // The tab marks and the settings page show the state.
                if STATE_CHANGED.replace(false) {
                    cx.refresh_windows();
                }
            });
            if done.is_err() {
                break;
            }
        }
    })
    .detach();
}

/// A panel found in an open workspace with a send key.
struct Found {
    key: String,
    state: PanelState,
    info: serde_json::Value,
    workspace: WeakEntity<Workspace>,
    app: rox_panel_api::panel::AppState,
}

fn found(cx: &App) -> Vec<Found> {
    fn walk(node: &serde_json::Value, out: &mut Vec<(String, serde_json::Value)>) {
        match node {
            serde_json::Value::Object(map) => {
                if map.contains_key("panel_name")
                    && let Some(key) = node
                        .pointer("/info/panel/send")
                        .and_then(|key| key.as_str())
                        .filter(|key| share::valid_key(key))
                {
                    out.push((key.to_string(), node.clone()));
                }
                for value in map.values() {
                    walk(value, out);
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
            _ => {}
        }
    }

    let Some(open) = cx.try_global::<WorkspaceWindows>() else {
        return Vec::new();
    };

    let mut found = Vec::new();
    let Some(first) = open.open.first().map(|open| open.workspace.clone()) else {
        return found;
    };

    // A popped-out panel keeps sending. It's built with the first workspace's panels and the
    // state it was popped out with.
    if let Some(first) = first
        .upgrade()
        .and_then(|any| any.downcast::<Workspace>().ok())
    {
        for (state, app) in rox_panel_api::panel::popped_out(cx) {
            let Ok(node) = serde_json::to_value(&state) else {
                continue;
            };
            let mut keyed = Vec::new();
            walk(&node, &mut keyed);
            for (key, node) in keyed {
                let Ok(state) = serde_json::from_value::<PanelState>(node.clone()) else {
                    continue;
                };
                found.push(Found {
                    key,
                    info: node.get("info").cloned().unwrap_or_default(),
                    state,
                    workspace: first.downgrade(),
                    app: app.clone(),
                });
            }
        }
    }

    for open in &open.open {
        let Some(workspace) = open
            .workspace
            .upgrade()
            .and_then(|any| any.downcast::<Workspace>().ok())
        else {
            continue;
        };

        let main = workspace.read(cx).dock().clone();
        for dock in std::iter::once(main).chain(workspace.read(cx).docks(cx)) {
            let Ok(dump) = serde_json::to_value(dock.read(cx).dump(cx)) else {
                continue;
            };

            let mut keyed = Vec::new();
            walk(&dump, &mut keyed);
            for (key, node) in keyed {
                let Ok(state) = serde_json::from_value::<PanelState>(node.clone()) else {
                    continue;
                };
                found.push(Found {
                    key,
                    info: node.get("info").cloned().unwrap_or_default(),
                    state,
                    workspace: workspace.downgrade(),
                    app: open.state.clone(),
                });
            }
        }
    }
    found
}

fn reconcile(cx: &mut App) {
    let mut wanted = HashSet::new();

    // Finding the panels dumps every open layout, so it's skipped while nothing is switched on.
    let panels = match store::any_on() {
        true => found(cx),
        false => Vec::new(),
    };

    for found in panels {
        // A layout holding the same key twice sends the first: a copy that kept its key
        // never takes the name over.
        if wanted.contains(&found.key) {
            continue;
        }
        if !SENDABLE.contains(&found.state.panel_name.as_str()) {
            continue;
        }
        let Some(config) = store::config(&found.key).filter(|config| config.on) else {
            continue;
        };
        wanted.insert(found.key.clone());

        let Some(config) = sized(&found.key, config) else {
            set_state(&found.key, SendState::Starting);
            continue;
        };

        let (width, height) = (config.width, config.height);
        if !share::SIDES.contains(&width) || !share::SIDES.contains(&height) {
            stop(&found.key);
            set_state(
                &found.key,
                SendState::Stopped(rox_i18n::t!(
                    "panel-send-too-large",
                    width = width as u64,
                    height = height as u64,
                    max = *share::SIDES.end() as u64
                )),
            );
            continue;
        }

        let live = LIVE.with_borrow(|live| {
            live.get(&found.key)
                .map(|sending| (sending.built_from.clone(), sending.config.clone()))
        });
        match live {
            None => open(found, config, cx),
            Some((built_from, applied)) => update(found, built_from, applied, config, cx),
        }
    }

    let gone: Vec<String> = LIVE.with_borrow(|live| {
        live.keys()
            .filter(|key| !wanted.contains(*key))
            .cloned()
            .collect()
    });
    for key in gone {
        stop(&key);
    }
    STATES.with_borrow_mut(|states| states.retain(|key, _| wanted.contains(key)));

    publish(cx);
}

/// Zero width and height take the size the panel last drew at in rox, once it has drawn.
fn sized(key: &str, mut config: SendConfig) -> Option<SendConfig> {
    if config.width > 0 && config.height > 0 {
        return Some(config);
    }

    let [width, height] = share::seen_size(key)?;
    config.width = width.max(*share::SIDES.start());
    config.height = height.max(*share::SIDES.start());
    store::set(key, config.clone());
    Some(config)
}

fn set_state(key: &str, state: SendState) {
    let changed = STATES
        .with_borrow_mut(|states| states.insert(key.to_string(), state.clone()) != Some(state));
    if changed {
        STATE_CHANGED.set(true);
    }
}

fn stop(key: &str) {
    let Some(sending) = LIVE.with_borrow_mut(|live| live.remove(key)) else {
        return;
    };

    // `sending` drops here with its sender, whose thread takes the name off the list.
    cx_close(sending.window);
}

fn cx_close(window: WindowHandle<SendRoot>) {
    CLOSING.with_borrow_mut(|closing| closing.push(window));
}

thread_local! {
    static CLOSING: std::cell::RefCell<Vec<WindowHandle<SendRoot>>> = Default::default();
}

fn close_pending(cx: &mut App) {
    let closing = CLOSING.with_borrow_mut(std::mem::take);
    for window in closing {
        share::note_mirror_window(window.window_id(), false);
        window
            .update(cx, |root, window, _| {
                root.forget();
                window.remove_window();
            })
            .ok();
    }
}

fn boost(scale: u32) -> f32 {
    scale as f32 / 100.
}

/// The window's size in logical pixels, for a picture of `width` by `height` device pixels.
fn logical(config: &SendConfig, scale_factor: f32) -> gpui::Size<Pixels> {
    let scale_factor = scale_factor.max(0.25);
    size(
        px(config.width as f32 / scale_factor),
        px(config.height as f32 / scale_factor),
    )
}

/// Builds the second instance with the panels its own workspace registered, then puts back
/// whatever was registered before, so another workspace's next panel is built with its own.
fn build(found: &Found, window: &mut Window, cx: &mut App) -> Option<AnyView> {
    found.workspace.upgrade()?;

    let prior = std::mem::replace(PanelRegistry::global_mut(cx), PanelRegistry::new());
    register_panels(&found.app, found.workspace.clone(), cx);
    let view = share::building(|| {
        PanelRegistry::build_panel(
            &found.state.panel_name,
            WeakEntity::new_invalid(),
            &found.state,
            &found.state.info,
            window,
            cx,
        )
        .view()
    });
    *PanelRegistry::global_mut(cx) = prior;

    share::note_mirror(view.entity_id());
    Some(view)
}

fn open(found: Found, config: SendConfig, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(config.width as f32), px(config.height as f32)),
        })),
        show: false,
        focus: false,
        kind: WindowKind::PopUp,
        titlebar: None,
        is_movable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };

    let key = found.key.clone();
    let scale = config.scale;
    let opened = cx.open_window(options, |window, cx| {
        let view = build(&found, window, cx);

        // Export first: a window that isn't exporting can't be sized past the screen.
        let exporting = window.set_frame_export(true);
        if !exporting {
            log::warn!("send {key}: this window can't export its frames");
        }
        window.resize(logical(&config, window.scale_factor()));
        window.set_scale_boost(boost(scale));

        cx.new(|_| SendRoot {
            current: view,
            next: None,
            scale,
        })
    });

    let window = match opened {
        Ok(window) => window,
        Err(e) => {
            log::warn!("send {}: no window: {e:#}", found.key);
            set_state(
                &found.key,
                SendState::Stopped(rox_i18n::t!("panel-send-failed", error = e.to_string())),
            );
            return;
        }
    };
    share::note_mirror_window(window.window_id(), true);

    let sender = match Sender::start(&config.name) {
        Ok(sender) => Some(sender),
        Err(e) => {
            set_state(&found.key, SendState::Stopped(stopped_words(&e)));
            None
        }
    };
    if sender.is_some() {
        set_state(&found.key, SendState::Starting);
    }

    LIVE.with_borrow_mut(|live| {
        live.insert(
            found.key.clone(),
            Sending {
                built_from: found.info,
                config,
                window,
                sender,
                generation: 0,
                started: Instant::now(),
            },
        );
    });
}

fn update(
    found: Found,
    built_from: serde_json::Value,
    applied: SendConfig,
    config: SendConfig,
    cx: &mut App,
) {
    let key = found.key.clone();
    let Some(window) = LIVE.with_borrow(|live| live.get(&key).map(|sending| sending.window)) else {
        return;
    };

    // A new name is a new sender: the old one leaves the list as the new one joins.
    if applied.name != config.name {
        let sender = match Sender::start(&config.name) {
            Ok(sender) => Some(sender),
            Err(e) => {
                set_state(&key, SendState::Stopped(stopped_words(&e)));
                None
            }
        };
        LIVE.with_borrow_mut(|live| {
            if let Some(sending) = live.get_mut(&key) {
                sending.generation = 0;
                sending.sender = sender;
            }
        });
    }

    let resized = (applied.width, applied.height) != (config.width, config.height);
    let rescaled = applied.scale != config.scale;
    let rebuilt = built_from != found.info;
    if resized || rescaled || rebuilt {
        window
            .update(cx, |root, window, cx| {
                // The boost is part of the window's scale, and the resize wants the display's.
                if resized {
                    let display = window.scale_factor() / boost(root.scale);
                    window.resize(logical(&config, display));
                }
                if rescaled {
                    root.scale = config.scale;
                    window.set_scale_boost(boost(config.scale));
                }
                if rebuilt
                    && let Some(view) = build(&found, window, cx)
                    && let Some((old, _)) = root.next.replace((view, Instant::now()))
                {
                    share::forget_mirror(old.entity_id());
                }
                cx.notify();
            })
            .ok();
    }

    LIVE.with_borrow_mut(|live| {
        if let Some(sending) = live.get_mut(&key) {
            sending.config = config;
            sending.built_from = found.info;
        }
    });
}

/// Hands each new texture to its sender, and reads back how the sender is doing.
fn publish(cx: &mut App) {
    close_pending(cx);

    let keys: Vec<String> = LIVE.with_borrow(|live| live.keys().cloned().collect());
    for key in keys {
        let Some((window, generation, started, has_sender)) = LIVE.with_borrow(|live| {
            live.get(&key).map(|sending| {
                (
                    sending.window,
                    sending.generation,
                    sending.started,
                    sending.sender.is_some(),
                )
            })
        }) else {
            continue;
        };
        if !has_sender {
            continue;
        }

        let export = window
            .update(cx, |_, window, _| window.frame_export())
            .ok()
            .flatten();
        match export {
            Some(export) if export.generation != generation => {
                let next = export.generation;
                if let Some(texture) = texture_of(export) {
                    LIVE.with_borrow_mut(|live| {
                        if let Some(sending) = live.get_mut(&key) {
                            sending.generation = next;
                            if let Some(sender) = sending.sender.as_ref() {
                                sender.publish(rox_share::Picture::Texture(texture));
                            }
                        }
                    });
                }
            }

            None if started.elapsed() > EXPORT_GRACE => {
                set_state(
                    &key,
                    SendState::Stopped(rox_i18n::t!("panel-send-no-texture")),
                );
                continue;
            }

            _ => {}
        }

        let status = LIVE.with_borrow(|live| {
            live.get(&key)
                .and_then(|sending| sending.sender.as_ref())
                .map(Sender::status)
        });
        let state = match status {
            Some(rox_share::Status::Waiting) | None => SendState::Starting,
            Some(rox_share::Status::Live { name }) => SendState::Live(name.into()),
            Some(rox_share::Status::Stopped(e)) => SendState::Stopped(stopped_words(&e)),
        };
        set_state(&key, state);
    }
}

fn texture_of(export: gpui::FrameExport) -> Option<rox_share::Texture> {
    #[cfg(windows)]
    if let gpui::SharedFrame::Dxgi {
        handle,
        adapter_luid,
    } = export.shared
    {
        super::note_adapter(adapter_luid);
        return Some(rox_share::Texture {
            handle,
            width: export.width,
            height: export.height,
            generation: export.generation,
            adapter_luid,
            alpha: rox_share::Alpha::Premultiplied,
        });
    }

    #[cfg(target_os = "macos")]
    if let gpui::SharedFrame::IoSurface { surface } = export.shared {
        // SAFETY: the export's own live surface, and the sender takes a reference to it.
        let surface = unsafe { rox_share::Surface::retain(surface.as_ptr()) }?;
        return Some(rox_share::Texture {
            surface,
            width: export.width,
            height: export.height,
            generation: export.generation,
            alpha: rox_share::Alpha::Premultiplied,
        });
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = export;
    None
}

/// The names rox's senders asked for and were given, so receiving never reads one back.
pub(super) fn own_names() -> Vec<String> {
    let mut names: Vec<String> = LIVE.with_borrow(|live| {
        live.values()
            .map(|sending| sending.config.name.clone())
            .collect()
    });
    STATES.with_borrow(|states| {
        names.extend(states.values().filter_map(|state| match state {
            SendState::Live(name) => Some(name.to_string()),
            _ => None,
        }));
    });
    names
}

pub(super) fn stopped_words(e: &rox_share::Error) -> SharedString {
    match e {
        rox_share::Error::NameTaken => rox_i18n::t!("panel-send-name-taken"),
        rox_share::Error::DeviceLost => rox_i18n::t!("panel-send-device-lost"),
        rox_share::Error::TooLarge { width, height } => rox_i18n::t!(
            "panel-send-too-large",
            width = *width as u64,
            height = *height as u64,
            max = rox_share::MAX_SIDE as u64
        ),
        other => rox_i18n::t!("panel-send-failed", error = other.to_string()),
    }
}

/// The mark on a sending panel's tab or header.
fn mark(panel: &dyn rox_dock::PanelView, _window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    // Runs for every tab on every draw, and the dump below isn't free.
    if STATES.with_borrow(|states| states.is_empty()) {
        return None;
    }

    let key = match panel.dump(cx).info {
        rox_dock::PanelInfo::Panel(info) => info
            .pointer("/send")
            .and_then(|key| key.as_str())
            .map(str::to_string)?,
        _ => return None,
    };

    let state = STATES.with_borrow(|states| states.get(&key).cloned())?;
    let color = match state {
        SendState::Off => return None,
        SendState::Starting => rox_design::palette::text_muted(),
        SendState::Live(_) => rox_design::palette::accent(),
        SendState::Stopped(_) => rox_design::palette::tone_bad(),
    };

    Some(
        gpui::svg()
            .path(rox_design::assets::icons::CAST)
            .size(px(12.))
            .flex_none()
            .ml(px(4.))
            .text_color(color)
            .into_any_element(),
    )
}

struct SendRoot {
    current: Option<AnyView>,
    /// A rebuilt instance drawing unseen until it's had time to load.
    next: Option<(AnyView, Instant)>,
    scale: u32,
}

impl SendRoot {
    fn forget(&mut self) {
        for view in self
            .current
            .take()
            .into_iter()
            .chain(self.next.take().map(|(v, _)| v))
        {
            share::forget_mirror(view.entity_id());
        }
    }
}

impl Render for SendRoot {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((_, since)) = &self.next {
            let waited = since.elapsed();
            if waited >= SWAP_AFTER {
                let (view, _) = self.next.take().unwrap();
                if let Some(old) = self.current.replace(view) {
                    share::forget_mirror(old.entity_id());
                }
            } else {
                let wait = SWAP_AFTER - waited + Duration::from_millis(10);
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    this.update(cx, |_, cx| cx.notify()).ok();
                })
                .detach();
            }
        }

        let layer = |view: AnyView| div().absolute().top_0().left_0().size_full().child(view);
        Cleared(
            div()
                .size_full()
                .relative()
                .font_family(cx.theme().font_family.clone())
                .text_color(rox_design::palette::text_bright())
                .children(self.current.clone().map(layer))
                .children(
                    self.next
                        .as_ref()
                        .map(|(view, _)| layer(view.clone()).opacity(0.)),
                )
                .into_any_element(),
        )
    }
}

/// Lays out and paints the panel with every surface cleared to nothing.
struct Cleared(AnyElement);

impl IntoElement for Cleared {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Cleared {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let child = &mut self.0;
        let id = rox_design::palette::cleared(|| child.request_layout(window, cx));
        (id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let child = &mut self.0;
        rox_design::palette::cleared(|| child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let child = &mut self.0;
        rox_design::palette::cleared(|| child.paint(window, cx));
    }
}
