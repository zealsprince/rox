use std::cell::Cell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, DismissEvent, Entity, EventEmitter,
    FocusHandle, Focusable, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    NavigationDirection, Pixels, Point, ScrollWheelEvent, SharedString, Subscription, Task,
    WeakEntity, Window, anchored, canvas, div, prelude::*, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Sizable as _};
use rox_canvas::{ImageFit, Projected};
use rox_core::settings::visuals;
use rox_design::assets::icons;
use rox_design::palette::deferred;
use rox_design::{palette, tokens};
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_panel_api::pace::{self, VisualRows as _};
use rox_panel_api::panel::{
    self, AppState, PanelChrome, PanelSettings, Query, ScrubState, ValueEdit,
};
use rox_panel_api::panel_settings;
use rox_panel_kit::frame_rate::{self, Readout};
use rox_panel_kit::ui::{self as settings_ui, PageBody, Section};
use rox_panel_kit::{choices_shared, picker, toggle};
use rox_services::renderers::HostKind;
use serde::{Deserialize, Serialize};

use crate::canvas::target::{
    self, Ask, CoverAsk, Fix, Key, Place, Pointer, Readiness, Reading, Shown,
};
use crate::canvas::target_settings::{self, fit_choices, scale_choices};
use crate::enable_card::{CardKey, EnableCard, card_key};
use crate::panels::canvas::{RENDERERS_PAGE, button_name, scroll_lines, suggests_rest};

pub const PANEL_NAME: &str = rox_core::settings::RENDERER_PANEL;

const DEFAULT_SIZE: [u32; 2] = [1280, 720];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sizing {
    Fixed,

    #[default]
    Panel,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RendererConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub sizing: Sizing,
    pub width: u32,
    pub height: u32,
    pub scaling: ImageFit,
    pub scale: u32,
    pub rests: bool,
    pub settings: serde_json::Value,

    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub aside: BTreeMap<String, serde_json::Value>,

    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub show_frame_rate: bool,

    /// The most frames a second it shows. None leaves it to the application's limits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_fps: Option<u32>,

    /// Set by a list of panels on the one it adds, which offers its signals once it shows.
    /// Never saved, so a layout that restores the panel doesn't ask again.
    #[serde(skip_serializing)]
    pub added: bool,
}

impl Default for RendererConfig {
    fn default() -> Self {
        RendererConfig {
            chrome: PanelChrome::default(),
            sizing: Sizing::Panel,
            width: DEFAULT_SIZE[0],
            height: DEFAULT_SIZE[1],
            scaling: ImageFit::Cover,
            scale: 100,
            rests: false,
            settings: serde_json::Value::Null,
            aside: BTreeMap::new(),
            show_frame_rate: false,
            max_fps: None,
            added: false,
        }
    }
}

type SizeInputs = (AnyWindowHandle, [(Entity<InputState>, Subscription); 2]);

enum Prompt {
    Enable {
        card: Box<EnableCard>,
        focus: FocusHandle,
    },
    Signals {
        name: String,
        words: Vec<String>,
        focus: FocusHandle,
    },
}

impl Prompt {
    fn focus(&self) -> &FocusHandle {
        match self {
            Prompt::Enable { focus, .. } | Prompt::Signals { focus, .. } => focus,
        }
    }

    fn cautious(&self) -> bool {
        match self {
            Prompt::Enable { card, .. } => card.cautious(),
            Prompt::Signals { .. } => false,
        }
    }
}

pub struct RendererPanel {
    state: AppState,
    config: RendererConfig,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    window: Option<AnyWindowHandle>,
    shown: Option<Shown>,
    reading: Reading,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    pressed: Rc<Cell<bool>>,
    menu: Option<(Point<Pixels>, Entity<PopupMenu>, Subscription)>,
    prompt: Option<Prompt>,
    size_inputs: Option<SizeInputs>,
    scrubs: HashMap<String, ScrubState>,
    fps_scrub: ScrubState,
    value_edit: ValueEdit,
    rate: Readout,
    rate_tick: Option<Task<()>>,
    _player: Subscription,
}

