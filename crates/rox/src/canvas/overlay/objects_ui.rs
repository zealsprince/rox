use gpui::{
    AnyElement, App, Context, Div, Entity, MouseButton, SharedString, WeakEntity, Window, anchored,
    div, prelude::*, px, svg,
};
use gpui_component::Sizable as _;
use gpui_component::input::Input;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_design::assets::icons;
use rox_design::palette::deferred;
use rox_design::{palette, tokens};
use rox_panel_api::panel::setting_row;
use rox_panel_kit::ui as settings_ui;

use crate::enable_card::{CardKey, card_key};
use crate::objects::{self, Dialog};
use crate::panels::canvas::CanvasPanel;

// ── Objects ──

pub(crate) fn objects_menu(
    me: WeakEntity<CanvasPanel>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<PopupMenu> {
    let installed = objects::all();

    PopupMenu::build(window, cx, move |mut menu, _, _| {
        if installed.is_empty() {
            menu = menu.item(PopupMenuItem::label(rox_i18n::t!("canvas-objects-empty")));
        }

        for (name, file) in &installed {
            let label = SharedString::from(name.clone());
            let removing = name.clone();
            let file = file.clone();
            let placing = name.clone();
            let gone = me.clone();
            let offer = me.clone();

            let row = PopupMenuItem::element(move |_, _| {
                let removing = removing.clone();
                let file = file.clone();
                let gone = gone.clone();

                let remove = div()
                    .id(SharedString::from(format!(
                        "canvas-object-remove-{removing}"
                    )))
                    .flex_none()
                    .p(px(2.))
                    .rounded(tokens::RADIUS)
                    .hover(|d| d.bg(palette::bg_control_hover()))
                    .child(
                        svg()
                            .path(icons::TRASH)
                            .size_3()
                            .text_color(palette::text_muted()),
                    )
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        let (name, file) = (removing.clone(), file.clone());
                        gone.update(cx, |this, cx| {
                            this.close_menu(cx);
                            objects::ask_remove(this, name, file, window, cx);
                        })
                        .ok();
                    });

                div()
                    .flex()
                    .flex_1()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(div().flex_1().truncate().child(label.clone()))
                    .child(remove)
            })
            .on_click(move |_, window, cx| {
                offer
                    .update(cx, |this, cx| {
                        this.close_menu(cx);
                        objects::offer(this, &placing, window, cx);
                    })
                    .ok();
            });
            menu = menu.item(row);
        }

        let me = me.clone();
        menu.separator().item(
            PopupMenuItem::new(rox_i18n::t!("canvas-add-file"))
                .icon(gpui_component::Icon::default().path(icons::FOLDER))
                .on_click(move |_, window, cx| {
                    me.update(cx, |this, cx| this.add_object_file(window, cx))
                        .ok();
                }),
        )
    })
}

