use super::*;

use std::sync::LazyLock;
use std::time::SystemTime;

use rox_core::settings::PanelPreset;
use rox_core::settings::panel_presets::SaveScope;

/// The page's lists, reread only when a file they come from changes, so a render reads no
/// settings. The legacy settings file is in the set because a missing look file falls back to it.
#[derive(Default)]
pub(super) struct LayoutLists {
    stamps: Option<Vec<Option<(u64, SystemTime)>>>,
    layouts: Vec<Preset>,
    panel_presets: Vec<PanelPreset>,
    global_presets: Vec<PanelPreset>,
}

/// Every path helper makes the data folder, so the paths are worked out once.
static SOURCES: LazyLock<[PathBuf; 3]> = LazyLock::new(|| {
    [
        settings::look_path(),
        settings::presets_path(),
        settings::settings_path(),
    ]
});

fn stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

impl SettingsWindow {
    /// Runs while the page can build: it's open, or a search spans every page.
    pub(super) fn sync_layout_lists(&mut self, building: bool) {
        if !building {
            return;
        }

        let stamps: Vec<_> = SOURCES.iter().map(|path| stamp(path)).collect();
        if self.layout_lists.stamps.as_ref() == Some(&stamps) {
            return;
        }

        let settings = Settings::load();
        self.layout_lists = LayoutLists {
            stamps: Some(stamps),
            layouts: rox_core::settings::layouts::all(&settings),
            panel_presets: rox_core::settings::panel_presets::all(&settings),
            global_presets: rox_core::settings::panel_presets::global(&settings),
        };
    }

    pub(crate) fn layout_page(
        &self,
        q: &Query,
        page_w: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let live = self.workspace.upgrade().is_some();
        PageBody::new()
            .section(self.presets_section(q, live, page_w, window, cx))
            .section(Section::new(
                q,
                icons::LAYOUT_DASHBOARD,
                rox_i18n::t!("settings-workspace-section-composition"),
                None,
                |rows| {
                    rows.custom(
                        &[
                            "dock", "panels", "tree", "splits", "tabs", "layout", "canvas",
                            "convert",
                        ],
                        || self.composition.clone().into_any_element(),
                    )
                },
            ))
            .section(self.panel_presets_section(q, cx))
            .section(self.global_presets_section(q, cx))
    }