impl RendererPanel {
    pub fn new(state: AppState, config: RendererConfig, cx: &mut Context<Self>) -> Self {
        let mut was_running = None;
        let player = cx.observe(&state.player, move |this: &mut Self, player, cx| {
            if let Some(ask) = playing_cover(&this.state, cx)
                && this.reading.follow_cover(&ask)
                && let Some(target) = this.shown.as_ref().and_then(Shown::target)
            {
                target.cover(&ask);
            }
            if let Some(tempo) = target::playing_tempo(&this.state, cx)
                && this.reading.follow_tempo(&tempo)
                && let Some(target) = this.shown.as_ref().and_then(Shown::target)
            {
                target.tempo(&tempo);
            }
            if let Some(tags) = target::playing_tags(&this.state, cx)
                && this.reading.follow_tags(&tags)
                && let Some(target) = this.shown.as_ref().and_then(Shown::target)
            {
                target.tags(&tags);
            }

            let player = player.read(cx);
            let running =
                crate::canvas::routes::playback_running(player.is_playing(), player.queue_ended());
            if was_running.replace(running) != Some(running) && this.config.rests {
                cx.notify();
            }
        });

        let mut panel = RendererPanel {
            state,
            config,
            focus: cx.focus_handle(),
            tab_panel: None,
            window: None,
            shown: None,
            reading: Reading::default(),
            bounds: Rc::default(),
            pressed: Rc::default(),
            menu: None,
            prompt: None,
            size_inputs: None,
            scrubs: HashMap::new(),
            fps_scrub: ScrubState::default(),
            value_edit: ValueEdit::default(),
            rate: Readout::default(),
            rate_tick: None,
            _player: player,
        };
        panel.follow_rate(cx);
        panel
    }

    fn follow_rate(&mut self, cx: &mut Context<Self>) {
        if !self.config.show_frame_rate {
            self.rate_tick = None;
            self.rate = Readout::default();
            return;
        }

        if self.rate_tick.is_none() {
            self.rate_tick = Some(frame_rate::ticking(cx, Self::read_rate));
        }
    }

    fn read_rate(&mut self, cx: &mut Context<Self>) {
        let counts = self
            .shown
            .as_ref()
            .and_then(Shown::target)
            .map(target::Target::counts);
        let changed = match counts {
            Some(counts) => self.rate.sample(
                Instant::now(),
                &[counts.shown, counts.announced],
                &[counts.torn, counts.refused],
            ),
            None => {
                let had = self.rate.values().is_some();
                self.rate = Readout::default();
                had
            }
        };

        if changed {
            cx.notify();
        }
    }

    fn rate_chip(&self) -> Option<AnyElement> {
        if !self.config.show_frame_rate {
            return None;
        }
        let &[shown, sent, torn, refused] = self.rate.values()? else {
            return None;
        };

        let chip = frame_rate::chip(
            rox_i18n::t!("panel-frame-rate", fps = shown.to_string()),
            rox_i18n::t!(
                "canvas-target-frame-rate-detail",
                sent = sent.to_string(),
                torn = torn.to_string(),
                refused = refused.to_string()
            ),
            pace::held_line(visuals::frame_cap(self.config.max_fps)),
        );
        Some(chip.into_any_element())
    }

    fn renderer(&self) -> Option<&str> {
        target::renderer_id(&self.config.chrome.owner)
    }

    pub(crate) fn renderer_name(&self) -> Option<String> {
        let id = self.renderer()?;
        let named = rox_services::renderers::all()
            .into_iter()
            .find(|renderer| renderer.id == id)
            .map(|renderer| target::renderer_label(&renderer));

        Some(named.unwrap_or_else(|| id.to_string()))
    }

    fn choose(&mut self, owner: String, cx: &mut Context<Self>) -> bool {
        let off = target::renderer_id(&owner).map(Readiness::of) == Some(Readiness::Off);
        if owner != self.config.chrome.owner {
            self.config.rests = suggests_rest(&owner);
            let config = &mut self.config;
            target_settings::switch(
                &mut config.settings,
                &mut config.aside,
                &config.chrome.owner,
                &owner,
            );
            self.config.chrome.owner = owner;
            panel::refresh_tab_panel(&self.tab_panel, cx);
            self.save_config(cx);
        }

        cx.notify();
        off
    }

    fn save_config(&self, cx: &mut Context<Self>) {
        if let Some(tabs) = self.tab_panel.as_ref().and_then(WeakEntity::upgrade) {
            tabs.update(cx, |_, cx| cx.emit(PanelEvent::LayoutChanged));
        }
    }

