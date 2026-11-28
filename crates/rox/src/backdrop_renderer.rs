//! A renderer as the window's backdrop (ADR 37, amended 2026-11-27): a third
//! host for a render target's session, beside the canvas item and the
//! Renderer panel. It draws through the same [`Shown`] session, supervisor,
//! frame paths and grants, over the cover wash and under the backdrop
//! shader and every panel.
//!
//! Each window that shows it holds one session, at the window's device
//! pixels times the render scale, followed through resizes the way a
//! target follows its box, and always fitted by Cover. A window that isn't
//! drawn takes no frames, so its renderer pauses as a hidden target's does.
//! The backdrop sends no pointer: it sits under the panels, and what the
//! pointer does there is theirs.
//!
//! Naming a renderer here switches nothing on. A renderer that isn't ready
//! is refused by the gate, and only the Switch On of its enable card, raised
//! from the Appearance page, approves it.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, Global, Render, Rgba, Subscription, Window,
    WindowId, div, prelude::*,
};
use rox_canvas::{ImageFit, Projected};
use rox_core::settings::{self, BackdropRendererConfig, Settings};
use rox_design::palette;
use rox_panel_api::panel::AppState;
use rox_panel_api::windows::WorkspaceWindows;
use rox_panel_kit::fade::{self, Fade};
use rox_services::renderers::HostKind;

use crate::canvas::target::{self, Key, Place, Readiness, Reading, Shown, Sizing, Status, Target};
use crate::canvas::target_settings;
use crate::panels::canvas::suggests_rest;
use crate::panels::renderer::playing_cover;

/// The backdrop's fade, the Milkdrop backdrop's: in once a session's first
/// picture lands, out on a switch, and out when it stops.
const FADE: Duration = Duration::from_millis(700);

/// Each window's host, made the first time the window draws a renderer
/// backdrop and dropped once it holds nothing, or the window closes.
#[derive(Default)]
struct Hosts(HashMap<WindowId, Entity<BackdropRenderer>>);

impl Global for Hosts {}

/// The live config, or the default for none.
pub(crate) fn config() -> BackdropRendererConfig {
    settings::backdrop_renderer().unwrap_or_default()
}

/// Into the cache, the look and every window at once. A config back at the
/// default collapses to None, so an export carries no empty block.
pub(crate) fn write(config: BackdropRendererConfig, cx: &mut App) {
    note(config.clone(), cx);
    Settings::update(move |s| persist(s, config));
}

/// The cache and a repaint, for a slider whose file write waits.
pub(crate) fn note(config: BackdropRendererConfig, cx: &mut App) {
    settings::note_backdrop_renderer(stored(config));
    cx.refresh_windows();
}

pub(crate) fn persist(s: &mut Settings, config: BackdropRendererConfig) {
    s.look.bundle.backdrop_renderer = stored(config);
}

fn stored(config: BackdropRendererConfig) -> Option<BackdropRendererConfig> {
    (config != BackdropRendererConfig::default()).then_some(config)
}

/// Points the backdrop at `owner`. The settings it held go aside under the
/// old renderer and the new one's come back, as a target's do, and its rest
/// starts from the renderer's suggestion.
pub(crate) fn choose(config: &mut BackdropRendererConfig, owner: String) {
    if owner == config.owner {
        return;
    }

    config.rests = suggests_rest(&owner);
    target_settings::switch(
        &mut config.settings,
        &mut config.aside,
        &config.owner,
        &owner,
    );
    config.owner = owner;
}

/// Whether picking `owner` has to raise its enable card first.
pub(crate) fn needs_card(owner: &str) -> bool {
    target::renderer_id(owner).map(Readiness::of) == Some(Readiness::Off)
}

/// What the front workspace window's session says, for the settings line.
/// None while no window runs one.
pub(crate) fn status(cx: &App) -> Option<Status> {
    let hosts = cx.try_global::<Hosts>()?;
    let front = cx
        .try_global::<WorkspaceWindows>()
        .and_then(|windows| windows.open.first())
        .map(|open| open.handle.window_id());
    let host = front
        .and_then(|id| hosts.0.get(&id))
        .or_else(|| hosts.0.values().next())?;

    // A session for another renderer or scale is on its way out.
    let current = host.read(cx).current.as_ref()?;
    let config = settings::backdrop_renderer()?;
    if current.shown.key().owner != config.owner {
        return None;
    }
    current.shown.target().map(Target::status)
}

