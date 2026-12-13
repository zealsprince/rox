use super::*;

impl Workspace {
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
                            .py(tokens::SPACE_MD)
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .child(self.launcher_column(cx)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top(tokens::SPACE_SM)
                    .right(tokens::SPACE_SM)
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
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(tokens::SPACE_MD)
            .max_w(px(600.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .pb(tokens::SPACE_XS)
                    .child(
                        svg()
                            .path(icons::LOGO)
                            .size(px(40.))
                            .text_color(palette::text()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_color(palette::text())
                                    .child(rox_i18n::t!("workspace-launcher-title")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("workspace-launcher-hint")),
                            )
                            .when_some(self.layout_error.clone(), |d, message| {
                                d.child(
                                    div()
                                        .pt(tokens::SPACE_XS)
                                        .text_xs()
                                        .text_color(palette::accent())
                                        .child(message),
                                )
                            }),
                    ),
            )
            .children(catalog::menu_sections().map(|section| {
                let tiles = section.panels.iter().map(|def| {
                    launcher_tile(
                        rox_i18n::t!(def.label),
                        def.icon,
                        catalog::supports_signals(def),
                        cx.listener(move |this, _, window, cx| {
                            this.run(MenuAction::OpenPanel(def), window, cx);
                        }),
                    )
                });
                let group_label = section
                    .group
                    .map(|(label, _)| rox_i18n::t!(label))
                    .unwrap_or_else(|| rox_i18n::t!("menu-panels"));
                launcher_section(group_label, tiles)
            }))
            .children({
                let (single, branching): (Vec<_>, Vec<_>) = catalog::plugin_sections()
                    .into_iter()
                    .partition(|section| section.single());
                let mut sections = Vec::new();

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
                                    this.run_plugin_panel(
                                        &plugin,
                                        &key,
                                        PanelTarget::Open,
                                        window,
                                        cx,
                                    );
                                }),
                            ))
                        })
                        .collect();
                    sections.push(launcher_section(
                        rox_i18n::t!(catalog::PLUGINS_LABEL),
                        tiles,
                    ));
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
                                    this.run_plugin_panel(
                                        &plugin,
                                        &key,
                                        PanelTarget::Open,
                                        window,
                                        cx,
                                    );
                                }),
                            )
                        })
                        .collect();
                    sections.push(launcher_section(section.label, tiles));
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
                    sections.push(launcher_section(
                        rox_i18n::t!(catalog::RENDERERS_LABEL),
                        tiles,
                    ));
                }

                sections
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .pt(tokens::SPACE_XS)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .cursor_pointer()
                    .hover(|d| d.text_color(palette::text()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            crate::startup::welcome_window::open(this.state.clone(), cx);
                        }),
                    )
                    .child(rox_i18n::t!("workspace-launcher-need-help")),
            )
    }
}

fn tile_row() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap(tokens::SPACE_SM)
}

fn launcher_section(header: impl Into<SharedString>, tiles: impl IntoIterator<Item = Div>) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(header.into()),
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
        .px(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .bg(palette::bg_control())
        .hover(|d| d.bg(palette::bg_control_hover()))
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
