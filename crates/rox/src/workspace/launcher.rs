use super::*;

use gpui::rems;
use gpui_component::tooltip::Tooltip;
use rox_core::settings::declared;
use rox_panel_kit::plate::{self, Baseline, Face};
use rox_panel_kit::ui::{SECTION_GAP, Seg, kbd_line};

impl Workspace {
    /// How to move a panel, floated at the foot of the dock while design mode is on, until the
    /// first panel drop anywhere or a press on its close button. Only that button takes a
    /// hitbox, so a press on the rest still lands on the panel beneath.
    pub(super) fn design_hint(&self, dock_empty: bool, cx: &App) -> Option<AnyElement> {
        let dragging = rox_dock::panel_drag_in_flight(cx);
        if !design_hint_shows(
            settings::design_mode(),
            settings::panel_dragged(),
            dragging,
            dock_empty,
        ) {
            return None;
        }

        let hint = kbd_line([
            Seg::Text(rox_i18n::t!("welcome-rearrange-before")),
            Seg::Key(rox_i18n::t!("welcome-key-middle-mouse")),
            Seg::Text(rox_i18n::t!("welcome-or")),
            Seg::Key(rox_i18n::t!("keymap-mod-alt")),
            Seg::Text("+".into()),
            Seg::Key(rox_i18n::t!("welcome-key-left-click")),
            Seg::Text(rox_i18n::t!("welcome-rearrange-after")),
        ])
        .justify_center();

        let close = rox_panel_kit::ui::icon_button(icons::CLOSE, false, |_, _, cx| {
            declared::PANEL_DRAGGED.set(true, cx);
        })
        .keyed("design-hint-close");
        let close = div()
            .id("design-hint-close-tip")
            .flex_none()
            .child(close)
            .tooltip(|window, cx| Tooltip::new(rox_i18n::t!("welcome-close")).build(window, cx));

        let pill = div()
            .mx(tokens::SPACE_MD)
            .pl(tokens::SPACE_MD)
            .pr(tokens::SPACE_XS)
            .py(tokens::SPACE_XS)
            .flex()
            .items_center()
            .gap(tokens::SPACE_SM)
            .bg(palette::bg_menu())
            .border_1()
            .border_color(palette::border())
            .rounded(tokens::RADIUS)
            .shadow_md()
            .text_xs()
            .child(hint)
            .child(close);

        Some(
            overlay_phase(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(tokens::SPACE_MD)
                    .flex()
                    .justify_center()
                    .child(pill),
            )
            .into_any_element(),
        )
    }

    pub(super) fn empty_hint(&mut self, cx: &mut Context<Self>) -> Div {
        div()
            .absolute()
            .inset_0()
            .bg(palette::bg_elevated())
            .child(
                div()
                    .id("empty-launcher")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.launcher_scroll)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_grow()
                            .flex_shrink_0()
                            // Clears the info button pinned over the top right corner.
                            .pt(INFO_ROOM)
                            .pb(plate::RAIL_ROOM + tokens::SPACE_SM)
                            .px(plate::RAIL_ROOM)
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .child(self.launcher_column(cx)),
                    ),
            )
            .child(plate::rail())
            .child(
                div()
                    .absolute()
                    .top(tokens::SPACE_SM)
                    .right(plate::RAIL_ROOM)
                    .child(panel::icon_control(
                        icons::INFO,
                        palette::text_muted(),
                        panel::Tip::keyed(
                            "open-welcome-hint",
                            rox_i18n::t!("workspace-launcher-open-welcome"),
                        ),
                        |this: &mut Self, cx| {
                            crate::startup::welcome_window::open(this.state.clone(), cx);
                        },
                        cx,
                    )),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.launcher_scroll)),
            )
    }

    fn launcher_column(&mut self, cx: &mut Context<Self>) -> Div {
        let title = rox_i18n::t!("workspace-launcher-title");
        let emphasis = plate::last_word(&title).to_string();

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_MD)
            .child(
                plate::flood()
                    .flex_none()
                    .size(px(64.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(icons::LOGO)
                            .size(px(40.))
                            .text_color(palette::text_on_accent()),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_XS)
                    .child(plate::heading(title.clone(), Some(&emphasis)).text_size(rems(2.)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(rox_i18n::t!("workspace-launcher-hint")),
                    )
                    .when_some(self.layout_error.clone(), |d, message| {
                        d.child(div().text_xs().text_color(palette::accent()).child(message))
                    }),
            );

        let mut sections: Vec<(SharedString, Vec<Div>)> = catalog::menu_sections()
            .map(|section| {
                let tiles = section
                    .panels
                    .iter()
                    .map(|def| {
                        launcher_tile(
                            rox_i18n::t!(def.label),
                            def.icon,
                            catalog::supports_signals(def),
                            cx.listener(move |this, _, window, cx| {
                                this.run(MenuAction::OpenPanel(def), window, cx);
                            }),
                        )
                    })
                    .collect();
                let group_label = section
                    .group
                    .map(|(label, _)| rox_i18n::t!(label))
                    .unwrap_or_else(|| rox_i18n::t!("menu-panels"));
                (group_label, tiles)
            })
            .collect();

        let (single, branching): (Vec<_>, Vec<_>) = catalog::plugin_sections()
            .into_iter()
            .partition(|section| section.single());

        if !single.is_empty() {
            let tiles: Vec<Div> = single
                .into_iter()
                .filter_map(|section| {
                    let preset = section.presets.into_iter().next()?;
                    let (plugin, key) = (section.plugin, preset.name);
                    Some(launcher_tile(
                        section.label,
                        catalog::PLUGINS_ICON,
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.run_plugin_panel(&plugin, &key, PanelTarget::Open, window, cx);
                        }),
                    ))
                })
                .collect();
            sections.push((rox_i18n::t!(catalog::PLUGINS_LABEL), tiles));
        }

        for section in branching {
            let plugin = section.plugin;
            let tiles: Vec<Div> = section
                .presets
                .into_iter()
                .map(|preset| {
                    let icon = panel_presets::icon_for(&preset);
                    let label = catalog::entry_label(&preset);
                    let (plugin, key) = (plugin.clone(), preset.name);
                    launcher_tile(
                        label,
                        icon,
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.run_plugin_panel(&plugin, &key, PanelTarget::Open, window, cx);
                        }),
                    )
                })
                .collect();
            sections.push((section.label, tiles));
        }

        if renderers_show() {
            let tiles: Vec<Div> = renderer_entries()
                .into_iter()
                .map(|entry| {
                    let id = entry.id;
                    launcher_tile(
                        entry.label,
                        catalog::RENDERERS_ICON,
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.run_renderer_panel(&id, PanelTarget::Open, window, cx);
                        }),
                    )
                })
                .collect();
            sections.push((rox_i18n::t!(catalog::RENDERERS_LABEL), tiles));
        }

        let total = sections.len();
        let need_help = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .pb(px(2.))
            .border_b_1()
            .border_color(palette::text_muted())
            .text_xs()
            .text_color(palette::text_muted())
            .cursor_pointer()
            .hover(|d| {
                d.text_color(palette::text())
                    .border_color(palette::accent())
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    crate::startup::welcome_window::open(this.state.clone(), cx);
                }),
            )
            .child(rox_i18n::t!("workspace-launcher-need-help"))
            .child(
                svg()
                    .path(icons::ARROW_RIGHT)
                    .size_3()
                    .text_color(palette::text_muted()),
            );

        div()
            .w_full()
            .max_w(px(760.))
            .flex()
            .flex_col()
            .gap(SECTION_GAP)
            .child(header)
            .children(
                sections
                    .into_iter()
                    .enumerate()
                    .map(|(i, (header, tiles))| launcher_section(i, total, header, tiles)),
            )
            .child(div().flex().flex_row().child(need_help))
    }
}

