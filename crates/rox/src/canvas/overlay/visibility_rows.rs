use gpui::{AnyElement, Context, ElementId, IntoElement, ParentElement, SharedString, Styled, div};
use rox_canvas::{CanvasItem, Effect, HoverArea, Show, Visibility};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, setting_row};
use rox_panel_kit::Tip;
use rox_panel_kit::ui as settings_ui;

use super::set_rows::same;
use super::{column, section};
use crate::canvas::fades::MAX_EASE_MS;
use crate::canvas::reveal;
use crate::panels::canvas::{CanvasPanel, HIDDEN_PREVIEW};

const PERCENT: f32 = 100.;

/// What a drag along a length's slider covers. A typed one can go past it.
const FADE_REACH: f32 = 1000.;
const STAY_REACH: f32 = 5000.;

/// What a drag lands on, in milliseconds.
const ROUND: f32 = 10.;

pub(crate) fn mode_label(show: Option<Show>) -> SharedString {
    match show {
        None => rox_i18n::t!("canvas-visibility-always"),
        Some(Show::Hovered) => rox_i18n::t!("canvas-visibility-hovered"),
        Some(Show::Moving) => rox_i18n::t!("canvas-visibility-moving"),
    }
}

/// Lengths nobody chose go with the mode, so those are left to follow the new one.
pub(crate) fn set_mode(item: &mut CanvasItem, show: Option<Show>) {
    item.visibility = show.map(|show| Visibility {
        show,
        ..item.visibility.unwrap_or_default()
    });
}

/// One item's rows, or those of everything selected.
pub(super) fn visibility_section(
    panel: &CanvasPanel,
    items: &[CanvasItem],
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let shows = |item: &CanvasItem| item.visibility.map(|held| held.show);
    let one_mode = same(items, |a, b| shows(a) == shows(b));
    let mode = items.first().filter(|_| one_mode).map(shows);

    let options = [None, Some(Show::Hovered), Some(Show::Moving)]
        .map(|show| (Some(show), mode_label(show)))
        .to_vec();
    let options = or_mixed(one_mode, options);
    let picker = panel::picker(
        "canvas-visibility-show",
        mode,
        options,
        false,
        |this: &mut CanvasPanel, picked: Option<Option<Show>>, cx| {
            if let Some(show) = picked {
                this.edit_set_later("visibility.show", move |item| set_mode(item, show), cx);
            }
        },
        cx,
    );

    let hides = mode.flatten();
    let eye = match items {
        [item] if hides.is_some() => Some(preview_eye(panel, item, cx)),
        _ => None,
    };
    let show = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .children(eye)
        .child(picker);

    let mut rows = column().child(setting_row(
        rox_i18n::t!("canvas-visibility-show"),
        Some(rox_i18n::t!("canvas-visibility-show.description")),
        show,
    ));
    if let Some(mode) = hides {
        let held: Vec<Visibility> = items.iter().filter_map(|item| item.visibility).collect();
        rows = rows.children(mode_rows(panel, mode, &held, cx));
    }

    section(
        icons::EYE_OFF,
        rox_i18n::t!("canvas-section-visibility"),
        rows,
    )
}

fn preview_eye(
    panel: &CanvasPanel,
    item: &CanvasItem,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let me = cx.entity().downgrade();
    let id = item.id.clone();
    let mut eye = settings_ui::icon_button(icons::EYE, false, move |_, _, cx| {
        let id = id.clone();
        me.update(cx, |this, cx| {
            this.inspector.toggle_preview(id, HIDDEN_PREVIEW);
            cx.notify();
        })
        .ok();
    })
    .keyed(ElementId::Name("canvas-visibility-preview".into()));

    if panel.inspector.preview() == Some((item.id.as_str(), HIDDEN_PREVIEW)) {
        eye = eye.bg(palette::alpha(palette::accent(), 0x40));
    }

    Tip::keyed(
        ElementId::Name("canvas-visibility-preview-tip".into()),
        rox_i18n::t!("canvas-visibility-preview"),
    )
    .apply(div().child(eye))
    .into_any_element()
}

