//! The Send section on a panel's Behavior page: sending the panel to another program on this
//! computer. Shown only where rox has something to send to, and only for a panel that can be
//! sent without anything happening twice.

use std::rc::Rc;

use super::*;
use crate::share::{self, SendConfig, SendState};

pub(super) struct SendFields {
    name: Entity<InputState>,
    width: Entity<InputState>,
    height: Entity<InputState>,
    scale: Entity<InputState>,
    /// The key the fields were last filled from, so another panel's values never linger.
    filled: Option<String>,
    _events: Vec<Subscription>,
}

#[derive(Clone, Copy)]
enum Field {
    Name,
    Width,
    Height,
    Scale,
}

impl SendFields {
    pub(super) fn new(window: &mut Window, cx: &mut Context<PanelSettingsWindow>) -> SendFields {
        let input = |window: &mut Window, cx: &mut Context<PanelSettingsWindow>| {
            cx.new(|cx| InputState::new(window, cx))
        };
        let (name, width, height, scale) = (
            input(window, cx),
            input(window, cx),
            input(window, cx),
            input(window, cx),
        );

        let watch = |input: &Entity<InputState>,
                     field: Field,
                     window: &mut Window,
                     cx: &mut Context<PanelSettingsWindow>| {
            cx.subscribe_in(
                input,
                window,
                move |this, input, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.send_edited(input, field, window, cx);
                    }
                },
            )
        };
        let _events = vec![
            watch(&name, Field::Name, window, cx),
            watch(&width, Field::Width, window, cx),
            watch(&height, Field::Height, window, cx),
            watch(&scale, Field::Scale, window, cx),
        ];

        SendFields {
            name,
            width,
            height,
            scale,
            filled: None,
            _events,
        }
    }
}

impl PanelSettingsWindow {
    fn send_target(&self, cx: &App) -> Option<(Rc<dyn share::Host>, Facts)> {
        let host = share::host(cx)?;
        let facts = self.panel.read(cx)?;
        host.sendable(facts.name).then_some((host, facts))
    }

    fn send_config(&self, cx: &App) -> Option<(String, SendConfig)> {
        let (host, facts) = self.send_target(cx)?;
        let key = facts.chrome.send?;
        let config = host.config(&key)?;
        Some((key, config))
    }

    fn set_sending(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some((host, facts)) = self.send_target(cx) else {
            return;
        };

        let key = match facts
            .chrome
            .send
            .clone()
            .filter(|key| share::valid_key(key))
        {
            Some(key) => key,
            None => {
                let key = share::new_key();
                let set = key.clone();
                self.panel.edit(
                    Edit::Chrome(Box::new(move |chrome| chrome.send = Some(set))),
                    cx,
                );
                key
            }
        };

        // Zero width and height take the panel's own size when sending starts.
        let config = match host.config(&key) {
            Some(config) => SendConfig { on, ..config },
            None => SendConfig {
                on,
                name: facts.label().chars().take(share::NAME_MAX).collect(),
                width: 0,
                height: 0,
                scale: 100,
            },
        };
        host.set(&key, config, cx);
        cx.notify();
    }

    fn send_edited(
        &mut self,
        input: &Entity<InputState>,
        field: Field,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((key, mut config)) = self.send_config(cx) else {
            return;
        };
        let Some(host) = share::host(cx) else {
            return;
        };

        let raw = input.read(cx).value().to_string();
        let number = || -> Option<u32> {
            let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
            digits.parse().ok()
        };
        match field {
            Field::Name => {
                let name: String = raw.trim().chars().take(share::NAME_MAX).collect();
                if name.is_empty() || name == config.name {
                    return;
                }
                config.name = name;
            }

            Field::Width | Field::Height => {
                let Some(px) = number().filter(|n| share::SIDES.contains(n)) else {
                    return;
                };
                match field {
                    Field::Width => config.width = px,
                    _ => config.height = px,
                }
            }

            Field::Scale => {
                let Some(percent) = number().filter(|n| share::SCALES.contains(n)) else {
                    return;
                };
                config.scale = percent;
            }
        }

        host.set(&key, config, cx);
    }