    fn edit(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut RendererConfig)) {
        f(&mut self.config);
        self.save_config(cx);
        cx.notify();
    }

    fn pick(&mut self, owner: String, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;

        match self.choose(owner, cx) {
            true => self.ask_enable(window, cx),
            false => self.offer_signals(window, cx),
        }
    }

    fn ask_enable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(card) = self.renderer().and_then(EnableCard::for_renderer) else {
            panel_settings::open_app_page(RENDERERS_PAGE, window, cx);
            return;
        };

        let focus = cx.focus_handle();
        focus.focus(window);
        self.prompt = Some(Prompt::Enable {
            card: Box::new(card),
            focus,
        });
        cx.notify();
    }

    /// Asks in the panel's own window, for a choice made in its settings window.
    fn ask_later(
        &mut self,
        ask: fn(&mut Self, &mut Window, &mut Context<Self>),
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
                    window.activate_window();
                    me.update(cx, |this, cx| ask(this, window, cx)).ok();
                })
                .ok();
        });
    }

    fn confirm_enable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Prompt::Enable { card, .. }) = self.prompt.take() else {
            return;
        };

        card.accept(cx);
        self.offer_signals(window, cx);
        cx.notify();
    }

    fn offer_signals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let missing = self.missing_signals();
        if missing.is_empty() {
            return;
        }

        let name = self.renderer_name().unwrap_or_default();
        let words = target::words_for(&missing, &self.state.signals.pool());
        let focus = cx.focus_handle();
        focus.focus(window);
        self.prompt = Some(Prompt::Signals { name, words, focus });
        cx.notify();
    }

    fn missing_signals(&self) -> Vec<rox_viz::signal::Signal> {
        let Some(id) = self.renderer() else {
            return Vec::new();
        };

        rox_services::renderers::all()
            .into_iter()
            .find(|renderer| renderer.id == id && renderer.approved)
            .map(|renderer| {
                rox_services::renderers::signals_to_add(
                    &renderer.signals,
                    &self.state.signals.pool(),
                )
            })
            .unwrap_or_default()
    }

    fn confirm_signals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_prompt(window, cx);
        self.add_signals(cx);
    }

    fn add_signals(&mut self, cx: &mut Context<Self>) {
        let adding = self.missing_signals();
        if adding.is_empty() {
            return;
        }

        let hub = self.state.signals.clone();
        hub.edit(|pool| {
            crate::objects::merge_signals(pool, &adding);
        });
        rox_panel_api::signal_ui::persist_pool_soon(&hub, cx);
        log::info!("renderer panel: added {} signals it asks for", adding.len());
        cx.notify();
    }

    fn close_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt = None;
        window.focus(&self.focus);
        cx.notify();
    }

    fn renderer_menu(&self, window: &mut Window, cx: &mut Context<Self>) -> Entity<PopupMenu> {
        let choices = target::renderer_choices(&rox_services::renderers::all());
        let current = self.config.chrome.owner.clone();
        let me = cx.entity().downgrade();

        PopupMenu::build(window, cx, move |mut menu, _, _| {
            if choices.is_empty() {
                menu = menu.item(PopupMenuItem::label(rox_i18n::t!(
                    "canvas-target-panel-none"
                )));
            }

            for choice in &choices {
                let (me, picked) = (me.clone(), choice.owner.clone());
                menu = menu.item(
                    PopupMenuItem::new(choice.shown())
                        .checked(choice.owner == current)
                        .on_click(move |_, window, cx| {
                            me.update(cx, |this, cx| this.pick(picked.clone(), window, cx))
                                .ok();
                        }),
                );
            }
            menu
        })
    }

    fn open_picker(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let menu = self.renderer_menu(window, cx);
        menu.focus_handle(cx).focus(window);

        let dismissed = cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        });
        self.menu = Some((at, menu, dismissed));
        cx.notify();
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        if let Some(ask) = playing_cover(&self.state, cx)
            && self.reading.follow_cover(&ask)
            && let Some(target) = self.shown.as_ref().and_then(Shown::target)
        {
            target.cover(&ask);
        }
        if let Some(tempo) = target::playing_tempo(&self.state, cx)
            && self.reading.follow_tempo(&tempo)
            && let Some(target) = self.shown.as_ref().and_then(Shown::target)
        {
            target.tempo(&tempo);
        }
        if let Some(tags) = target::playing_tags(&self.state, cx)
            && self.reading.follow_tags(&tags)
            && let Some(target) = self.shown.as_ref().and_then(Shown::target)
        {
            target.tags(&tags);
        }

        let art = palette::art_theming()
            .then(|| palette::seed(self.state.player.entity_id()))
            .flatten();

        let settled = palette::settled();
        let stage = palette::surfaces_opaque().then_some(settled.bg_root);
        let colours = target::palette_line(&settled, art.as_ref(), stage);

        let player = self.state.player.read(cx);
        let running =
            crate::canvas::routes::playback_running(player.is_playing(), player.queue_ended());
        let time = || player.now_playing().map_or(0., |now| now.position_secs);
        self.reading
            .read(&self.state.signals, running, time, colours);
    }

    fn picture(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let owner = self.config.chrome.owner.clone();
        if target::renderer_id(&owner).is_none() && target::share_id(&owner).is_none() {
            if let Some(old) = self.shown.take() {
                old.release(window, cx);
            }
            return None;
        }

        let size = match self.config.sizing {
            Sizing::Fixed => target::Sizing::Fixed([self.config.width, self.config.height]),
            Sizing::Panel => target::Sizing::Follow(self.config.scale),
        };
        let device = visuals::density(window.scale_factor());
        let key = Key::new(owner, size, device);
        if self.shown.as_ref().is_some_and(|shown| *shown.key() != key)
            && let Some(old) = self.shown.take()
        {
            old.release(window, cx);
        }

        let bounds = self.bounds.get();
        let panel = [f32::from(bounds.size.width), f32::from(bounds.size.height)];
        if panel[0] <= 0. || panel[1] <= 0. {
            return None;
        }

        let ceiling = match size {
            target::Sizing::Follow(percent) => target::ceiling(cx, device, percent),
            target::Sizing::Fixed(size) => size,
        };
        let place = Place {
            face: Projected {
                corners: [
                    [0., 0.],
                    [panel[0], 0.],
                    [panel[0], panel[1]],
                    [0., panel[1]],
                ],
                depth: 0.,
                scale: 1.,
                opacity: 1.,
            },
            room: panel.map(|side| side * device),
            fit: self.config.scaling,
            pressed: self.pressed.get(),
            ceiling,
            settings: &self.config.settings,
            fill: true,
            max_fps: pace::fps(self.config.max_fps),
        };
        let rest = self.config.rests && !self.reading.playing();

        let shown = self
            .shown
            .get_or_insert_with(|| Shown::new(key, HostKind::Panel));
        let (view, _) = shown.paint(place, rest, self.reading.feed(), cx);
        view
    }

    fn status(&self) -> Option<target::Status> {
        if self.renderer().is_none() && target::share_id(&self.config.chrome.owner).is_none() {
            return None;
        }

        Some(
            self.shown
                .as_ref()
                .and_then(Shown::target)
                .map_or(target::Status::Paused, target::Target::status),
        )
    }

    fn point(&mut self, at: [f32; 2], pointer: impl FnOnce([f32; 2]) -> Pointer) {
        let size = self.bounds.get().size;
        let room = [f32::from(size.width), f32::from(size.height)];
        if room[0] <= 0. || room[1] <= 0. {
            return;
        }

        let across = [at[0] / room[0], at[1] / room[1]];
        self.aim(pointer(across));
    }

    fn leave(&mut self) {
        self.aim(Pointer::Leave);
    }

    fn aim(&mut self, pointer: Pointer) {
        let Some(shown) = self.shown.as_mut() else {
            return;
        };

        if let Some(pointer) = shown.aim(pointer)
            && let Some(target) = shown.target()
        {
            target.point(pointer);
        }
    }

    fn local(&self, position: Point<Pixels>) -> [f32; 2] {
        let origin = self.bounds.get().origin;
        [
            f32::from(position.x - origin.x),
            f32::from(position.y - origin.y),
        ]
    }

    fn empty_state(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let status = self.status();
        let installed = status.is_some() || !rox_services::renderers::all().is_empty();
        let target::Prompt { words, ask } =
            target::prompt_for(self.renderer(), status.as_ref(), installed)?;
        let button = ask.map(|ask| target::ask_button(ask, Self::answer, cx));

        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(tokens::SPACE_SM)
                .p(tokens::SPACE_MD)
                .child(
                    div()
                        .text_sm()
                        .text_center()
                        .text_color(palette::text_muted())
                        .child(words),
                )
                .children(button)
                .into_any_element(),
        )
    }

    fn answer(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        match ask {
            Ask::Pick => {
                let at = window.mouse_position();
                self.open_picker(at, window, cx)
            }
            Ask::Fix(fix) => self.fix(fix, window, cx),
        }
    }

    fn fix(&mut self, fix: Fix, window: &mut Window, cx: &mut Context<Self>) {
        match fix {
            Fix::SwitchOn => self.ask_enable(window, cx),
            Fix::Agree => {
                target::agree(&self.config.chrome.owner);
                cx.notify();
            }
            Fix::Settings => panel_settings::open_app_page(RENDERERS_PAGE, window, cx),
            Fix::StartAgain => {
                if let Some(target) = self.shown.as_ref().and_then(Shown::target) {
                    target.start_again();
                }
                cx.notify();
            }
            Fix::Addons => {
                if let Some(id) = self.renderer() {
                    crate::addons_window::open_renderer(id, cx);
                }
            }
        }
    }

    fn menu_layer(&self, window: &Window) -> Option<AnyElement> {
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

    fn prompt_layer(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let prompt = self.prompt.as_ref()?;
        let cautious = prompt.cautious();
        let cancel = settings_ui::dialog_button(
            rox_i18n::t!("workspace-dialog-cancel"),
            cautious,
            cx.listener(|this, _, window, cx| this.close_prompt(window, cx)),
        );

        let (body, buttons, width) = match prompt {
            Prompt::Enable { card, .. } => {
                let switch_on = crate::enable_card::switch_on_button(
                    cautious,
                    cx.listener(|this, _, window, cx| this.confirm_enable(window, cx)),
                );
                (
                    card.body(),
                    vec![cancel, switch_on],
                    crate::enable_card::WIDTH,
                )
            }

            Prompt::Signals { name, words, .. } => {
                let line = |text: SharedString| {
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(text)
                };
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_SM)
                    .child(div().child(rox_i18n::t!(
                        "canvas-target-signals-title",
                        name = name.as_str()
                    )))
                    .child(line(rox_i18n::t!("canvas-target-signals-body")))
                    .children(
                        words
                            .iter()
                            .map(|word| line(SharedString::from(word.clone()))),
                    );
                let not_now = settings_ui::dialog_button(
                    rox_i18n::t!("canvas-target-signals-not-now"),
                    false,
                    cx.listener(|this, _, window, cx| this.close_prompt(window, cx)),
                );
                let add = settings_ui::dialog_button(
                    rox_i18n::t!("canvas-target-signals-confirm"),
                    true,
                    cx.listener(|this, _, window, cx| this.confirm_signals(window, cx)),
                );
                (body, vec![not_now, add], 360.)
            }
        };

        let keys = cx.listener(|this: &mut Self, event: &gpui::KeyDownEvent, window, cx| {
            let key = event.keystroke.key.as_str();
            let does = match this.prompt {
                Some(Prompt::Enable { .. }) => card_key(key),
                _ if key == "escape" => CardKey::Cancel,
                _ => CardKey::Pass,
            };

            match does {
                CardKey::Cancel => {
                    this.close_prompt(window, cx);
                    cx.stop_propagation();
                }
                CardKey::Swallow => cx.stop_propagation(),
                CardKey::Pass => {}
            }
        });

        Some(crate::canvas::overlay::dialog_layer(
            "renderer-panel-dialog",
            Some(prompt.focus()),
            body,
            buttons,
            width,
            window.bounds().size,
            keys,
        ))
    }

    fn size_inputs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Entity<InputState>; 2] {
        if let Some((made_in, inputs)) = &self.size_inputs
            && *made_in == window.window_handle()
        {
            return [inputs[0].0.clone(), inputs[1].0.clone()];
        }

        let mut field = |axis: usize, value: u32| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(value.to_string()));

            let events = cx.subscribe(
                &input,
                move |this: &mut Self, input, event: &InputEvent, cx| {
                    if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        return;
                    }
                    let Ok(typed) = input.read(cx).value().trim().parse::<u32>() else {
                        return;
                    };

                    let range = match axis {
                        0 => rox_services::renderers::WIDTHS,
                        _ => rox_services::renderers::HEIGHTS,
                    };
                    let pixels = typed.clamp(*range.start(), *range.end());
                    this.edit(cx, |config| match axis {
                        0 => config.width = pixels,
                        _ => config.height = pixels,
                    });
                },
            );
            (input, events)
        };

        let inputs = [field(0, self.config.width), field(1, self.config.height)];
        let both = [inputs[0].0.clone(), inputs[1].0.clone()];
        self.size_inputs = Some((window.window_handle(), inputs));
        both
    }
}