const INFO_ROOM: Pixels = px(40.);

const SECTION_TITLE_SIZE: f32 = 1.125;

const SECTION_TITLE: Baseline = Baseline::new(
    1.375,
    &[
        (Face::Mono, plate::MONO_SIZE),
        (Face::Grotesk, SECTION_TITLE_SIZE),
    ],
);

fn tile_row() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(6.))
}

fn launcher_section(
    index: usize,
    total: usize,
    header: impl Into<SharedString>,
    tiles: impl IntoIterator<Item = Div>,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(plate::seam())
        .child(
            SECTION_TITLE
                .row()
                .gap(tokens::SPACE_SM)
                .child(
                    SECTION_TITLE.set(
                        plate::mono_label()
                            .flex_none()
                            .child(plate::count(index, total)),
                        Face::Mono,
                        plate::MONO_SIZE,
                    ),
                )
                .child(
                    SECTION_TITLE.set(
                        plate::display()
                            .min_w_0()
                            .text_color(palette::text_bright())
                            .child(header.into()),
                        Face::Grotesk,
                        SECTION_TITLE_SIZE,
                    ),
                ),
        )
        .child(tile_row().children(tiles))
}

fn launcher_tile(
    label: impl Into<SharedString>,
    icon: &'static str,
    signals: bool,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex_none()
        .px(tokens::SPACE_SM)
        .py(tokens::SPACE_XS)
        .border_1()
        .border_color(palette::border())
        .cursor_pointer()
        .bg(palette::bg_control())
        .hover(|d| {
            d.bg(palette::bg_control_hover())
                .border_color(palette::accent())
        })
        .on_mouse_down(MouseButton::Left, on_click)
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            svg()
                .path(icon)
                .size_3p5()
                .text_color(palette::text_muted()),
        )
        .child(label.into())
        .when(signals, |d| {
            d.child(
                svg()
                    .path(icons::AUDIO_WAVEFORM)
                    .size_3()
                    .text_color(palette::text_faint()),
            )
        })
}

/// Hidden for good once `panel_dragged` is saved, and for the length of a drag before that.
fn design_hint_shows(design: bool, dragged: bool, dragging: bool, dock_empty: bool) -> bool {
    design && !dragged && !dragging && !dock_empty
}

/// The hook behind `rox_dock::on_panel_dropped`: the first drop saves the setting.
pub(super) fn panel_dropped(cx: &mut App) {
    if !settings::panel_dragged() {
        declared::PANEL_DRAGGED.set(true, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::design_hint_shows;

    #[test]
    fn the_design_hint_stays_gone_once_a_panel_has_dropped() {
        assert!(design_hint_shows(true, false, false, false));
        assert!(!design_hint_shows(true, false, true, false), "mid-drag");
        assert!(
            !design_hint_shows(false, false, false, false),
            "design mode off"
        );
        assert!(
            !design_hint_shows(true, false, false, true),
            "the launcher has the dock"
        );

        for design in [true, false] {
            assert!(!design_hint_shows(design, true, false, false), "saved");
        }
    }
}
