use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Corners, Edges, Entity, Global, Pixels, Render,
    Rgba, Size, Subscription, Window, WindowId, div, prelude::*, px,
};
use gpui_component::{window_corner_radii, window_paddings};
use rox_canvas::{ImageFit, Projected};
use rox_core::settings::{self, BackdropRendererConfig, Settings};
use rox_design::palette;
use rox_panel_api::panel::AppState;
use rox_panel_api::windows::WorkspaceWindows;
use rox_panel_kit::fade::{self, Fade};
use rox_services::renderers::{self, HostKind, Refused, Renderer};

use crate::canvas::target::{self, Key, Place, Readiness, Reading, Shown, Sizing, Status, Target};
use crate::canvas::target_settings;
use crate::panels::canvas::suggests_rest_in;
use crate::panels::renderer::playing_cover;

const FADE: Duration = Duration::from_millis(700);

fn fade_length() -> Duration {
    rox_core::settings::motion_length(FADE)
}

#[derive(Default)]
struct Hosts(HashMap<WindowId, Entity<BackdropRenderer>>);

impl Global for Hosts {}

pub(crate) fn config() -> BackdropRendererConfig {
    settings::backdrop_renderer().unwrap_or_default()
}

pub(crate) fn write(config: BackdropRendererConfig, cx: &mut App) {
    let was = self::config();
    note(config.clone(), cx);
    Settings::update(move |s| persist(s, was, config));
}

pub(crate) fn note(config: BackdropRendererConfig, cx: &mut App) {
    settings::note_backdrop_renderer(stored(config));
    cx.refresh_windows();
}

/// Saves what changed from `was`, so a hand edit to the rest stands.
pub(crate) fn persist(
    s: &mut Settings,
    was: BackdropRendererConfig,
    config: BackdropRendererConfig,
) {
    let saved = &mut s.look.bundle.backdrop_renderer;
    settings::lay_changes(saved, &stored(was), &stored(config));
}

fn stored(config: BackdropRendererConfig) -> Option<BackdropRendererConfig> {
    (config != BackdropRendererConfig::default()).then_some(config)
}

/// The installed renderers come in, so the tests never list the real ones.
pub(crate) fn choose(config: &mut BackdropRendererConfig, owner: String, renderers: &[Renderer]) {
    if owner == config.owner {
        return;
    }

    config.rests = suggests_rest_in(&owner, renderers);
    target_settings::switch(
        &mut config.settings,
        &mut config.aside,
        &config.owner,
        &owner,
    );
    config.owner = owner;
}

pub(crate) fn needs_card(owner: &str) -> bool {
    needs_card_in(owner, renderers::refusal)
}

/// The refusal comes in, so the tests never read the installed renderers or the settings.
fn needs_card_in(owner: &str, refusal: impl FnOnce(&str) -> Option<Refused>) -> bool {
    target::renderer_id(owner).map(|id| Readiness::of_refusal(refusal(id))) == Some(Readiness::Off)
}

pub(crate) fn status(cx: &App) -> Option<Status> {
    let hosts = cx.try_global::<Hosts>()?;
    let front = cx
        .try_global::<WorkspaceWindows>()
        .and_then(|windows| windows.open.first())
        .map(|open| open.handle.window_id());
    let host = front
        .and_then(|id| hosts.0.get(&id))
        .or_else(|| hosts.0.values().next())?;

    let current = host.read(cx).current.as_ref()?;
    let config = settings::backdrop_renderer()?;
    if current.shown.key().owner != config.owner {
        return None;
    }
    current.shown.target().map(Target::status)
}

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