/// Start Again for every window's session. The gate still decides.
pub(crate) fn start_again(cx: &App) {
    let Some(hosts) = cx.try_global::<Hosts>() else {
        return;
    };

    for host in hosts.0.values() {
        if let Some(target) = host.read(cx).current_target() {
            target.start_again();
        }
    }
}

/// The config this window draws, when it draws one: switched on, naming a
/// renderer, and a workspace window or All Windows on.
fn wanted(window: &Window, cx: &App) -> Option<BackdropRendererConfig> {
    let config = settings::backdrop_renderer()?;
    let shows = config.all_windows || workspace_window(window, cx);

    (config.enabled && config.renderer().is_some() && shows).then_some(config)
}

fn workspace_window(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    cx.try_global::<WorkspaceWindows>()
        .is_some_and(|windows| windows.open.iter().any(|w| w.handle.window_id() == id))
}

/// The state a window's backdrop reads: its own workspace's, else the one
/// whose player the window follows, else the front one.
fn state_for(window: &Window, cx: &App) -> Option<AppState> {
    let windows = cx.try_global::<WorkspaceWindows>()?;
    let id = window.window_handle().window_id();
    if let Some(own) = windows.open.iter().find(|w| w.handle.window_id() == id) {
        return Some(own.state.clone());
    }

    let player = rox_panel_api::panel::shader::window_player(window, cx);
    windows
        .open
        .iter()
        .find(|w| {
            player
                .as_ref()
                .is_some_and(|player| player.entity_id() == w.state.player.entity_id())
        })
        .or_else(|| windows.open.first())
        .map(|w| w.state.clone())
}

/// The window's layer, from the backdrop's shade hook, `over_visual` when a
/// Milkdrop visual is drawn under it. A host still fading a session out or
/// holding a texture gets drawn after the backdrop is switched off, since
/// only its own render can let them go.
pub(crate) fn layer(window: &mut Window, over_visual: bool, cx: &mut App) -> Option<AnyElement> {
    let id = window.window_handle().window_id();
    let wanted = wanted(window, cx).is_some();

    // A closed window's host goes with it, and its session stops.
    if cx
        .try_global::<Hosts>()
        .is_some_and(|hosts| !hosts.0.is_empty())
    {
        let live: Vec<WindowId> = cx.windows().iter().map(|h| h.window_id()).collect();
        cx.default_global::<Hosts>()
            .0
            .retain(|id, _| live.contains(id));
    }

    let held = cx
        .try_global::<Hosts>()
        .and_then(|hosts| hosts.0.get(&id).cloned());
    let host = match held {
        Some(host) if wanted || host.read(cx).holding() => host,
        Some(_) => {
            cx.default_global::<Hosts>().0.remove(&id);
            return None;
        }
        None if wanted => {
            let state = state_for(window, cx)?;
            let host = cx.new(|cx| BackdropRenderer::new(state, cx));
            cx.default_global::<Hosts>().0.insert(id, host.clone());
            host
        }
        None => return None,
    };

    host.update(cx, |host, _| host.bare = bare(over_visual));
    Some(host.into_any_element())
}

/// One session in a window, with its fade.
struct Layer {
    shown: Shown,
    fade: Fade,
    /// It's fading out after a switch, and never comes back up.
    leaving: bool,
    /// What it last drew with, kept for the fade after it's left.
    strength: f32,
    settings: serde_json::Value,
}

impl Layer {
    fn new(key: Key) -> Layer {
        Layer {
            shown: Shown::new(key, HostKind::Backdrop),
            fade: Fade::settled(0.0),
            leaving: false,
            strength: 1.0,
            settings: serde_json::Value::Null,
        }
    }

    fn scale(&self) -> u32 {
        match self.shown.key().size {
            Sizing::Follow(percent) => percent,
            Sizing::Fixed(_) => 100,
        }
    }

    fn stopped(&self) -> bool {
        matches!(
            self.shown.target().map(Target::status),
            Some(Status::Stopped(_))
        )
    }

    /// Faded out after it left, or after it stopped.
    fn dark(&self) -> bool {
        self.fade.to == 0.0 && !self.fade.running(FADE)
    }