pub(crate) fn playing_cover(state: &AppState, cx: &App) -> Option<CoverAsk> {
    let player = state.player.read(cx);
    let now = player.now_playing();
    if now.is_none() && player.is_active() && !player.queue_ended() {
        return None;
    }

    let track = now.map(|now| now.key.path);
    let store = state.thumbs.read(cx).store_conn();
    Some(CoverAsk::new(track, store))
}

impl PanelSettings for RendererPanel {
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

    fn default_title(&self) -> Option<SharedString> {
        self.renderer_name().map(SharedString::from)
    }

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[("Source", icons::MONITOR_PLAY)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let [width_input, height_input] = self.size_inputs(window, cx);

        let mut rows: Vec<(String, SharedString)> =
            target::renderer_choices(&rox_services::renderers::all())
                .into_iter()
                .map(|choice| (choice.owner.clone(), choice.shown()))
                .collect();
        let owner = self.config.chrome.owner.clone();
        if !rows.iter().any(|(listed, _)| *listed == owner) {
            let shown = target::absent_label(&owner);
            rows.insert(0, (owner.clone(), shown));
        }

        let renderer = picker(
            "renderer-panel-renderer",
            owner,
            rows,
            false,
            |this: &mut Self, picked: String, cx| match this.choose(picked, cx) {
                true => this.ask_later(Self::ask_enable, cx),
                false if this.missing_signals().is_empty() => {}
                false => this.ask_later(Self::offer_signals, cx),
            },
            cx,
        );

        let sizings = [
            (rox_i18n::t!("canvas-target-panel-match"), Sizing::Panel),
            (rox_i18n::t!("canvas-target-panel-fixed"), Sizing::Fixed),
        ];
        let sizing = choices_shared(
            &sizings,
            self.config.sizing,
            |this: &mut Self, sizing, cx| this.edit(cx, |config| config.sizing = sizing),
            cx,
        );

        let scale = choices_shared(
            &scale_choices(),
            self.config.scale,
            |this: &mut Self, scale, cx| this.edit(cx, |config| config.scale = scale),
            cx,
        );

        let fit = choices_shared(
            &fit_choices(),
            self.config.scaling,
            |this: &mut Self, fit, cx| this.edit(cx, |config| config.scaling = fit),
            cx,
        );

        let presets: Vec<(SharedString, [u32; 2])> = crate::canvas::overlay::TARGET_PRESETS
            .iter()
            .map(|(label, size)| (SharedString::from(*label), *size))
            .collect();
        let chips = choices_shared(
            &presets,
            [self.config.width, self.config.height],
            |this: &mut Self, [width, height]: [u32; 2], cx| {
                this.size_inputs = None;
                this.edit(cx, |config| {
                    config.width = width;
                    config.height = height;
                });
            },
            cx,
        );
        let size_fields = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(div().w(px(72.)).child(Input::new(&width_input).small()))
            .child(div().text_color(palette::text_muted()).child("x"))
            .child(div().w(px(72.)).child(Input::new(&height_input).small()));

        let fixed = self.config.sizing == Sizing::Fixed;
        let rests = toggle(
            self.config.rests,
            |this: &mut Self, on, cx| this.edit(cx, |config| config.rests = on),
            cx,
        );
        let frame_rate = toggle(
            self.config.show_frame_rate,
            |this: &mut Self, on, cx| {
                this.edit(cx, |config| config.show_frame_rate = on);
                this.follow_rate(cx);
            },
            cx,
        );

        let max_fps = self.config.max_fps;
        let rate = pace::max_fps_control(
            &self.fps_scrub,
            &self.value_edit,
            max_fps,
            |this: &mut Self, fps, cx| this.edit(cx, |config| config.max_fps = fps),
            cx,
        );

        let settings = self.setting_rows(cx);

        let missing = self.missing_signals();
        let signals = (!missing.is_empty()).then(|| {
            let words = target::words_for(&missing, &self.state.signals.pool());
            let add = settings_ui::small_button(
                rox_i18n::t!("canvas-target-signals-add"),
                icons::PLUS,
                false,
                cx.listener(|this, _, _, cx| this.add_signals(cx)),
            )
            .keyed("renderer-panel-signals-add");
            let line = rox_i18n::t!("canvas-target-signals-missing", signals = words.join(", "));
            (line, add)
        });

        let page = PageBody::new().section(Section::new(
            q,
            icons::MONITOR_PLAY,
            rox_i18n::t!("panel-catalog-renderer"),
            None,
            |rows| {
                rows.keyed(
                    "canvas-target-panel-renderer",
                    &["renderer", "program", "draw"],
                    renderer,
                )
                .when_some(signals, |rows, (line, add)| {
                    rows.row_dyn(
                        &["signals", "pool", "music"],
                        rox_i18n::t!("canvas-target-signals"),
                        Some(line),
                        add,
                    )
                })
                .keyed(
                    "canvas-target-panel-sizing",
                    &["resolution", "size", "pixels", "follow", "match"],
                    sizing,
                )
                .when(fixed, |rows| {
                    rows.keyed(
                        "canvas-target-resolution",
                        &["resolution", "size", "720p", "1080p", "4k"],
                        chips,
                    )
                    .keyed(
                        "canvas-target-panel-size",
                        &["width", "height", "pixels"],
                        size_fields,
                    )
                })
                .when(!fixed, |rows| {
                    rows.scale_row(
                        "canvas-target-scale",
                        &["scale", "resolution", "sharp", "percent"],
                        scale,
                    )
                })
                .keyed(
                    "canvas-target-fit",
                    &["fit", "fill", "crop", "letterbox", "stretch"],
                    fit,
                )
                .keyed(
                    "canvas-target-rests",
                    &["pause", "music", "stop", "idle"],
                    rests,
                )
                .max_fps_row(
                    "panel-max-fps",
                    &["fps", "frame rate", "maximum", "performance", "cost"],
                    rate,
                    max_fps,
                )
                .keyed(
                    "canvas-target-panel-frame-rate",
                    &["fps", "frames", "torn", "refused", "performance"],
                    frame_rate,
                )
            },
        ));

        if settings.is_empty() {
            return page;
        }
        page.section(Section::new(
            q,
            icons::SETTINGS,
            rox_i18n::t!("canvas-target-settings"),
            None,
            |rows| {
                settings.into_iter().fold(rows, |rows, row| {
                    let title = row.title.clone();
                    rows.row_dyn(&[title.as_ref()], row.title, None, row.control)
                })
            },
        ))
    }
}