pub(crate) fn layer(window: &mut Window, over_visual: bool, cx: &mut App) -> Option<AnyElement> {
    let id = window.window_handle().window_id();
    let wanted = wanted(window, cx).is_some();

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

struct Layer {
    shown: Shown,
    fade: Fade,
    leaving: bool,
    strength: f32,
    settings: serde_json::Value,
    max_fps: Option<u32>,
}

impl Layer {
    fn new(key: Key) -> Layer {
        Layer {
            shown: Shown::new(key, HostKind::Backdrop),
            fade: Fade::settled(0.0),
            leaving: false,
            strength: 1.0,
            settings: serde_json::Value::Null,
            max_fps: None,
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

    fn dark(&self) -> bool {
        self.fade.to == 0.0 && !self.fade.running(fade_length())
    }

    fn paint(
        &mut self,
        size: [f32; 2],
        radii: Corners<Pixels>,
        device: f32,
        rest: bool,
        feed: Option<&target::Feed>,
        cx: &mut Context<BackdropRenderer>,
    ) -> Option<AnyElement> {
        let stopped = self.stopped();
        if stopped {
            self.fade.retarget(0.0, fade_length());
        }

        let opacity = opacity(self.strength, self.fade.opacity(fade_length()));
        let room = size.map(|side| side * device);
        let ceiling = target::ceiling(cx, device, self.scale());
        let place = Place {
            face: Projected {
                corners: [[0., 0.], [size[0], 0.], [size[0], size[1]], [0., size[1]]],
                depth: 0.,
                scale: 1.,
                opacity,
            },
            room,
            fit: ImageFit::Cover,
            pressed: false,
            ceiling,
            settings: &self.settings,
            fill: false,
            max_fps: rox_panel_api::pace::fps(self.max_fps),
        };
        let (view, showing) = self.shown.paint(place, rest, feed, cx);
        if let Some(target) = self.shown.target() {
            let density = device * drawn_scale(room, self.scale(), ceiling);
            target.corners(cut(radii, density));
        }

        if showing && !stopped && !self.leaving {
            self.fade.retarget(1.0, fade_length());
        }
        view
    }
}

/// The room inside the shadow and the 1px line a window draws for itself. The viewport counts
/// both in, and a tiled edge has neither.
fn inside(viewport: Size<Pixels>, shadow: Edges<Pixels>) -> [f32; 2] {
    let edge = |shadow: Pixels| {
        if shadow > px(0.) {
            f32::from(shadow) + 1.
        } else {
            0.
        }
    };

    [
        f32::from(viewport.width) - edge(shadow.left) - edge(shadow.right),
        f32::from(viewport.height) - edge(shadow.top) - edge(shadow.bottom),
    ]
}

/// How many of the picture's pixels a device pixel gets: the Render Scale, held to the largest
/// picture a session draws.
fn drawn_scale(room: [f32; 2], percent: u32, ceiling: [u32; 2]) -> f32 {
    let scale = percent as f32 / 100.;
    let [across, down] = room.map(|side| (side * scale).max(1.));

    scale
        * (ceiling[0] as f32 / across)
            .min(ceiling[1] as f32 / down)
            .min(1.)
}

/// The curve the window cuts the picture to, in the picture's pixels. The picture starts inside
/// the window's 1px line, so its curve is that much tighter.
fn cut(radii: Corners<Pixels>, density: f32) -> target::Corners {
    let inner = |radius: Pixels| (f32::from(radius) - 1.).max(0.) * density;

    target::Corners::new([
        inner(radii.top_left),
        inner(radii.top_right),
        inner(radii.bottom_right),
        inner(radii.bottom_left),
    ])
}

fn opacity(strength: f32, fade: f32) -> f32 {
    let strength = strength.clamp(0.0, 1.0).max(0.0);
    (strength * fade::mix(fade)).clamp(0.0, 1.0).max(0.0)
}

fn bare(over_visual: bool) -> bool {
    !palette::art_theming() && !over_visual
}

fn stage(colours: &palette::Palette, bare: bool) -> Option<Rgba> {
    bare.then_some(Rgba {
        a: 1.0,
        ..colours.bg_elevated
    })
}

pub(crate) struct BackdropRenderer {
    state: AppState,
    current: Option<Layer>,
    leaving: Vec<Layer>,
    reading: Reading,
    status: Option<Status>,
    bare: bool,
    _player: Subscription,
}

impl BackdropRenderer {
    fn new(state: AppState, cx: &mut Context<Self>) -> Self {
        let mut was_running = None;
        let player = cx.observe(&state.player, move |this: &mut Self, player, cx| {
            if let Some(ask) = playing_cover(&this.state, cx)
                && this.reading.follow_cover(&ask)
            {
                for target in this.targets() {
                    target.cover(&ask);
                }
            }
            if let Some(tempo) = target::playing_tempo(&this.state, cx)
                && this.reading.follow_tempo(&tempo)
            {
                for target in this.targets() {
                    target.tempo(&tempo);
                }
            }
            if let Some(tags) = target::playing_tags(&this.state, cx)
                && this.reading.follow_tags(&tags)
            {
                for target in this.targets() {
                    target.tags(&tags);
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

    fn read(&mut self, cx: &mut Context<Self>) {
        if let Some(ask) = playing_cover(&self.state, cx)
            && self.reading.follow_cover(&ask)
        {
            for target in self.targets() {
                target.cover(&ask);
            }
        }
        if let Some(tempo) = target::playing_tempo(&self.state, cx)
            && self.reading.follow_tempo(&tempo)
        {
            for target in self.targets() {
                target.tempo(&tempo);
            }
        }
        if let Some(tags) = target::playing_tags(&self.state, cx)
            && self.reading.follow_tags(&tags)
        {
            for target in self.targets() {
                target.tags(&tags);
            }
        }

        let art = palette::art_theming()
            .then(|| palette::seed(self.state.player.entity_id()))
            .flatten();
        let colours = palette::settled();
        let floored = self.bare && !palette::shows_desktop();
        let line = target::palette_line(&colours, art.as_ref(), stage(&colours, floored));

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
        let device = rox_core::settings::visuals::density(window.scale_factor());
        let key = want
            .as_ref()
            .map(|config| Key::new(config.owner.clone(), Sizing::Follow(config.scale), device));

        if self
            .current
            .as_ref()
            .is_some_and(|layer| Some(layer.shown.key()) != key.as_ref())
            && let Some(mut old) = self.current.take()
        {
            old.leaving = true;
            old.fade.retarget(0.0, fade_length());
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
            layer.max_fps = config.max_fps;
        }

        let size = inside(window.viewport_size(), window_paddings(window));
        if size[0] <= 0. || size[1] <= 0. || !self.holding() {
            return div().into_any_element();
        }
        let radii = window_corner_radii(window);

        self.read(cx);
        let rest = want.as_ref().is_some_and(|config| config.rests) && !self.reading.playing();

        let Self {
            current,
            leaving,
            reading,
            ..
        } = self;
        let mut pictures: Vec<AnyElement> = Vec::new();
        for layer in leaving.iter_mut() {
            pictures.extend(layer.paint(size, radii, device, false, reading.feed(), cx));
        }
        if let Some(layer) = current.as_mut() {
            pictures.extend(layer.paint(size, radii, device, rest, reading.feed(), cx));
        }

        let fading = leaving
            .iter()
            .chain(current.iter())
            .any(|layer| layer.fade.running(fade_length()));
        if fading {
            window.request_animation_frame();
        }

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
    fn the_picture_fits_inside_the_windows_own_shadow() {
        let viewport = gpui::size(px(1384.), px(884.));
        let floating = Edges::all(px(12.));
        assert_eq!(inside(viewport, floating), [1358., 858.]);

        let docked_left = Edges {
            top: px(0.),
            bottom: px(0.),
            left: px(0.),
            right: px(12.),
        };
        assert_eq!(inside(viewport, docked_left), [1371., 884.]);
        assert_eq!(inside(viewport, Edges::default()), [1384., 884.]);
    }

    #[test]
    fn the_corners_are_told_in_the_pictures_pixels() {
        let radii = Corners {
            top_left: px(0.),
            ..Corners::all(px(17.))
        };
        let half = drawn_scale([1360., 860.], 50, [1920, 1080]);
        assert_eq!(half, 0.5);
        assert_eq!(cut(radii, half), target::Corners::new([0., 8., 8., 8.]));

        let held = drawn_scale([3840., 2160.], 200, [3840, 2160]);
        assert_eq!(held, 1.0, "a picture at the ceiling draws no finer");
    }

    #[test]
    fn choosing_another_renderer_keeps_each_ones_settings() {
        let mut config = BackdropRendererConfig {
            enabled: true,
            owner: "plugin:plasma".into(),
            settings: serde_json::json!({ "look": "ember" }),
            ..BackdropRendererConfig::default()
        };

        choose(&mut config, "plugin:not-installed".into(), &[]);
        assert_eq!(config.owner, "plugin:not-installed");
        assert!(config.settings.is_null(), "a shared key isn't handed over");
        assert_eq!(
            config.aside["plasma"],
            serde_json::json!({ "look": "ember" })
        );
        assert!(!config.rests, "an unknown renderer suggests nothing");

        choose(&mut config, "plugin:plasma".into(), &[]);
        assert_eq!(config.settings, serde_json::json!({ "look": "ember" }));
        assert!(config.enabled, "a pick moves nothing else");
    }

    #[test]
    fn a_renderer_that_isnt_installed_raises_no_card() {
        let missing = |_: &str| Some(Refused::Missing);
        assert!(!needs_card_in("plugin:not-installed-anywhere", missing));
        assert!(!needs_card_in("", missing));
    }

    #[test]
    fn a_new_session_starts_dark_until_its_first_picture() {
        let layer = Layer::new(Key::new("plugin:bars".into(), Sizing::Follow(50), 2.0));
        assert_eq!(layer.scale(), 50);
        assert!(layer.dark(), "nothing shows before its first picture");
        assert!(!layer.stopped(), "no session yet is not a stopped one");
        assert!(!layer.leaving);
    }
}