    /// Fills the fields from the stored values when the panel or its key changes, never while
    /// the user is typing into them.
    fn fill_send_fields(
        &mut self,
        config: &SendConfig,
        key: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.send.filled.as_deref() == Some(key) {
            return;
        }
        self.send.filled = Some(key.to_string());

        let size = |n: u32| match n {
            0 => String::new(),
            n => n.to_string(),
        };
        for (input, value) in [
            (&self.send.name, config.name.clone()),
            (&self.send.width, size(config.width)),
            (&self.send.height, size(config.height)),
            (&self.send.scale, config.scale.to_string()),
        ] {
            input.update(cx, |state, cx| state.set_value(value, window, cx));
        }
    }

    pub(super) fn send_section(
        &mut self,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Section> {
        let (host, facts) = self.send_target(cx)?;
        let system = host.system();
        let key = facts.chrome.send.clone();
        let config = key.as_deref().and_then(|key| host.config(key));
        let on = config.as_ref().is_some_and(|config| config.on);

        if let (Some(key), Some(config)) = (key.as_deref(), config.as_ref()) {
            self.fill_send_fields(config, key, window, cx);
        }

        let state = match (on, key.as_deref()) {
            (true, Some(key)) => host.state(key),
            _ => SendState::Off,
        };
        let state_line: Option<SharedString> = match &state {
            SendState::Off => None,
            SendState::Starting => Some(rox_i18n::t!("panel-send-starting")),
            SendState::Live(name)
                if config
                    .as_ref()
                    .is_some_and(|config| config.name != name.as_ref()) =>
            {
                Some(rox_i18n::t!(
                    "panel-send-renamed",
                    name = name.to_string(),
                    wanted = config.as_ref().map(|c| c.name.clone()).unwrap_or_default()
                ))
            }
            SendState::Live(name) => Some(rox_i18n::t!(
                "panel-send-live",
                name = name.to_string(),
                system = system
            )),
            SendState::Stopped(why) => Some(why.clone()),
        };

        let number_row = |input: &Entity<InputState>, unit: &'static str| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .child(Input::new(input).small().w(px(72.)))
                .child(
                    div()
                        .flex_none()
                        .text_color(palette::text_muted())
                        .child(unit),
                )
        };

        Some(Section::new(
            q,
            icons::CAST,
            rox_i18n::t!("panel-section-send"),
            None,
            |rows| {
                rows.row(
                    rox_i18n::t!("panel-send", system = system),
                    Some(rox_i18n::t!("panel-send-description", system = system)),
                    panel::toggle(on, Self::set_sending, cx),
                )
                .when_some(state_line, |rows, line| {
                    rows.custom(&["send", "status", system], move || {
                        div()
                            .text_sm()
                            .text_color(palette::text_muted())
                            .child(line)
                            .into_any_element()
                    })
                })
                .when(on, |rows| {
                    rows.row(
                        rox_i18n::t!("panel-send-name"),
                        Some(rox_i18n::t!("panel-send-name-description", system = system)),
                        Input::new(&self.send.name).small().w(px(200.)),
                    )
                    .row(
                        rox_i18n::t!("panel-send-width"),
                        Some(rox_i18n::t!("panel-send-size-description")),
                        number_row(&self.send.width, "px"),
                    )
                    .row(
                        rox_i18n::t!("panel-send-height"),
                        None,
                        number_row(&self.send.height, "px"),
                    )
                    .row(
                        rox_i18n::t!("panel-send-scale"),
                        Some(rox_i18n::t!("panel-send-scale-description")),
                        number_row(&self.send.scale, "%"),
                    )
                })
            },
        ))
    }
}
