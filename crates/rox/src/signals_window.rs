use std::sync::Arc;

use gpui::{
    App, Bounds, Context, Div, Entity, Global, ScrollHandle, Subscription, Window, WindowHandle,
    div, prelude::*, px, size,
};
use gpui_component::Root;
use gpui_component::scroll::Scrollbar;

use rox_viz::signal::SignalHub;

use rox_core::settings::{Settings, SignalsWindowState};
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, AppState};
use rox_panel_api::signal_ui::{self, SignalHost, SignalUi};
use rox_panel_kit::ValueEdit;
use rox_panels::spectrum::{self, Labels, SpectrumConfig, SpectrumPanel};

const MIN: gpui::Size<gpui::Pixels> = gpui::Size {
    width: px(520.),
    height: px(420.),
};

const SPECTRUM_H: f32 = 132.;

struct OpenSignals(WindowHandle<Root>);

impl Global for OpenSignals {}

/// Deferred: reading the front workspace mid-update panics.
pub fn open(cx: &mut App) {
    cx.defer(open_now);
}

fn open_now(cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenSignals>() {
        let handle = open.0;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
    }

    let state = rox_panel_api::windows::front_workspace(cx).map(|(_, state)| state);
    let saved = Settings::load().windows.signals;
    let (width, height) = saved
        .filter(|s| s.width >= f32::from(MIN.width) && s.height >= f32::from(MIN.height))
        .map(|s| (s.width, s.height))
        .unwrap_or((720., 700.));
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let handle = panel::open_child_window(
        cx,
        || rox_i18n::t!("signals-window-title"),
        bounds,
        Some(MIN),
        move |window, cx| cx.new(|cx| SignalsWindow::new(state, window, cx)),
    );
    cx.set_global(OpenSignals(handle));
}

struct SignalsWindow {
    state: Option<AppState>,
    hub: Arc<SignalHub>,
    signal_ui: SignalUi,
    value_edit: ValueEdit,
    spectrum: Option<Entity<SpectrumPanel>>,
    spectrum_config: SpectrumConfig,
    /// How many signals last drew, so a new one at the foot scrolls into view.
    shown: usize,
    scroll: ScrollHandle,
    _player_changed: Option<Subscription>,
    _pool_changed: Subscription,
}

impl SignalsWindow {
    fn new(state: Option<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        rox_panel_api::windows::on_close(window, cx, |window, _| {
            let frame = window.window_bounds().get_bounds();
            Settings::update(move |s| {
                let saved = s
                    .windows
                    .signals
                    .get_or_insert_with(SignalsWindowState::default);
                saved.width = frame.size.width.into();
                saved.height = frame.size.height.into();
            });
            true
        });
        let _player_changed = state.as_ref().map(|state| {
            rox_services::player::observe_clock(&state.player, cx, |_, _, cx| cx.notify())
        });
        let hub = state
            .as_ref()
            .map(|state| state.signals.clone())
            .unwrap_or_else(|| Arc::new(SignalHub::unfed(Settings::load().look.bundle.signals)));

        let spectrum_config = SpectrumConfig {
            labels: Labels::Freq,
            freeze: true,
            ..SpectrumConfig::default()
        };
        let spectrum = state.as_ref().map(|state| {
            let config = spectrum_config.clone();
            cx.new(|cx| SpectrumPanel::new(state.clone(), config, cx))
        });
        SignalsWindow {
            state,
            hub,
            signal_ui: SignalUi::default(),
            value_edit: ValueEdit::default(),
            spectrum,
            spectrum_config,
            shown: usize::MAX,
            scroll: ScrollHandle::new(),
            _player_changed,
            _pool_changed: signal_ui::observe_pool(cx),
        }
    }

    fn transport(&self, cx: &mut Context<Self>) -> Option<Div> {
        let state = self.state.as_ref()?;
        let strip = panel::transport_strip(&state.player.clone(), &state.library.clone(), cx);
        Some(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .justify_center()
                .child(strip),
        )
    }

    fn step(&self, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.state.as_ref() else {
            return false;
        };
        let player = state.player.read(cx);
        if player.is_playing() {
            return false;
        }
        self.hub
            .pool()
            .iter()
            .any(|signal| self.hub.raw_value(signal.id).unwrap_or(0.0) > 0.001)
    }
}

impl SignalHost for SignalsWindow {
    fn hub(&self) -> &Arc<SignalHub> {
        &self.hub
    }

    fn signal_ui(&self) -> &SignalUi {
        &self.signal_ui
    }

    fn signal_ui_mut(&mut self) -> &mut SignalUi {
        &mut self.signal_ui
    }

    fn value_edit(&self) -> &ValueEdit {
        &self.value_edit
    }
}

impl Render for SignalsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self
            .state
            .as_ref()
            .map(|state| state.player.entity_id())
            .unwrap_or_else(|| cx.entity().entity_id());
        palette::note_focus(player, window.is_window_active(), cx);
        if self.step(cx) {
            window.request_animation_frame();
        }
        signal_ui::sync(self);

        let count = self.hub.pool().len();
        if count > self.shown {
            self.scroll.scroll_to_bottom();
        }
        self.shown = count;

        let orphaned = self.state.is_none();
        // Everything builds inside the closure, or it reads the palette before the tint.
        panel::window_body(player, || {
            let header = signal_ui::signals_header(self, cx);
            let list = signal_ui::signals_list(self, cx);
            let transport = self.transport(cx);
            let config = &self.spectrum_config;
            let bands: Vec<Div> = signal_ui::open_bands(self)
                .into_iter()
                .map(|band| {
                    spectrum::band_overlay(
                        config,
                        band.lo,
                        band.hi,
                        Some(band.label),
                        band.dragging,
                    )
                })
                .collect();
            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .children(self.spectrum.clone().map(|spectrum| {
                    div()
                        .flex_none()
                        .relative()
                        .h(px(SPECTRUM_H))
                        .m(tokens::SPACE_MD)
                        .mb_0()
                        .rounded(tokens::RADIUS)
                        .overflow_hidden()
                        .child(spectrum)
                        .children(bands)
                }))
                .when_some(transport, |d, transport| {
                    d.child(
                        div()
                            .flex_none()
                            .px(tokens::SPACE_MD)
                            .pt(tokens::SPACE_MD)
                            .child(transport),
                    )
                })
                .child(
                    div()
                        .flex_none()
                        .px(tokens::SPACE_MD)
                        .pt(tokens::SPACE_MD)
                        .child(header),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .child(
                            div()
                                .id("signals")
                                .size_full()
                                .flex()
                                .flex_col()
                                .gap(tokens::SPACE_MD)
                                .p(tokens::SPACE_MD)
                                .overflow_y_scroll()
                                .track_scroll(&self.scroll)
                                .child(list),
                        )
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .child(Scrollbar::vertical(&self.scroll)),
                        ),
                )
                .when(orphaned, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .px(tokens::SPACE_MD)
                            .py(tokens::SPACE_SM)
                            .border_t_1()
                            .border_color(palette::border())
                            .text_xs()
                            .text_color(palette::tone_warn())
                            .child(rox_i18n::t!("signals-no-library")),
                    )
                })
                .into_any_element()
        })
    }
}