    /// This frame's picture, filling `size`, the window's in layout pixels.
    /// One that stops fades out rather than leave its last frame up, and
    /// comes back up once a Start Again or the switch brings it back.
    fn paint(
        &mut self,
        size: [f32; 2],
        device: f32,
        rest: bool,
        feed: Option<&target::Feed>,
        cx: &mut Context<BackdropRenderer>,
    ) -> Option<AnyElement> {
        let stopped = self.stopped();
        if stopped {
            self.fade.retarget(0.0, FADE);
        }

        let opacity = opacity(self.strength, self.fade.opacity(FADE));
        let place = Place {
            face: Projected {
                corners: [[0., 0.], [size[0], 0.], [size[0], size[1]], [0., size[1]]],
                depth: 0.,
                scale: 1.,
                opacity,
            },
            room: size.map(|side| side * device),
            fit: ImageFit::Cover,
            pressed: false,
            ceiling: target::ceiling(cx, device, self.scale()),
            settings: &self.settings,
            fill: false,
        };
        let (view, showing) = self.shown.paint(place, rest, feed, cx);

        if showing && !stopped && !self.leaving {
            self.fade.retarget(1.0, FADE);
        }
        view
    }
}

/// The picture's alpha: the strength, scaled by the fade on the shaped ramp
/// the Milkdrop backdrop uses. NaN lands on nothing drawn.
fn opacity(strength: f32, fade: f32) -> f32 {
    let strength = strength.clamp(0.0, 1.0).max(0.0);
    (strength * fade::mix(fade)).clamp(0.0, 1.0).max(0.0)
}

/// Whether the window's backdrop under the picture is its bare floor: song
/// theming off, so no cover is baked, and no Milkdrop visual under it. Only
/// then is there one colour to name.
fn bare(over_visual: bool) -> bool {
    !palette::art_theming() && !over_visual
}

/// The floor the host paints under the picture on a bare backdrop, and the
/// colour it names as the stage: the window's `bg_elevated` once any ease
/// lands, solid whatever the surfaces' opacity.
fn stage(colours: &palette::Palette, bare: bool) -> Option<Rgba> {
    bare.then_some(Rgba {
        a: 1.0,
        ..colours.bg_elevated
    })
}

/// One window's renderer backdrop.
pub(crate) struct BackdropRenderer {
    state: AppState,
    current: Option<Layer>,
    /// Sessions fading out after a switch, each let go once it's dark.
    leaving: Vec<Layer>,
    reading: Reading,
    /// The status last drawn, so a change repaints the settings line.
    status: Option<Status>,
    /// The backdrop under the picture is the bare floor, as of this frame.
    bare: bool,
    _player: Subscription,
}

impl BackdropRenderer {
    fn new(state: AppState, cx: &mut Context<Self>) -> Self {
        // The cover follows the playing track between frames, and playback
        // going on wakes a renderer resting for the music, which draws
        // nothing new while it rests.
        let mut was_running = None;
        let player = cx.observe(&state.player, move |this: &mut Self, player, cx| {
            if let Some(ask) = playing_cover(&this.state, cx)
                && this.reading.follow_cover(&ask)
            {
                for target in this.targets() {
                    target.cover(&ask);
                }
            }

            let player = player.read(cx);
            let running =
                crate::canvas::routes::playback_running(player.is_playing(), player.queue_ended());
            if was_running.replace(running) != Some(running) {
                cx.notify();
            }
        });

        BackdropRenderer {
            state,
            current: None,
            leaving: Vec::new(),
            reading: Reading::default(),
            status: None,
            bare: false,
            _player: player,
        }
    }

    fn holding(&self) -> bool {
        self.current.is_some() || !self.leaving.is_empty()
    }

    fn current_target(&self) -> Option<&Target> {
        self.current.as_ref()?.shown.target()
    }

    fn targets(&self) -> impl Iterator<Item = &Target> {
        self.current
            .iter()
            .chain(&self.leaving)
            .filter_map(|layer| layer.shown.target())
    }

    /// This frame's reading, as a Renderer panel reads it: the pool, the
    /// signals while music plays and a moment after, the colours and the
    /// cover.
    fn read(&mut self, cx: &mut Context<Self>) {
        if let Some(ask) = playing_cover(&self.state, cx)
            && self.reading.follow_cover(&ask)
        {
            for target in self.targets() {
                target.cover(&ask);
            }
        }

        let art = palette::art_theming()
            .then(|| palette::seed(self.state.player.entity_id()))
            .flatten();
        let colours = palette::settled();
        let line = target::palette_line(&colours, art.as_ref(), stage(&colours, self.bare));

        let player = self.state.player.read(cx);
        let running =
            crate::canvas::routes::playback_running(player.is_playing(), player.queue_ended());
        let time = || player.now_playing().map_or(0., |now| now.position_secs);
        self.reading.read(&self.state.signals, running, time, line);
    }
}