pub(crate) fn object_dialog(
    panel: &CanvasPanel,
    window: &Window,
    cx: &mut Context<CanvasPanel>,
) -> Option<AnyElement> {
    let dialog = panel.object_dialog.as_ref()?;
    let destructive = dialog.destructive();
    let size = window.bounds().size;

    let line = |text: SharedString| {
        div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(text)
    };
    let cancel = settings_ui::dialog_button(
        rox_i18n::t!("workspace-dialog-cancel"),
        destructive,
        cx.listener(|this, _, window, cx| this.close_object_dialog(window, cx)),
    );

    let (body, buttons, width) = match dialog {
        Dialog::Export { item, fields } => {
            let title = panel
                .config
                .canvas
                .find(item)
                .map(|found| {
                    if found.name.is_empty() {
                        found.id.clone()
                    } else {
                        found.name.clone()
                    }
                })
                .unwrap_or_default();

            let mut body = div()
                .key_context("SearchInput")
                .flex()
                .flex_col()
                .gap(tokens::SPACE_SM)
                .child(div().child(rox_i18n::t!("canvas-object-export-title", name = title)))
                .child(line(rox_i18n::t!("canvas-object-export-hint")));
            for ((label, _), input) in objects::EXPORT_FIELDS.iter().zip(fields) {
                body = body.child(setting_row(
                    rox_i18n::t!(*label),
                    None,
                    Input::new(input).small().w(px(220.)),
                ));
            }

            let export = settings_ui::dialog_button(
                rox_i18n::t!("workspace-dialog-export"),
                true,
                cx.listener(|this, _, window, cx| objects::confirm_export(this, window, cx)),
            );

            (body, vec![cancel, export], 400.)
        }

        Dialog::Place { card, .. } => {
            let shaders = card.shader_line();
            let body = crate::package_card::place_body(card);

            let mut buttons = vec![
                cancel,
                settings_ui::dialog_button(
                    rox_i18n::t!("canvas-object-place"),
                    shaders.is_none(),
                    cx.listener(|this, _, window, cx| {
                        objects::confirm_place(this, false, window, cx)
                    }),
                ),
            ];
            if shaders.is_some() {
                buttons.push(settings_ui::dialog_button(
                    rox_i18n::t!("canvas-object-approve-place"),
                    true,
                    cx.listener(|this, _, window, cx| {
                        objects::confirm_place(this, true, window, cx)
                    }),
                ));
            }

            (body, buttons, crate::package_card::WIDTH)
        }

        Dialog::Remove { name, .. } => {
            let body = div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_SM)
                .child(div().child(rox_i18n::t!(
                    "workspace-dialog-remove-title",
                    name = name.as_str()
                )))
                .child(line(rox_i18n::t!("canvas-object-remove-body")));

            let remove = settings_ui::dialog_button(
                rox_i18n::t!("settings-common-remove"),
                false,
                cx.listener(|this, _, window, cx| objects::confirm_remove(this, window, cx)),
            );

            (body, vec![cancel, remove], 320.)
        }

        Dialog::Signals { name, words, .. } => {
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
                cx.listener(|this, _, window, cx| this.close_object_dialog(window, cx)),
            );
            let add = settings_ui::dialog_button(
                rox_i18n::t!("canvas-target-signals-confirm"),
                true,
                cx.listener(|this, _, window, cx| this.confirm_signals(window, cx)),
            );

            (body, vec![not_now, add], 360.)
        }

        Dialog::Enable { card, .. } => {
            let switch_on = crate::enable_card::switch_on_button(
                destructive,
                cx.listener(|this, _, window, cx| this.confirm_enable(window, cx)),
            );

            (
                card.body(),
                vec![cancel, switch_on],
                crate::enable_card::WIDTH,
            )
        }
    };

    let keys = cx.listener(
        |this: &mut CanvasPanel, event: &gpui::KeyDownEvent, window, cx| {
            if let Some(Dialog::Enable { .. }) = this.object_dialog {
                match card_key(&event.keystroke.key) {
                    CardKey::Cancel => this.close_object_dialog(window, cx),
                    CardKey::Swallow => {}
                    CardKey::Pass => return,
                }
                cx.stop_propagation();
                return;
            }

            let enter = event.keystroke.key == "enter"
                && this.object_dialog.as_ref().is_some_and(|dialog| {
                    dialog.destructive() && dialog.focus().is_some_and(|f| f.is_focused(window))
                });
            if event.keystroke.key == "escape" || enter {
                this.close_object_dialog(window, cx);
                cx.stop_propagation();
            }
        },
    );

    Some(dialog_layer(
        "canvas-object-dialog",
        dialog.focus(),
        body,
        buttons,
        width,
        size,
        keys,
    ))
}

pub(crate) fn dialog_layer(
    id: &'static str,
    focus: Option<&gpui::FocusHandle>,
    body: Div,
    buttons: Vec<settings_ui::DialogButton>,
    width: f32,
    window_size: gpui::Size<gpui::Pixels>,
    keys: impl Fn(&gpui::KeyDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let footer = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_end()
        .gap(tokens::SPACE_SM)
        .children(buttons);

    deferred(
        anchored().position(gpui::point(px(0.), px(0.))).child(
            div()
                .id(id)
                .when_some(focus, |d, focus| d.track_focus(focus))
                .w(window_size.width)
                .h(window_size.height)
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p(tokens::SPACE_MD)
                .bg(gpui::rgba(0x00000066))
                .text_sm()
                .text_color(palette::text())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                .on_key_down(keys)
                .child(
                    settings_ui::dialog_card(
                        SharedString::from(format!("{id}-body")),
                        body,
                        footer,
                    )
                    .w(px(width)),
                ),
        ),
    )
    .with_priority(2)
    .into_any_element()
}
