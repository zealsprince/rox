use gpui::{AnyElement, Context, Div, SharedString, div, prelude::*};
use rox_canvas::{CanvasItem, CanvasState, Content, ImageFit, TargetSize};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::pace;
use rox_panel_api::panel::{self, PanelSettings, setting_block, setting_row};
use rox_panel_api::panel_settings;
use rox_panel_kit::ui as settings_ui;
use serde_json::Value;

use super::number;
use crate::canvas::target;
use crate::canvas::target_settings::{self, SettingControl, fit_choices, named, scale_choices};
use crate::panels::canvas::{self, CanvasPanel};

fn edit(
    id: &str,
    f: impl FnOnce(&mut TargetSize, &mut u32, &mut ImageFit, &mut Value) + 'static,
) -> impl FnOnce(&mut CanvasState) + 'static {
    let id = id.to_string();
    move |canvas| {
        if let Some(CanvasItem {
            content:
                Content::Target {
                    sizing,
                    scale,
                    fit,
                    config,
                    ..
                },
            ..
        }) = canvas.find_mut(&id)
        {
            f(sizing, scale, fit, config);
        }
    }
}

pub(super) fn sizing(
    panel: &CanvasPanel,
    item: &CanvasItem,
    fixed: Div,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let Content::Target {
        sizing,
        scale,
        fit,
        max_fps,
        ..
    } = &item.content
    else {
        return div().into_any_element();
    };
    let max_fps = *max_fps;

    let modes = [
        (
            rox_i18n::t!("canvas-target-size-follow"),
            TargetSize::Follow,
        ),
        (rox_i18n::t!("canvas-target-panel-fixed"), TargetSize::Fixed),
    ];
    let id = item.id.clone();
    let mode = panel::choices_shared(
        &modes,
        *sizing,
        move |this: &mut CanvasPanel, picked, cx| {
            this.change_later(
                "target.sizing",
                edit(&id, move |sizing, _, _, _| *sizing = picked),
                cx,
            )
        },
        cx,
    );

    let id = item.id.clone();
    let scales = panel::choices_shared(
        &scale_choices(),
        *scale,
        move |this: &mut CanvasPanel, picked, cx| {
            this.change_later(
                "target.scale",
                edit(&id, move |_, scale, _, _| *scale = picked),
                cx,
            )
        },
        cx,
    );

    let id = item.id.clone();
    let fits = panel::choices_shared(
        &fit_choices(),
        *fit,
        move |this: &mut CanvasPanel, picked, cx| {
            this.change_later(
                "target.fit",
                edit(&id, move |_, _, fit, _| *fit = picked),
                cx,
            )
        },
        cx,
    );

    let id = item.id.clone();
    let rate = pace::max_fps_control(
        &panel.inspector.scrub("target.max_fps"),
        &panel.inspector.edit,
        max_fps,
        move |this: &mut CanvasPanel, fps, cx| {
            let id = id.clone();
            this.change_later(
                "target.max_fps",
                move |canvas: &mut CanvasState| {
                    if let Some(CanvasItem {
                        content: Content::Target { max_fps, .. },
                        ..
                    }) = canvas.find_mut(&id)
                    {
                        *max_fps = fps;
                    }
                },
                cx,
            )
        },
        cx,
    );
    let limits = pace::limit_notes(max_fps);

    let follows = *sizing == TargetSize::Follow;
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(setting_row(
            rox_i18n::t!("canvas-target-size"),
            rox_i18n::try_translate("canvas-target-size.description"),
            mode,
        ))
        .when(!follows, |d| d.child(fixed))
        .when(follows, |d| {
            d.child(setting_block(
                rox_i18n::t!("canvas-target-scale"),
                rox_i18n::try_translate("canvas-target-scale.description"),
                None,
                scales,
            ))
            .children(pace::scale_note().map(|line| pace::note(vec![line])))
        })
        .child(setting_row(
            rox_i18n::t!("canvas-target-fit"),
            rox_i18n::try_translate("canvas-target-fit.description"),
            fits,
        ))
        .child(setting_row(
            rox_i18n::t!("panel-max-fps"),
            rox_i18n::try_translate("panel-max-fps.description"),
            rate,
        ))
        .when(!limits.is_empty(), |d| d.child(pace::note(limits)))
        .into_any_element()
}