impl Render for BackdropRenderer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let want = wanted(window, cx);
        let key = want.as_ref().map(|config| Key {
            owner: config.owner.clone(),
            size: Sizing::Follow(config.scale),
        });

        // Another renderer or scale is another session. The old one fades
        // out still running while the new one starts.
        if self
            .current
            .as_ref()
            .is_some_and(|layer| Some(layer.shown.key()) != key.as_ref())
            && let Some(mut old) = self.current.take()
        {
            old.leaving = true;
            old.fade.retarget(0.0, FADE);
            self.leaving.push(old);
        }
        if self.current.is_none()
            && let Some(key) = key
        {
            self.current = Some(Layer::new(key));
        }
        if let (Some(layer), Some(config)) = (self.current.as_mut(), want.as_ref()) {
            layer.strength = config.strength;
            layer.settings = config.settings.clone();
        }

        let viewport = window.viewport_size();
        let size = [f32::from(viewport.width), f32::from(viewport.height)];
        if size[0] <= 0. || size[1] <= 0. || !self.holding() {
            return div().into_any_element();
        }

        self.read(cx);
        let device = window.scale_factor();
        let rest = want.as_ref().is_some_and(|config| config.rests) && !self.reading.playing();

        let Self {
            current,
            leaving,
            reading,
            ..
        } = self;
        let mut pictures: Vec<AnyElement> = Vec::new();
        for layer in leaving.iter_mut() {
            pictures.extend(layer.paint(size, device, false, reading.feed(), cx));
        }
        if let Some(layer) = current.as_mut() {
            pictures.extend(layer.paint(size, device, rest, reading.feed(), cx));
        }

        let fading = leaving
            .iter()
            .chain(current.iter())
            .any(|layer| layer.fade.running(FADE));
        if fading {
            window.request_animation_frame();
        }

        // Only this render has the window in hand to free what a session
        // that faded out held.
        let mut kept = Vec::new();
        for layer in std::mem::take(leaving) {
            match layer.dark() {
                true => layer.shown.release(window, cx),
                false => kept.push(layer),
            }
        }
        *leaving = kept;

        let status = self.current_target().map(Target::status);
        if status != self.status {
            self.status = status;
            cx.defer(|cx| cx.refresh_windows());
        }

        // The window's backdrop leaves its floor out once anything draws over
        // it, this host included. Without one here a see-through picture
        // shows the window's root at the surfaces' opacity, not the floor.
        let floor = self
            .bare
            .then(|| div().absolute().inset_0().bg(palette::backdrop_floor()));

        div()
            .absolute()
            .inset_0()
            .children(floor)
            .children(pictures)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_carries_the_strength_on_the_fades_ramp() {
        assert_eq!(opacity(1.0, 1.0), 1.0);
        assert_eq!(opacity(0.5, 1.0), 0.5);
        assert_eq!(opacity(1.0, 0.0), 0.0);
        assert!(opacity(1.0, 0.5) < 0.5, "shaped, as the Milkdrop fade is");
        assert_eq!(opacity(f32::NAN, f32::NAN), 0.0);
        assert_eq!(opacity(3.0, 1.0), 1.0);
    }

    #[test]
    fn choosing_another_renderer_keeps_each_ones_settings() {
        let mut config = BackdropRendererConfig {
            enabled: true,
            owner: "plugin:plasma".into(),
            settings: serde_json::json!({ "look": "ember" }),
            ..BackdropRendererConfig::default()
        };

        choose(&mut config, "plugin:not-installed".into());
        assert_eq!(config.owner, "plugin:not-installed");
        assert!(config.settings.is_null(), "a shared key isn't handed over");
        assert_eq!(
            config.aside["plasma"],
            serde_json::json!({ "look": "ember" })
        );
        assert!(!config.rests, "an unknown renderer suggests nothing");

        choose(&mut config, "plugin:plasma".into());
        assert_eq!(config.settings, serde_json::json!({ "look": "ember" }));
        assert!(config.enabled, "a pick moves nothing else");
    }

    #[test]
    fn a_renderer_that_isnt_installed_raises_no_card() {
        // The card is for one that's there and switched off; a missing one
        // has nothing to approve, and nothing picked has no renderer at all.
        assert!(!needs_card("plugin:not-installed-anywhere"));
        assert!(!needs_card(""));
    }

    #[test]
    fn a_new_session_starts_dark_until_its_first_picture() {
        let layer = Layer::new(Key {
            owner: "plugin:bars".into(),
            size: Sizing::Follow(50),
        });
        assert_eq!(layer.scale(), 50);
        assert!(layer.dark(), "nothing shows before its first picture");
        assert!(!layer.stopped(), "no session yet is not a stopped one");
        assert!(!layer.leaving);
    }
}