fn mode_rows(
    panel: &CanvasPanel,
    mode: Show,
    held: &[Visibility],
    cx: &mut Context<CanvasPanel>,
) -> Vec<AnyElement> {
    let alike = |read: fn(&Visibility) -> f32| {
        held.first().is_none_or(|first| {
            held.iter()
                .all(|one| (read(one) - read(first)).abs() < 0.005)
        })
    };
    let mean = |read: fn(&Visibility) -> f32| {
        held.iter().map(read).sum::<f32>() / held.len().max(1) as f32
    };
    let mut rows = Vec::new();

    if mode == Show::Hovered {
        let area = held.first().map(|one| one.area);
        let one_area = held.iter().all(|one| Some(one.area) == area);
        let picker = panel::picker(
            "canvas-visibility-area",
            area.filter(|_| one_area),
            or_mixed(
                one_area,
                vec![
                    (
                        Some(HoverArea::Item),
                        rox_i18n::t!("canvas-visibility-area-item"),
                    ),
                    (
                        Some(HoverArea::Canvas),
                        rox_i18n::t!("canvas-visibility-area-canvas"),
                    ),
                ],
            ),
            false,
            |this: &mut CanvasPanel, picked: Option<HoverArea>, cx| {
                if let Some(area) = picked {
                    edit(this, "visibility.area", move |held| held.area = area, cx);
                }
            },
            cx,
        );
        rows.push(
            setting_row(rox_i18n::t!("canvas-visibility-area"), None, picker).into_any_element(),
        );
    }

    let hidden = mean(|one| one.floor());
    let percent = hidden * PERCENT;
    let slider = panel::value_slider_edit(
        &panel.inspector.scrub("visibility.hidden"),
        panel.inspector.value_edit(),
        hidden,
        mixed_or(
            alike(|one| one.floor()),
            rox_i18n::format::format_percent(f64::from(percent.round())),
        ),
        format!("{percent:.0}"),
        |v| v / PERCENT,
        |this: &mut CanvasPanel, f, cx| {
            let hidden = (f.clamp(0., 1.) * PERCENT).round() / PERCENT;
            edit(
                this,
                "visibility.hidden",
                move |held| held.hidden = hidden,
                cx,
            )
        },
        cx,
    );
    rows.push(
        setting_row(
            rox_i18n::t!("canvas-visibility-hidden"),
            Some(rox_i18n::t!("canvas-visibility-hidden.description")),
            slider,
        )
        .into_any_element(),
    );

    let stay = match mode {
        Show::Hovered => rox_i18n::t!("canvas-visibility-hide-after-hovered"),
        Show::Moving => rox_i18n::t!("canvas-visibility-hide-after-moving"),
    };
    let lengths: [(&'static str, _, _, f32, u32, Read, Put); 3] = [
        (
            "visibility.fade_in",
            rox_i18n::t!("canvas-visibility-fade-in"),
            None,
            FADE_REACH,
            MAX_EASE_MS,
            |one| reveal::times(one)[0] as f32,
            |held, ms| held.fade_in = Some(ms),
        ),
        (
            "visibility.hide_after",
            rox_i18n::t!("canvas-visibility-hide-after"),
            Some(stay),
            STAY_REACH,
            reveal::MAX_STAY_MS,
            |one| reveal::times(one)[2] as f32,
            |held, ms| held.hide_after = Some(ms),
        ),
        (
            "visibility.fade_out",
            rox_i18n::t!("canvas-visibility-fade-out"),
            None,
            FADE_REACH,
            MAX_EASE_MS,
            |one| reveal::times(one)[1] as f32,
            |held, ms| held.fade_out = Some(ms),
        ),
    ];
    for (key, label, description, reach, most, read, put) in lengths {
        let ms = mean(read);
        let shown = rox_i18n::t!(
            "canvas-ease-ms",
            ms = rox_i18n::format::format_int(ms.round() as i64)
        );
        let slider = panel::value_slider_edit_over(
            &panel.inspector.scrub(key),
            panel.inspector.value_edit(),
            ms / reach,
            mixed_or(alike(read), shown.to_string()),
            format!("{ms:.0}"),
            most as f32 / reach,
            move |v| v / reach,
            move |this: &mut CanvasPanel, f, cx| {
                let ms = ((f * reach / ROUND).round() * ROUND).clamp(0., most as f32) as u32;
                edit(this, key, move |held| put(held, ms), cx)
            },
            cx,
        );
        rows.push(setting_row(label, description, slider).into_any_element());
    }

    // An item that's only dimmed stays where it is.
    if hidden <= 0. {
        rows.push(effect_row(held, cx));
    }
    rows
}

type Read = fn(&Visibility) -> f32;
type Put = fn(&mut Visibility, u32);

fn effect_row(held: &[Visibility], cx: &mut Context<CanvasPanel>) -> AnyElement {
    let effect = held.first().map(|one| one.effect);
    let one_effect = held.iter().all(|one| Some(one.effect) == effect);

    let picker = panel::picker(
        "canvas-visibility-effect",
        effect.filter(|_| one_effect),
        or_mixed(
            one_effect,
            vec![
                (
                    Some(Effect::Fade),
                    rox_i18n::t!("canvas-visibility-effect-fade"),
                ),
                (
                    Some(Effect::Slide),
                    rox_i18n::t!("canvas-visibility-effect-slide"),
                ),
            ],
        ),
        false,
        |this: &mut CanvasPanel, picked: Option<Effect>, cx| {
            if let Some(effect) = picked {
                edit(
                    this,
                    "visibility.effect",
                    move |held| held.effect = effect,
                    cx,
                );
            }
        },
        cx,
    );

    setting_row(rox_i18n::t!("canvas-visibility-effect"), None, picker).into_any_element()
}

/// A picker shows its first option when nothing matches, which would be a value nobody chose.
fn or_mixed<T>(
    alike: bool,
    mut options: Vec<(Option<T>, SharedString)>,
) -> Vec<(Option<T>, SharedString)> {
    if !alike {
        options.insert(0, (None, rox_i18n::t!("canvas-set-mixed")));
    }
    options
}

fn mixed_or(alike: bool, readout: String) -> String {
    match alike {
        true => readout,
        false => rox_i18n::t!("canvas-set-mixed").to_string(),
    }
}

fn edit(
    this: &mut CanvasPanel,
    key: &'static str,
    change: impl Fn(&mut Visibility) + 'static,
    cx: &mut Context<CanvasPanel>,
) {
    this.edit_set_later(
        key,
        move |item| {
            if let Some(held) = &mut item.visibility {
                change(held);
            }
        },
        cx,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_the_mode_keeps_what_was_chosen_and_always_drops_it() {
        let mut item = CanvasItem::default();
        set_mode(&mut item, Some(Show::Hovered));
        assert_eq!(item.visibility, Some(Visibility::default()));

        if let Some(held) = &mut item.visibility {
            held.hidden = 0.3;
        }
        set_mode(&mut item, Some(Show::Moving));
        let held = item.visibility.unwrap();
        assert_eq!((held.show, held.hidden), (Show::Moving, 0.3));

        set_mode(&mut item, None);
        assert_eq!(item, CanvasItem::default());
    }
}