impl RendererPanel {
    fn setting_rows(&mut self, cx: &mut Context<Self>) -> Vec<target_settings::SettingRow> {
        let Some(id) = self.renderer() else {
            return Vec::new();
        };
        let Some(renderer) = rox_services::renderers::all()
            .into_iter()
            .find(|renderer| renderer.id == id)
        else {
            return Vec::new();
        };

        let set = |this: &mut Self, key: &str, value: serde_json::Value, cx: &mut Context<Self>| {
            this.edit(cx, |config| {
                config.settings = target_settings::with(&config.settings, key, value);
            });
        };

        let scrubs = &mut self.scrubs;
        let mut scrub = |key: &str| scrubs.entry(key.to_string()).or_default().clone();
        target_settings::setting_rows(
            &renderer.settings,
            &self.config.settings,
            &mut scrub,
            &self.value_edit,
            set,
            cx,
        )
    }
}

impl EventEmitter<PanelEvent> for RendererPanel {}

impl Focusable for RendererPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for RendererPanel {
    fn panel_name(&self) -> &'static str {
        PANEL_NAME
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let named = self
            .renderer_name()
            .map(SharedString::from)
            .unwrap_or_else(|| rox_i18n::t!("panel-catalog-renderer"));
        panel::title_text(self.config.chrome.title.as_deref(), named)
    }

    rox_panel_api::chrome_panel!();

    fn inner_padding(&self, _cx: &App) -> bool {
        false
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
        self.menu = None;
        self.leave();

        match rox_dock::panel_moving() {
            true => {
                if let Some(shown) = &self.shown {
                    shown.carry(window, cx);
                }
            }
            false => {
                if let Some(shown) = self.shown.take() {
                    shown.release(window, cx);
                }
            }
        }
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let renderers = self.renderer_menu(window, cx);
        let menu = menu.item(
            PopupMenuItem::submenu(rox_i18n::t!("canvas-target-renderer"), renderers)
                .icon(Icon::default().path(icons::MONITOR_PLAY)),
        );
        let menu = panel_settings::rename_item(
            menu,
            &cx.entity(),
            self,
            self.tab_panel.clone(),
            window,
            cx,
        );
        let menu = panel_settings::settings_item(menu, &cx.entity(), cx);
        let menu = panel::duplicate_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            |this, _window, cx| {
                let (state, config) = {
                    let panel = this.read(cx);
                    (panel.state.clone(), panel.config.clone())
                };
                RendererPanel::new(state, config, cx)
            },
        );
        panel::popout_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }
}