pub(super) fn settings(
    panel: &CanvasPanel,
    item: &CanvasItem,
    owner: &str,
    cx: &mut Context<CanvasPanel>,
) -> Option<AnyElement> {
    let Content::Target { config, .. } = &item.content else {
        return None;
    };
    let (_, _, renderers) = panel.inspector.renderers.as_ref()?;
    let renderer = renderers
        .iter()
        .find(|renderer| crate::canvas::target::owner_of(&renderer.id) == owner)?;
    if renderer.settings.is_empty() {
        return None;
    }

    let id = item.id.clone();
    let set =
        move |this: &mut CanvasPanel, key: &str, value: Value, cx: &mut Context<CanvasPanel>| {
            let key = key.to_string();
            this.change_later(
                named("target.setting.", &key),
                edit(&id, move |_, _, _, config| {
                    *config = target_settings::with(config, &key, value);
                }),
                cx,
            )
        };

    let scrubs = &panel.inspector.case_scrubs;
    let mut scrub = |key: &str| {
        scrubs
            .borrow_mut()
            .entry(format!("target-setting:{}:{key}", item.id))
            .or_default()
            .clone()
    };
    let rows = target_settings::setting_rows(
        &renderer.settings,
        config,
        &mut scrub,
        &panel.inspector.edit,
        set,
        cx,
    );
    if rows.is_empty() {
        return None;
    }

    let body = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .children(rows.into_iter().map(|row| match row.control {
            SettingControl::Switch(toggle) => setting_row(row.title, None, toggle),
            SettingControl::Other(control) => setting_block(row.title, None, None, control),
        }));
    Some(
        setting_block(
            rox_i18n::t!("canvas-target-settings"),
            rox_i18n::try_translate("canvas-target-settings.description"),
            None,
            body,
        )
        .into_any_element(),
    )
}

pub(crate) const TARGET_PRESETS: [(&str, [u32; 2]); 3] = [
    ("720p", [1280, 720]),
    ("1080p", [1920, 1080]),
    ("4K", [3840, 2160]),
];

pub(super) fn target_rows(
    panel: &CanvasPanel,
    item: &CanvasItem,
    owner: &str,
    size: [u32; 2],
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    fn edit_target(
        id: &str,
        f: impl Fn(&mut String, &mut u32, &mut u32) + 'static,
    ) -> impl FnOnce(&mut CanvasState) + 'static {
        let id = id.to_string();
        move |canvas| {
            if let Some(CanvasItem {
                content:
                    Content::Target {
                        owner,
                        width,
                        height,
                        ..
                    },
                ..
            }) = canvas.find_mut(&id)
            {
                f(owner, width, height);
            }
        }
    }

    let rows = panel
        .inspector
        .renderers
        .as_ref()
        .map(|(_, rows, _)| rows.clone())
        .unwrap_or_default();
    let off: Vec<String> = rows
        .iter()
        .filter(|choice| choice.ready == target::Readiness::Off)
        .map(|choice| choice.owner.clone())
        .collect();
    let mut choices: Vec<(String, SharedString)> = rows
        .iter()
        .map(|choice| (choice.owner.clone(), choice.shown()))
        .collect();
    if !choices.iter().any(|(listed, _)| listed == owner) {
        let shown = crate::canvas::target::absent_label(owner);
        choices.insert(0, (owner.to_string(), shown));
    }

    let owner_id = item.id.clone();
    let renderer = panel::picker(
        "canvas-target-renderer",
        owner.to_string(),
        choices,
        false,
        move |this: &mut CanvasPanel, picked: String, cx| {
            if off.contains(&picked) {
                this.ask_enable_later(picked.clone(), cx);
            }

            let id = owner_id.clone();
            this.change_later(
                "target.owner",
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
                cx,
            )
        },
        cx,
    );

    let ranges = [
        rox_services::renderers::WIDTHS,
        rox_services::renderers::HEIGHTS,
    ];
    let labels = [
        rox_i18n::t!("canvas-target-pixels-wide"),
        rox_i18n::t!("canvas-target-pixels-high"),
    ];
    let fields: Vec<Div> = labels
        .into_iter()
        .enumerate()
        .map(|(axis, label)| {
            let setter = item.id.clone();
            let range = ranges[axis].clone();
            let value = number(
                panel,
                &format!("target.size{axis}:{}", item.id),
                size[axis] as f32,
                true,
                move |canvas, v| {
                    let pixels = (v.round().max(0.) as u32).clamp(*range.start(), *range.end());
                    edit_target(&setter, move |_, width, height| match axis {
                        0 => *width = pixels,
                        _ => *height = pixels,
                    })(canvas)
                },
                cx,
            );
            setting_row(label, None, value)
        })
        .collect();

    let presets: Vec<(SharedString, [u32; 2])> = TARGET_PRESETS
        .iter()
        .map(|(label, size)| (SharedString::from(*label), *size))
        .collect();
    let preset_id = item.id.clone();
    let chips = panel::choices_shared(
        &presets,
        size,
        move |this: &mut CanvasPanel, [w, h]: [u32; 2], cx| {
            this.change_later(
                "target.size",
                edit_target(&preset_id, move |_, width, height| {
                    *width = w;
                    *height = h;
                }),
                cx,
            )
        },
        cx,
    );

    let resolution = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .children(fields);

    let rests = matches!(item.content, Content::Target { rests: true, .. });
    let rest_id = item.id.clone();
    let rest = panel::toggle(
        rests,
        move |this: &mut CanvasPanel, on, cx| {
            let id = rest_id.clone();
            this.change_later(
                "target.rests",
                move |canvas| {
                    if let Some(CanvasItem {
                        content: Content::Target { rests, .. },
                        ..
                    }) = canvas.find_mut(&id)
                    {
                        *rests = on;
                    }
                },
                cx,
            )
        },
        cx,
    );

    let prompts = matches!(item.content, Content::Target { prompt: true, .. });
    let prompt_id = item.id.clone();
    let prompt = panel::toggle(
        prompts,
        move |this: &mut CanvasPanel, on, cx| {
            let id = prompt_id.clone();
            this.change_later(
                "target.prompt",
                move |canvas| {
                    if let Some(CanvasItem {
                        content: Content::Target { prompt, .. },
                        ..
                    }) = canvas.find_mut(&id)
                    {
                        *prompt = on;
                    }
                },
                cx,
            )
        },
        cx,
    );

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(setting_row(
            rox_i18n::t!("canvas-target-renderer"),
            None,
            renderer,
        ))
        .child(sizing(
            panel,
            item,
            setting_block(
                rox_i18n::t!("canvas-target-resolution"),
                None,
                Some(chips.into_any_element()),
                resolution,
            ),
            cx,
        ))
        .children(settings(panel, item, owner, cx))
        .child(setting_row(
            rox_i18n::t!("canvas-target-rests"),
            rox_i18n::try_translate("canvas-target-rests.description"),
            rest,
        ))
        .child(setting_row(
            rox_i18n::t!("canvas-target-prompt"),
            rox_i18n::try_translate("canvas-target-prompt.description"),
            prompt,
        ))
        .children(target_status(panel, item, owner, cx))
        .children(target_signals(panel, owner, cx))
        .into_any_element()
}

