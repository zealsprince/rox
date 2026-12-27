pub(crate) mod playback;
pub(crate) mod seek;
mod track_info;
mod volume;

pub use playback::{
    PITCHES, SPEEDS, TransportConfig, TransportPanel, builtin_presets as playback_presets,
    is_speed, pitch_label, speed_label,
};
pub use seek::{SeekConfig, SeekStripPanel, builtin_presets as seek_presets};
pub use track_info::{
    InfoPiece, TrackInfoConfig, TrackInfoPanel, builtin_presets as track_info_presets,
};
pub use volume::{VolumeConfig, VolumePanel, builtin_presets as volume_presets};

use rox_panel_kit::config::default_true;

use gpui::{App, Entity, ScrollDelta, ScrollWheelEvent};

use crate::player::Player;

/// How far the wheel turned. A notch is 3 lines.
pub fn wheel_notches(event: &ScrollWheelEvent) -> f32 {
    let lines = match event.delta {
        ScrollDelta::Lines(lines) => lines.y,
        ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / 20.0,
    };
    lines / 3.0
}

/// A notch steps 5%.
pub fn volume_wheel(player: &Entity<Player>, event: &ScrollWheelEvent, cx: &mut App) {
    let notches = wheel_notches(event);
    player.update(cx, |player, cx| player.nudge_volume(notches * 0.05, cx));
}

macro_rules! transport_panel {
    ($panel:ty, $name:literal, $title:expr, min_w = $min_w:literal) => {
        transport_panel!($panel, $name, $title, min_w = |_: &$panel| px($min_w));
    };
    ($panel:ty, $name:literal, $title:expr, min_w = $min_w:expr) => {
        transport_panel!(
            $panel,
            $name,
            $title,
            min_w = $min_w,
            min_h = |_: &$panel| rox_dock::resizable::PANEL_MIN_SIZE
        );
    };
    ($panel:ty, $name:literal, $title:expr, min_w = $min_w:expr, min_h = $min_h:expr) => {
        impl EventEmitter<PanelEvent> for $panel {}

        impl Focusable for $panel {
            fn focus_handle(&self, _cx: &App) -> FocusHandle {
                self.focus.clone()
            }
        }

        impl Panel for $panel {
            fn panel_name(&self) -> &'static str {
                $name
            }

            rox_panel_api::opens_settings!();

            fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
                panel::title_text(self.config.chrome.title.as_deref(), $title)
            }

            rox_panel_api::chrome_panel!();

            fn inner_padding(&self, _cx: &App) -> bool {
                false
            }

            fn min_size(&self, _cx: &App) -> gpui::Size<Pixels> {
                crate::panel::chrome_min_size(
                    &self.config.chrome,
                    gpui::size(($min_w)(self), ($min_h)(self)),
                )
            }

            fn on_added_to(
                &mut self,
                tab_panel: WeakEntity<TabPanel>,
                _window: &mut Window,
                cx: &mut Context<Self>,
            ) {
                self.tab_panel = Some(tab_panel.clone());
                self.state
                    .tab_hosts
                    .update(cx, |hosts, _| hosts.report(tab_panel));
            }

            fn on_removed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
                self.tab_panel = None;
            }

            fn dropdown_menu(
                &mut self,
                menu: PopupMenu,
                _window: &mut Window,
                cx: &mut Context<Self>,
            ) -> PopupMenu {
                let menu = self.config_menu(menu, _window, cx);
                let menu = panel_settings::rename_item(
                    menu,
                    &cx.entity(),
                    self,
                    self.tab_panel.clone(),
                    _window,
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
                        <$panel>::new(state, config, cx)
                    },
                );
                panel::popout_item(
                    menu,
                    &cx.entity(),
                    self.tab_panel.clone(),
                    self.state.clone(),
                    _window,
                )
            }
        }
    };
}
pub(crate) use transport_panel;
