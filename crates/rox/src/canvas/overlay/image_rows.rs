use gpui::{AnyElement, Context, SharedString, div, prelude::*};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_canvas::{CanvasItem, Content, ImageFit};
use rox_design::assets::icons;
use rox_design::tokens;
use rox_panel_api::panel::{self, setting_row};
use rox_panel_kit::ui as settings_ui;

use super::slice_rows;
use crate::panels::canvas::{self, CanvasPanel};

#[allow(clippy::too_many_arguments)]
pub(super) fn image_rows(
    panel: &CanvasPanel,
    id: &str,
    asset: &str,
    drawn: &str,
    fit: ImageFit,
    slice: Option<[u32; 4]>,
    pixelated: bool,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    let fits = [
        (rox_i18n::t!("canvas-image-fit-contain"), ImageFit::Contain),
        (rox_i18n::t!("canvas-image-fit-cover"), ImageFit::Cover),
        (rox_i18n::t!("canvas-image-fit-stretch"), ImageFit::Stretch),
    ];

    let me = cx.entity().downgrade();
    let picker_id = id.to_string();
    let pick = settings_ui::small_button(
        SharedString::from(asset.to_string()),
        icons::IMAGE,
        false,
        move |_, window, cx| {
            let position = window.mouse_position();
            let id = picker_id.clone();
            let me = me.clone();
            let menu = PopupMenu::build(window, cx, {
                let me = me.clone();
                move |mut menu, _, _| {
                    for (asset, file) in canvas::image_assets() {
                        let me = me.clone();
                        let id = id.clone();
                        menu = menu.item(PopupMenuItem::new(SharedString::from(file)).on_click(
                            move |_, window, cx| {
                                let id = id.clone();
                                let asset = asset.clone();
                                me.update(cx, |this, cx| {
                                    this.change(
                                        |canvas| {
                                            if let Some(CanvasItem {
                                                content: Content::Image { asset: held, .. },
                                                ..
                                            }) = canvas.find_mut(&id)
                                            {
                                                *held = asset;
                                            }
                                        },
                                        window,
                                        cx,
                                    )
                                })
                                .ok();
                            },
                        ));
                    }
                    menu
                }
            });
            me.update(cx, |this, cx| this.open_menu(position, menu, window, cx))
                .ok();
        },
    )
    .keyed("canvas-image-asset");

    let pixelated_id = id.to_string();
    let hard = panel::toggle(
        pixelated,
        move |this: &mut CanvasPanel, on, cx| {
            let id = pixelated_id.clone();
            this.change_later(
                "image.pixelated",
                move |s| {
                    if let Some(CanvasItem {
                        content: Content::Image { pixelated, .. },
                        ..
                    }) = s.find_mut(&id)
                    {
                        *pixelated = on;
                    }
                },
                cx,
            )
        },
        cx,
    );

    let fit_id = id.to_string();
    let sliced = slice.is_some();
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(setting_row(rox_i18n::t!("canvas-image-asset"), None, pick))
        .when(!sliced, |d| {
            d.child(setting_row(
                rox_i18n::t!("canvas-image-fit"),
                None,
                panel::choices_shared(
                    &fits,
                    fit,
                    move |this: &mut CanvasPanel, picked, cx| {
                        let id = fit_id.clone();
                        this.change_later(
                            "image.fit",
                            move |s| {
                                if let Some(CanvasItem {
                                    content: Content::Image { fit, .. },
                                    ..
                                }) = s.find_mut(&id)
                                {
                                    *fit = picked;
                                }
                            },
                            cx,
                        )
                    },
                    cx,
                ),
            ))
        })
        .child(setting_row(
            rox_i18n::t!("canvas-image-pixelated"),
            Some(rox_i18n::t!("canvas-image-pixelated.description")),
            hard,
        ))
        .child(slice_rows::rows(panel, id, drawn, slice, cx))
        .into_any_element()
}