impl Render for RendererPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());
        if std::mem::take(&mut self.config.added) && !self.missing_signals().is_empty() {
            self.ask_later(Self::offer_signals, cx);
        }
        self.read(cx);
        let picture = self.picture(window, cx);
        let empty = self.empty_state(cx);
        let rate = self.rate_chip();
        let menu = self.menu_layer(window);
        let prompt = self.prompt_layer(window, cx);

        // Bounds land a frame late, and gpui drops a notify made while the window draws.
        let me = cx.entity_id();
        let captured = self.bounds.clone();
        let pressed = self.pressed.clone();
        let watch = canvas(
            move |bounds, _, cx| {
                if captured.get() != bounds {
                    #[cfg(debug_assertions)]
                    if target::tracing() {
                        log::info!(
                            "trace panel: at {} bounds {:?}",
                            rox_frames::clock_ns(),
                            bounds.size
                        );
                    }
                    captured.set(bounds);
                    cx.defer(move |cx| cx.notify(me));
                }
            },
            move |_, _, window, _| {
                let down = pressed.clone();
                window.on_mouse_event(move |_: &MouseDownEvent, phase, _, _| {
                    if phase.bubble() {
                        down.set(true);
                    }
                });
                // Capture: dropping a dragged tab stops the release before it bubbles here.
                let up = pressed.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, _| {
                    if phase.capture() {
                        up.set(false);
                    }
                });
            },
        )
        .absolute()
        .size_full();

        let body = div()
            .id("renderer-panel")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(palette::bg_root())
            .track_focus(&self.focus)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, _| {
                let at = this.local(event.position);
                this.point(at, Pointer::Move);
            }))
            .on_hover(cx.listener(|this, hovered: &bool, _, _| {
                if !hovered {
                    this.leave();
                }
            }))
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, _| {
                let at = this.local(event.position);
                let lines = scroll_lines(event.delta);
                this.point(at, |spot| Pointer::Scroll(spot, lines));
            }));

        let buttons = [
            MouseButton::Left,
            MouseButton::Middle,
            MouseButton::Navigate(NavigationDirection::Back),
            MouseButton::Navigate(NavigationDirection::Forward),
        ];
        let body = buttons
            .into_iter()
            .fold(body, |body, button| {
                body.on_mouse_down(
                    button,
                    cx.listener(move |this, event: &MouseDownEvent, _, _| {
                        let at = this.local(event.position);
                        this.point(at, |spot| Pointer::Down(spot, button_name(button)));
                    }),
                )
                .on_mouse_up(
                    button,
                    cx.listener(move |this, event: &MouseUpEvent, _, _| {
                        let at = this.local(event.position);
                        this.point(at, |spot| Pointer::Up(spot, button_name(button)));
                    }),
                )
            })
            .child(watch)
            .children(picture)
            .children(empty)
            .children(rate)
            .children(menu)
            .children(prompt);

        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, move || div().size_full().child(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_panel_follows_the_panel_covered_and_runs_through_pauses() {
        let config = RendererConfig::default();
        assert_eq!(config.sizing, Sizing::Panel);
        assert_eq!(config.scale, 100);
        assert_eq!(config.scaling, ImageFit::Cover);
        assert!(!config.rests);
        assert!(!config.show_frame_rate);
        assert!(config.chrome.owner.is_empty());
        assert!(config.settings.is_null());
    }

    #[test]
    fn a_panel_saved_before_renderers_kept_their_own_settings_reads_as_it_was() {
        let saved = serde_json::json!({
            "owner": "plugin:plasma",
            "settings": { "look": "ember", "rate": 30 },
        });
        let config: RendererConfig = serde_json::from_value(saved).unwrap();

        assert_eq!(
            config.settings,
            serde_json::json!({ "look": "ember", "rate": 30 })
        );
        assert!(config.aside.is_empty());
        let written = serde_json::to_value(&config).unwrap();
        assert!(
            written.get("aside").is_none(),
            "nothing aside is nothing written"
        );
    }

    #[test]
    fn a_panel_added_from_a_list_offers_its_signals_and_never_saves_that() {
        let preset = crate::panel_catalog::renderer_preset("bars");
        let config: RendererConfig =
            serde_json::from_value(preset.panel["info"]["panel"].clone()).unwrap();
        assert!(config.added);

        let written = serde_json::to_value(&config).unwrap();
        assert!(written.get("added").is_none());
        let restored: RendererConfig = serde_json::from_value(written).unwrap();
        assert!(!restored.added, "a restored panel doesn't ask");
    }

    #[test]
    fn the_config_saves_the_renderer_as_its_owner() {
        let config = RendererConfig {
            chrome: PanelChrome {
                owner: "plugin:bars".into(),
                ..PanelChrome::default()
            },
            sizing: Sizing::Panel,
            scaling: ImageFit::Stretch,
            scale: 150,
            rests: true,
            settings: serde_json::json!({ "look": "ice" }),
            ..RendererConfig::default()
        };

        let saved = serde_json::to_value(&config).unwrap();
        assert_eq!(saved["owner"], "plugin:bars");
        assert_eq!(saved["sizing"], "panel");
        assert_eq!(saved["scaling"], "stretch");
        assert_eq!(saved["scale"], 150);
        assert_eq!(saved["settings"]["look"], "ice");

        assert!(
            saved.get("show_frame_rate").is_none(),
            "off is nothing written"
        );

        let back: RendererConfig = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(back.chrome.owner, "plugin:bars");
        assert!(back.rests);

        let dump = serde_json::json!({
            "panel_name": PANEL_NAME,
            "children": [],
            "info": { "panel": saved },
        });
        assert_eq!(rox_core::settings::roxo::requires(&dump), ["renderer/bars"]);
    }
}