    fn presets_section(
        &self,
        q: &Query,
        live: bool,
        page_w: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Section {
        let fit = RowFit::new(page_w, window);
        let presets = &self.layout_lists.layouts;

        let save = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(name_field(
                &self.layout_name,
                rox_i18n::t!("settings-workspace-layout-name-placeholder"),
                window,
            ))
            .child(small_button(
                rox_i18n::t!("workspace-save-current"),
                icons::FOLDER_PLUS,
                !live,
                cx.listener(|this, _, window, cx| this.save_layout_preset(window, cx)),
            ))
            .child(small_button(
                rox_i18n::t!("workspace-import"),
                icons::DOWNLOAD,
                false,
                cx.listener(|this, _, window, cx| this.import_preset(window, cx)),
            ));

        Section::new(
            q,
            icons::LAYOUT_GRID,
            rox_i18n::t!("settings-workspace-section-layouts"),
            Some(save.into_any_element()),
            |rows| {
                rows.custom(
                    &["preset", "dock", "panels", "mini", "primary", "save"],
                    || {
                        let mut list = div().flex().flex_col().gap(tokens::SPACE_XS).child(
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("settings-workspace-layouts-hint")),
                        );
                        if presets.is_empty() {
                            list = list.child(
                                div()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("settings-workspace-layouts-empty")),
                            );
                        } else {
                            list =
                                list.child(div().flex().flex_col().children(
                                    presets.iter().map(|preset| {
                                        self.preset_row(preset, live, fit, window, cx)
                                    }),
                                ));
                        }
                        list.into_any_element()
                    },
                )
            },
        )
    }

    fn panel_presets_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let presets = &self.layout_lists.panel_presets;

        Section::new(
            q,
            icons::COPY,
            rox_i18n::t!("settings-workspace-section-panel-presets"),
            None,
            |rows| {
                rows.custom(
                    &["panel", "preset", "saved", "configured", "add panel"],
                    || {
                        let mut list = div().flex().flex_col().gap(tokens::SPACE_XS).child(
                            kbd_line([
                                Seg::Text(rox_i18n::t!(
                                    "settings-workspace-panel-presets-hint-before"
                                )),
                                Seg::Key(rox_i18n::t!("workspace-context-add-panel")),
                                Seg::Text(rox_i18n::t!("workspace-hint-then")),
                                Seg::Key(rox_i18n::t!("menu-panels-presets")),
                                Seg::Text(rox_i18n::t!(
                                    "settings-workspace-panel-presets-hint-after"
                                )),
                            ])
                            .text_xs(),
                        );
                        if presets.is_empty() {
                            list = list.child(
                                div()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("settings-workspace-panel-presets-empty")),
                            );
                        } else {
                            list = list.child(div().flex().flex_col().children(
                                presets.iter().map(|preset| {
                                    self.panel_preset_row(preset.clone(), SaveScope::Workspace, cx)
                                }),
                            ));
                        }
                        list.into_any_element()
                    },
                )
            },
        )
    }

    fn global_presets_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let presets = &self.layout_lists.global_presets;

        Section::new(
            q,
            icons::GLOBE,
            rox_i18n::t!("settings-workspace-section-global-presets"),
            None,
            |rows| {
                rows.custom(
                    &["panel", "preset", "global", "shared", "everywhere"],
                    || {
                        let mut list = div().flex().flex_col().gap(tokens::SPACE_XS).child(
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("settings-workspace-global-presets-hint")),
                        );
                        if presets.is_empty() {
                            list =
                                list.child(div().text_color(palette::text_muted()).child(
                                    rox_i18n::t!("settings-workspace-global-presets-empty"),
                                ));
                        } else {
                            list = list.child(div().flex().flex_col().children(
                                presets.iter().map(|preset| {
                                    self.panel_preset_row(preset.clone(), SaveScope::Global, cx)
                                }),
                            ));
                        }
                        list.into_any_element()
                    },
                )
            },
        )
    }

    fn panel_preset_row(
        &self,
        preset: rox_core::settings::PanelPreset,
        scope: SaveScope,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind = preset
            .panel_name()
            .map(rox_panel_api::panel::display_name)
            .unwrap_or_else(|| {
                rox_i18n::t!("settings-workspace-panel-preset-unknown-kind").to_string()
            });
        let icon = crate::panel_presets::icon_for(&preset);
        let name = preset.name;
        let id_prefix = match scope {
            SaveScope::Workspace => "panel-preset-row",
            SaveScope::Global => "global-preset-row",
        };
        div()
            .id(ElementId::Name(format!("{id_prefix}:{name}").into()))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .child(
                svg()
                    .path(icon)
                    .size_3p5()
                    .text_color(palette::text_muted()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(SharedString::from(name.clone())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(kind)),
            )
            .child(icon_button(icons::TRASH, false, {
                cx.listener(move |this, _, _, cx| {
                    this.pending = Some(Pending::DeletePanelPreset {
                        scope,
                        name: name.clone(),
                    });
                    cx.notify();
                })
            }))
            .into_any_element()
    }

    fn preset_row(
        &self,
        preset: &Preset,
        live: bool,
        fit: RowFit,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_primary = self.primary_layout.as_deref() == Some(preset.name.as_str());
        let is_mini = self.mini_layout.as_deref() == Some(preset.name.as_str());
        let name = preset.name.clone();
        let roles = row_actions()
            .gap(tokens::SPACE_XS)
            .child(role_chip(
                rox_i18n::t_static("settings-workspace-role-primary"),
                is_primary,
                {
                    let name = name.clone();
                    cx.listener(move |this, _, _, cx| this.set_primary(&name, cx))
                },
            ))
            .child(role_chip(
                rox_i18n::t_static("settings-workspace-role-mini"),
                is_mini,
                {
                    let name = name.clone();
                    cx.listener(move |this, _, _, cx| this.set_mini(&name, cx))
                },
            ))
            .child(role_chip(
                rox_i18n::t_static("settings-workspace-role-size"),
                preset.size.is_some(),
                {
                    let name = name.clone();
                    cx.listener(move |this, _, _, cx| this.toggle_window_size(&name, cx))
                },
            ));

        let actions = row_actions()
            .child(small_button(
                rox_i18n::t!("workspace-dialog-apply"),
                icons::CHECK,
                !live,
                {
                    let name = name.clone();
                    cx.listener(move |this, _, _, cx| this.apply_preset(&name, cx))
                },
            ))
            .child(fit.export(format!("preset-export:{name}"), {
                let name = name.clone();
                cx.listener(move |this, _, _, cx| this.export_preset(&name, cx))
            }))
            .child(
                button_pair()
                    .child(small_button(
                        rox_i18n::t!("workspace-dialog-overwrite"),
                        icons::REFRESH_CW,
                        !live,
                        {
                            let name = name.clone();
                            cx.listener(move |this, _, _, cx| {
                                this.pending = Some(Pending::OverwritePreset(name.clone()));
                                cx.notify();
                            })
                        },
                    ))
                    .child(icon_button(icons::TRASH, false, {
                        let name = name.clone();
                        cx.listener(move |this, _, _, cx| {
                            this.pending = Some(Pending::DeletePreset(name.clone()));
                            cx.notify();
                        })
                    })),
            );

        let text = text_width(name.clone(), BODY_TEXT, settings::app_font(), window);
        let floor = fit.name_floor(text, window.rem_size());

        table_row(ElementId::Name(format!("preset-row:{name}").into()))
            .child(
                row_name()
                    .min_w(floor)
                    .truncate()
                    .child(SharedString::from(name)),
            )
            .child(roles)
            .child(actions)
            .into_any_element()
    }

    fn save_layout_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let name = self.layout_name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        if Settings::load()
            .look
            .bundle
            .layouts
            .iter()
            .any(|l| l.name == name)
        {
            self.pending = Some(Pending::OverwritePreset(name));
            cx.notify();
            return;
        }
        let dump = workspace.read(cx).dock().read(cx).dump(cx);
        let Ok(dump) = serde_json::to_value(dump) else {
            return;
        };
        let size = self.workspace_window_size(cx);
        Settings::update(move |s| s.look.bundle.layouts.push(NamedLayout { name, dump, size }));
        self.layout_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    pub(super) fn overwrite_preset(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(workspace) = self.workspace.upgrade() {
            let dump = workspace.read(cx).dock().read(cx).dump(cx);
            if let Ok(dump) = serde_json::to_value(dump) {
                let size = self.workspace_window_size(cx);
                Settings::update(move |s| {
                    if let Some(existing) =
                        s.look.bundle.layouts.iter_mut().find(|l| l.name == name)
                    {
                        existing.dump = dump;
                        existing.size = existing.size.and(size);
                    }
                });
            }
        }
        self.layout_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn workspace_window_size(&self, cx: &mut App) -> Option<LayoutSize> {
        self.workspace_window
            .update(cx, |_, window, _| {
                let s = window.window_bounds().get_bounds().size;
                LayoutSize {
                    width: s.width.into(),
                    height: s.height.into(),
                    ..Default::default()
                }
            })
            .ok()
    }

    fn apply_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        let workspace = self.workspace.clone();
        let name = name.to_string();
        self.workspace_window
            .update(cx, |_, window, cx| {
                if let Some(workspace) = workspace.upgrade() {
                    workspace.update(cx, |workspace, cx| {
                        workspace.apply_named_layout(&name, window, cx);
                    });
                }
            })
            .ok();
        cx.notify();
    }

    fn set_primary(&mut self, name: &str, cx: &mut Context<Self>) {
        let clear = self.primary_layout.as_deref() == Some(name);
        self.primary_layout = (!clear).then(|| name.to_string());
        let value = self.primary_layout.clone();
        Settings::update(move |s| s.look.bundle.primary_layout = value);
        self.sync_roles_to_workspace(cx);
        cx.notify();
    }

    fn set_mini(&mut self, name: &str, cx: &mut Context<Self>) {
        let clear = self.mini_layout.as_deref() == Some(name);
        self.mini_layout = (!clear).then(|| name.to_string());
        let value = self.mini_layout.clone();
        Settings::update(move |s| s.look.bundle.mini_layout = value);
        self.sync_roles_to_workspace(cx);
        cx.notify();
    }

    fn toggle_window_size(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(preset) = self.layout_lists.layouts.iter().find(|p| p.name == name) else {
            return;
        };

        let size = match preset.size {
            Some(_) => None,
            None => self.workspace_window_size(cx),
        };
        let name = name.to_string();
        Settings::update(move |s| {
            rox_core::settings::layouts::set_restores_size(&mut s.look, &name, size)
        });
        cx.notify();
    }

    pub(super) fn delete_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        let name = name.to_string();
        if self.primary_layout.as_deref() == Some(name.as_str()) {
            self.primary_layout = None;
        }
        if self.mini_layout.as_deref() == Some(name.as_str()) {
            self.mini_layout = None;
        }
        Settings::update(|s| {
            s.look.layout_edits.remove(name.as_str());
            s.look.bundle.layouts.retain(|l| l.name != name);
            if s.look.bundle.primary_layout.as_deref() == Some(name.as_str()) {
                s.look.bundle.primary_layout = None;
            }
            if s.look.bundle.mini_layout.as_deref() == Some(name.as_str()) {
                s.look.bundle.mini_layout = None;
            }
        });
        self.sync_roles_to_workspace(cx);
        cx.notify();
    }

    fn sync_roles_to_workspace(&self, cx: &mut Context<Self>) {
        if let Some(workspace) = self.workspace.upgrade() {
            let primary = self.primary_layout.clone();
            let mini = self.mini_layout.clone();
            workspace.update(cx, |workspace, cx| {
                workspace.set_mini_roles(primary, mini);
                cx.notify();
            });
        }
    }

    fn export_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(preset) = rox_core::settings::layouts::resolve(&Settings::load(), name) else {
            return;
        };

        let mut dump = preset.dump;
        crate::workspace::denoise_f32(&mut dump);
        rox_core::settings::scrub_dump_send_keys(&mut dump);
        let home = dirs::home_dir().unwrap_or_default();
        let file = format!("{name}.json");
        let rx = rox_core::desktop::prompt_for_new_path(
            cx,
            "settings workspace: export layout",
            &home,
            Some(file.as_str()),
        );
        cx.spawn(async move |_, _| {
            let Ok(Ok(Some(path))) = rx.await else {
                return;
            };
            if let Ok(json) = serde_json::to_string_pretty(&dump) {
                std::fs::write(path, json).ok();
            }
        })
        .detach();
    }

    fn import_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "settings workspace: import layout",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            },
        );
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };
            let Some(mut dump) = std::fs::read_to_string(&path)
                .ok()
                .and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok())
                .filter(|value| serde_json::from_value::<DockAreaState>(value.clone()).is_ok())
            else {
                return;
            };
            rox_core::settings::scrub_dump_send_keys(&mut dump);
            rox_core::settings::scrub_dump_paths(&mut dump);
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "imported".to_string());
            let name = crate::workspaces::unique_name(&stem, |candidate| {
                rox_core::settings::layouts::all(&Settings::load())
                    .iter()
                    .any(|p| p.name == candidate)
            });
            Settings::update(move |s| {
                s.look.bundle.layouts.push(NamedLayout {
                    name,
                    dump,
                    size: None,
                })
            });
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }
}

fn role_chip(
    label: &'static str,
    active: bool,
    on_click: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .px(tokens::SPACE_SM)
        .py(px(2.))
        .text_xs()
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .map(|d| {
            if active {
                d.bg(palette::accent())
                    .text_color(palette::text_on_accent())
            } else {
                d.bg(palette::bg_control())
                    .text_color(palette::text_muted())
                    .hover(|d| d.bg(palette::bg_control_hover()))
            }
        })
        .on_mouse_down(MouseButton::Left, on_click)
        .child(label)
}