fn target_signals(
    panel: &CanvasPanel,
    owner: &str,
    cx: &mut Context<CanvasPanel>,
) -> Option<AnyElement> {
    let (_, _, renderers) = panel.inspector.renderers.as_ref()?;
    let missing = panel.missing_signals(owner, renderers);
    if missing.is_empty() {
        return None;
    }

    let words = target::words_for(&missing, &panel.state().signals.pool());
    let owner = owner.to_string();
    let add = settings_ui::small_button(
        rox_i18n::t!("canvas-target-signals-add"),
        icons::PLUS,
        false,
        cx.listener(move |this, _, _, cx| this.add_wanted_signals(&owner, cx)),
    )
    .keyed("canvas-target-signals-add");

    Some(
        setting_block(
            rox_i18n::t!("canvas-target-signals"),
            None,
            Some(add.into_any_element()),
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!(
                    "canvas-target-signals-missing",
                    signals = words.join(", ")
                )),
        )
        .into_any_element(),
    )
}

fn target_status(
    panel: &CanvasPanel,
    item: &CanvasItem,
    owner: &str,
    cx: &mut Context<CanvasPanel>,
) -> Option<AnyElement> {
    let status = panel.target_status(item)?;
    let fix = target::status_fix(target::renderer_id(owner), &status).map(|fix| {
        let owner = owner.to_string();
        let id = item.id.clone();
        target::fix_button(
            fix,
            move |this: &mut CanvasPanel, fix, window, cx| match fix {
                target::Fix::SwitchOn => this.ask_enable(&owner, false, window, cx),
                target::Fix::Agree => {
                    target::agree(&owner);
                    cx.notify();
                }
                target::Fix::Settings => {
                    panel_settings::open_app_page(canvas::RENDERERS_PAGE, window, cx)
                }
                target::Fix::StartAgain => {
                    this.start_target_again(&id);
                    cx.notify();
                }
                target::Fix::Addons => {
                    if let Some(renderer) = target::renderer_id(&owner) {
                        crate::addons_window::open_renderer(renderer, cx);
                    }
                }
            },
            cx,
        )
    });

    Some(
        setting_block(
            rox_i18n::t!("canvas-target-status"),
            None,
            fix,
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(target::status_words(target::renderer_id(owner), &status)),
        )
        .into_any_element(),
    )
}
