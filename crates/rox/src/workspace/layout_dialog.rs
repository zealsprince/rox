use super::*;
use crate::workspace_export;

pub(super) enum LayoutDialog {
    Save(Entity<InputState>),
    ConfirmOverwrite(String),
    ConfirmApply(String),
    SaveWorkspace(Entity<InputState>),
    ConfirmOverwriteWorkspace(String),
    ConfirmApplyWorkspace {
        card: Box<crate::workspaces::ApplyCard>,
        imported: bool,
        update: Option<crate::addons::Update>,
    },
    ExportWorkspace(Box<workspace_export::Form>),
    ConfirmCloseLocked {
        panel: Arc<dyn PanelView>,
        tabs: WeakEntity<TabPanel>,
        name: SharedString,
    },
    ConfirmTrash {
        library: Entity<rox_services::catalog::Library>,
        files: Vec<PathBuf>,
    },
    ConfirmDelete(rox_panel_api::openers::Confirm),
    ConfirmConvert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Conversion {
    OneGrid,
    EachGroup,
}

impl LayoutDialog {
    pub(super) fn destructive(&self) -> bool {
        match self {
            LayoutDialog::ConfirmOverwrite(_)
            | LayoutDialog::ConfirmOverwriteWorkspace(_)
            | LayoutDialog::ConfirmTrash { .. }
            | LayoutDialog::ConfirmDelete(_)
            | LayoutDialog::ConfirmConvert => true,

            LayoutDialog::Save(_)
            | LayoutDialog::ConfirmApply(_)
            | LayoutDialog::SaveWorkspace(_)
            | LayoutDialog::ConfirmApplyWorkspace { .. }
            | LayoutDialog::ExportWorkspace(_)
            | LayoutDialog::ConfirmCloseLocked { .. } => false,
        }
    }
}

impl Workspace {
    pub(crate) fn open_save_workspace_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "workspace-dialog-workspace-name-placeholder",
                window,
                cx,
            )
        });
        self._layout_input =
            Some(
                cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.commit_save_workspace(window, cx);
                    }
                }),
            );
        window.focus(&input.focus_handle(cx));
        self.layout_dialog = Some(LayoutDialog::SaveWorkspace(input));
        cx.notify();
    }

    fn commit_save_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::SaveWorkspace(input)) = &self.layout_dialog else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        // Flush the live dock first: panel config only reaches the settings file on the next dump.
        self.persist(window, cx);
        if crate::workspaces::path_for(&name).exists() {
            self.layout_dialog = Some(LayoutDialog::ConfirmOverwriteWorkspace(name));
            self._layout_input = None;
            cx.notify();
            return;
        }
        crate::workspaces::save_live(&name, cx);
        self.close_layout_dialog(window, cx);
    }

    fn overwrite_workspace_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &self.layout_dialog {
            Some(LayoutDialog::ConfirmOverwriteWorkspace(name)) => name.clone(),
            _ => return,
        };

        self.persist(window, cx);

        crate::workspaces::save_live(&name, cx);
        self.close_layout_dialog(window, cx);
    }

    /// `shaders` is the one click on this path that may write the approved list.
    fn apply_workspace_confirmed(
        &mut self,
        shaders: ApplyShaders,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = match &self.layout_dialog {
            Some(LayoutDialog::ConfirmApplyWorkspace { card, .. }) => {
                if shaders == ApplyShaders::Wear {
                    card.approve_shaders();
                }
                card.name.clone()
            }
            _ => return,
        };
        self.apply_workspace(&name, shaders, ShaderNotice::Told, window, cx);
        self.close_layout_dialog(window, cx);
    }

    /// The look on screen goes out under the name of the workspace in use. Its saved copy can be
    /// older, and stays as it is.
    pub(super) fn export_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = Settings::load();
        let bundle = crate::workspaces::snapshot(&settings.look.bundle.name, &settings);
        let pictures = crate::previews::can_capture();
        let form = workspace_export::Form::new(&bundle, pictures, window, cx);
        self.raise_confirm(LayoutDialog::ExportWorkspace(Box::new(form)), window, cx);
    }

    fn export_confirmed(&mut self, pictured: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(LayoutDialog::ExportWorkspace(form)) = self.layout_dialog.as_mut()
            && !form.ready(window, cx)
        {
            cx.notify();
            return;
        }

        let Some(LayoutDialog::ExportWorkspace(form)) = self.layout_dialog.take() else {
            return;
        };
        self.close_layout_dialog(window, cx);

        let capture = pictured.then(|| form.capture(cx));
        self.export_running(&form.name, form.details(cx), capture, window, cx);
    }

    fn export_running(
        &mut self,
        name: &str,
        details: workspace_export::Details,
        capture: Option<workspace_export::Capture>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Panel config only reaches the settings file on the next dump.
        self.persist(window, cx);
        let bundle = crate::workspaces::snapshot(name, &Settings::load());

        workspace_export::start(
            name,
            workspace_export::Source::Running(Box::new(bundle)),
            details,
            capture,
            "workspace menu",
            window.window_handle(),
            cx,
        );
    }

    pub(super) fn import_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "menubar: import workspace",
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
            this.update_in(cx, |this, window, cx| {
                this.import_workspace_file(path, window, cx)
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn import_workspace_file(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bundle = match crate::workspaces::import_file(&path) {
            Ok(bundle) => bundle,
            Err(e) => {
                log::warn!("workspace: importing {}: {e}", path.display());
                let file = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                rox_panel_api::toast::Toast::new(panel::Tone::Bad, e)
                    .title(rox_i18n::t!(
                        "settings-workspace-import-failed",
                        file = file
                    ))
                    .show(window, cx);
                return;
            }
        };

        self.offer_imported(&bundle, cx);
    }

    pub(crate) fn offer_imported(
        &mut self,
        bundle: &rox_core::settings::WorkspaceBundle,
        cx: &mut Context<Self>,
    ) {
        self.layout_dialog = Some(LayoutDialog::ConfirmApplyWorkspace {
            card: Box::new(crate::workspaces::ApplyCard::of(bundle)),
            imported: true,
            update: None,
        });
        cx.notify();
        native_menu::rebuild(cx);
    }

    pub(crate) fn offer_update(
        &mut self,
        bundle: &rox_core::settings::WorkspaceBundle,
        update: crate::addons::Update,
        cx: &mut Context<Self>,
    ) {
        self.layout_dialog = Some(LayoutDialog::ConfirmApplyWorkspace {
            card: Box::new(crate::workspaces::ApplyCard::of(bundle)),
            imported: true,
            update: Some(update),
        });
        cx.notify();
        native_menu::rebuild(cx);
    }
}

impl Workspace {
    pub(crate) fn open_save_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "workspace-dialog-layout-name-placeholder",
                window,
                cx,
            )
        });
        self._layout_input =
            Some(
                cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.commit_save(window, cx);
                    }
                }),
            );
        window.focus(&input.focus_handle(cx));
        self.layout_dialog = Some(LayoutDialog::Save(input));
        cx.notify();
    }

    fn commit_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::Save(input)) = &self.layout_dialog else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        let Ok(dump) = self.dock_dump(cx) else {
            return;
        };
        let current = window_size(window);
        Settings::update(move |s| {
            let size = layouts::saved_size(&s.look, &name, current);
            s.look.layout_edits.remove(name.as_str());
            if let Some(existing) = s.look.bundle.layouts.iter_mut().find(|l| l.name == name) {
                existing.dump = dump;
                existing.size = size;
            } else {
                s.look.bundle.layouts.push(NamedLayout { name, dump, size });
            }
        });
        self.close_layout_dialog(window, cx);
    }

    fn overwrite_layout(&mut self, name: &str, window: &Window, cx: &mut Context<Self>) {
        let name = name.to_string();
        let Ok(dump) = self.dock_dump(cx) else {
            return;
        };
        let current = window_size(window);
        Settings::update(move |s| {
            let size = layouts::saved_size(&s.look, &name, current);
            s.look.layout_edits.remove(name.as_str());
            if let Some(existing) = s.look.bundle.layouts.iter_mut().find(|l| l.name == name) {
                existing.dump = dump;
                existing.size = size;
            } else {
                s.look.bundle.layouts.push(NamedLayout { name, dump, size });
            }
        });
        cx.notify();
    }

    fn overwrite_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &self.layout_dialog {
            Some(LayoutDialog::ConfirmOverwrite(name)) => name.clone(),
            _ => return,
        };
        self.overwrite_layout(&name, window, cx);
        self.close_layout_dialog(window, cx);
    }

    fn apply_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &self.layout_dialog {
            Some(LayoutDialog::ConfirmApply(name)) => name.clone(),
            _ => return,
        };
        self.apply_named_layout(&name, window, cx);
        self.close_layout_dialog(window, cx);
    }

    pub(crate) fn confirm_close_locked(
        &mut self,
        panel: Arc<dyn PanelView>,
        tabs: WeakEntity<TabPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = panel
            .tab_name(cx)
            .unwrap_or_else(|| panel::display_name(panel.panel_name(cx)).into());
        self.layout_dialog = Some(LayoutDialog::ConfirmCloseLocked { panel, tabs, name });
        window.focus(&self.focus);
        cx.notify();
    }

    fn close_locked_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::ConfirmCloseLocked { panel, tabs, .. }) = &self.layout_dialog else {
            return;
        };
        let panel = panel.clone();
        let id = panel.view().entity_id();
        if composite::hosts(id, cx) {
            // Deferred: recording the close reads this workspace for its dock.
            window.defer(cx, move |window, cx| {
                composite::close_hosted(id, window, cx);
            });
        } else if let Some(tabs) = tabs.upgrade() {
            tabs.update(cx, |tabs, cx| tabs.remove_panel(panel, window, cx));
        }
        self.close_layout_dialog(window, cx);
    }

    pub(crate) fn confirm_trash(
        &mut self,
        state: AppState,
        ids: Vec<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ids.is_empty() {
            return;
        }

        if !panel::trashable(&state, &ids, cx) {
            // `post` would update this window again from inside its own update.
            Toast::new(Tone::Info, rox_i18n::t!("workspace-trash-not-files")).show(window, cx);
            return;
        }

        let Ok(mut files) = state.library.read(cx).paths_for(&ids) else {
            return;
        };
        files.sort();
        files.dedup();
        if files.is_empty() {
            return;
        }

        let dialog = LayoutDialog::ConfirmTrash {
            library: state.library.clone(),
            files,
        };
        self.raise_confirm(dialog, window, cx);
    }

    pub(super) fn raise_confirm(
        &mut self,
        dialog: LayoutDialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.layout_dialog.is_none() {
            self.focus_before_dialog = window.focused(cx);
        }

        self.layout_dialog = Some(dialog);
        window.activate_window();
        window.focus(&self.focus);
        cx.notify();
    }

    fn delete_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::ConfirmDelete(ask)) = self.layout_dialog.take() else {
            return;
        };
        self.close_layout_dialog(window, cx);

        (ask.run)(cx);
    }

    /// Always the OS trash, never an unlink: a wrong click has to be undoable.
    fn trash_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::ConfirmTrash { library, files }) = self.layout_dialog.take() else {
            return;
        };
        self.close_layout_dialog(window, cx);

        let origin = window.window_handle();
        let total = files.len();
        cx.spawn(async move |_, cx| {
            let (trashed, first_error) = cx
                .background_executor()
                .spawn(async move {
                    let mut trashed = Vec::new();
                    let mut first_error = None;

                    for path in files {
                        match trash::delete(&path) {
                            Ok(()) => trashed.push(path),

                            Err(e) => {
                                log::warn!("trash {}: {e}", path.display());
                                first_error.get_or_insert_with(|| {
                                    crate::duplicates::trash_failure(&path, &e)
                                });
                            }
                        }
                    }

                    (trashed, first_error)
                })
                .await;

            cx.update(|cx| {
                let moved = trashed.len();
                library.update(cx, |library, cx| library.remove_files(trashed, cx));

                match first_error {
                    None => Toast::new(
                        Tone::Good,
                        rox_i18n::t!("workspace-trash-done", count = moved as u64),
                    ),

                    Some(error) => Toast::new(Tone::Bad, error).title(rox_i18n::t!(
                        "workspace-trash-failed",
                        failed = (total - moved) as u64,
                        count = total as u64
                    )),
                }
                .post(origin, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Capture phase: a focused search box would otherwise eat Escape before the dialog hears it.
    pub(super) fn dialog_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(dialog) = self.layout_dialog.as_ref() else {
            return false;
        };
        if event.keystroke.modifiers.modified() {
            return false;
        }
        if event.keystroke.key == "escape" {
            self.close_layout_dialog(window, cx);
            return true;
        }

        if event.keystroke.key != "enter" || !self.dialog_focus.is_focused(window) {
            return false;
        }

        if dialog.destructive() {
            self.close_layout_dialog(window, cx);
            return true;
        }

        enum Yes {
            Apply,
            ApplyWorkspace,
            CloseLocked,
        }
        let yes = match dialog {
            LayoutDialog::ConfirmApply(_) => Some(Yes::Apply),
            LayoutDialog::ConfirmApplyWorkspace { card, .. } => {
                (!card.splits_apply()).then_some(Yes::ApplyWorkspace)
            }
            LayoutDialog::ConfirmCloseLocked { .. } => Some(Yes::CloseLocked),
            _ => None,
        };
        match yes {
            Some(Yes::Apply) => self.apply_confirmed(window, cx),
            Some(Yes::ApplyWorkspace) => {
                self.apply_workspace_confirmed(ApplyShaders::Skip, window, cx)
            }
            Some(Yes::CloseLocked) => self.close_locked_confirmed(window, cx),
            None => return false,
        }
        true
    }

    pub(super) fn close_layout_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layout_dialog = None;
        self._layout_input = None;

        match self.focus_before_dialog.take() {
            Some(before) => {
                window.focus(&before);

                cx.on_next_frame(window, |this, window, cx| {
                    if !this.focus.contains_focused(window, cx) {
                        window.focus(&this.focus);
                    }
                });
            }
            None => window.focus(&self.focus),
        }
        cx.notify();

        native_menu::rebuild(cx);
    }
}

impl Workspace {
    pub(super) fn layout_dialog_overlay(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.layout_dialog.as_ref()?;
        let destructive = dialog.destructive();

        let typing = matches!(
            dialog,
            LayoutDialog::Save(_) | LayoutDialog::SaveWorkspace(_)
        );
        if !typing && !self.dialog_focus.contains_focused(window, cx) {
            window.focus(&self.dialog_focus);
        }
        let card = div()
            .track_focus(&self.dialog_focus)
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .w(px(match dialog {
                LayoutDialog::ConfirmConvert => 400.,
                _ => 320.,
            }))
            .p(tokens::SPACE_MD)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_menu_opaque())
            .border_1()
            .border_color(palette::border_light())
            .shadow_md()
            .occlude();
        let card = match dialog {
            LayoutDialog::Save(input) => card
                .key_context("SearchInput")
                .child(div().child(rox_i18n::t!("workspace-dialog-save-layout-title")))
                .child(Input::new(input))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            false,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-save"),
                            true,
                            cx.listener(|this, _, window, cx| this.commit_save(window, cx)),
                        )),
                ),
            LayoutDialog::ConfirmOverwrite(name) => card
                .child(div().child(rox_i18n::t!(
                    "workspace-dialog-overwrite-title",
                    name = name.as_str()
                )))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("workspace-layout-overwrite-body")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            destructive,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-overwrite"),
                            !destructive,
                            cx.listener(|this, _, window, cx| this.overwrite_confirmed(window, cx)),
                        )),
                ),
            LayoutDialog::ConfirmApply(name) => card
                .child(div().child(rox_i18n::t!(
                    "workspace-dialog-apply-title",
                    name = name.as_str()
                )))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("workspace-layout-apply-body")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            false,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-apply"),
                            true,
                            cx.listener(|this, _, window, cx| this.apply_confirmed(window, cx)),
                        )),
                ),
            LayoutDialog::SaveWorkspace(input) => card
                .key_context("SearchInput")
                .child(div().child(rox_i18n::t!("workspace-dialog-save-workspace-title")))
                .child(Input::new(input))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            false,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-save"),
                            true,
                            cx.listener(|this, _, window, cx| {
                                this.commit_save_workspace(window, cx)
                            }),
                        )),
                ),
            LayoutDialog::ConfirmOverwriteWorkspace(name) => card
                .child(div().child(rox_i18n::t!(
                    "workspace-dialog-overwrite-title",
                    name = name.as_str()
                )))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("workspace-overwrite-body")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            destructive,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-overwrite"),
                            !destructive,
                            cx.listener(|this, _, window, cx| {
                                this.overwrite_workspace_confirmed(window, cx)
                            }),
                        )),
                ),
            LayoutDialog::ConfirmApplyWorkspace {
                card: bundle_card,
                imported,
                update,
            } => {
                let shaders = bundle_card.shader_line();
                let split = bundle_card.splits_apply();

                let body = crate::package_card::apply_body(
                    bundle_card,
                    crate::package_card::ApplyText {
                        lead: Some(match (update, *imported) {
                            (Some(_), _) => rox_i18n::t!("workspace-apply-updated-body"),
                            (None, true) => rox_i18n::t!("workspace-apply-imported-body"),
                            (None, false) => rox_i18n::t!("workspace-apply-body"),
                        }),
                        version: update.as_ref().map(|update| match update.from.is_empty() {
                            true => rox_i18n::t!(
                                "workspace-apply-updated-version",
                                to = update.to.as_str()
                            ),
                            false => rox_i18n::t!(
                                "workspace-apply-updated-versions",
                                from = update.from.as_str(),
                                to = update.to.as_str()
                            ),
                        }),
                        notes: update
                            .as_ref()
                            .map(|update| SharedString::from(update.notes.clone())),
                        acts: true,
                    },
                );

                let footer = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .justify_end()
                    .gap(tokens::SPACE_SM)
                    .child(dialog_button(
                        if *imported {
                            rox_i18n::t!("workspace-dialog-not-now")
                        } else {
                            rox_i18n::t!("workspace-dialog-cancel")
                        },
                        false,
                        cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                    ))
                    .child(dialog_button(
                        if split {
                            rox_i18n::t!("workspace-dialog-without-shaders")
                        } else {
                            rox_i18n::t!("workspace-dialog-apply")
                        },
                        !split,
                        cx.listener(|this, _, window, cx| {
                            this.apply_workspace_confirmed(ApplyShaders::Skip, window, cx)
                        }),
                    ))
                    .children(split.then(|| {
                        dialog_button(
                            if shaders.is_some() {
                                rox_i18n::t!("workspace-dialog-approve-apply")
                            } else {
                                rox_i18n::t!("workspace-dialog-with-shaders")
                            },
                            true,
                            cx.listener(|this, _, window, cx| {
                                this.apply_workspace_confirmed(ApplyShaders::Wear, window, cx)
                            }),
                        )
                    }));

                dialog_card("workspace-apply-card", body, footer)
                    .w(px(crate::package_card::WIDTH))
                    .track_focus(&self.dialog_focus)
                    .occlude()
            }
            LayoutDialog::ExportWorkspace(form) => {
                let body = workspace_export::body(
                    form,
                    |this: &mut Self| match this.layout_dialog.as_mut() {
                        Some(LayoutDialog::ExportWorkspace(form)) => Some(form),
                        _ => None,
                    },
                    cx,
                );
                let footer = workspace_export::footer(
                    form,
                    |this: &mut Self, window, cx| this.close_layout_dialog(window, cx),
                    |this, pictured, window, cx| this.export_confirmed(pictured, window, cx),
                    cx,
                );

                // The typing context keeps the transport's bare keys out of the fields.
                dialog_card("workspace-export-card", body, footer)
                    .w(workspace_export::WIDTH)
                    .key_context("SearchInput")
                    .track_focus(&self.dialog_focus)
                    .occlude()
            }
            LayoutDialog::ConfirmCloseLocked { name, .. } => card
                .child(div().child(rox_i18n::t!(
                    "workspace-dialog-close-title",
                    name = name.as_ref()
                )))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("workspace-panel-locked-close-body")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            false,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-close"),
                            true,
                            cx.listener(|this, _, window, cx| {
                                this.close_locked_confirmed(window, cx)
                            }),
                        )),
                ),
            LayoutDialog::ConfirmTrash { files, .. } => card
                .child(div().child(rox_i18n::t!(
                    "workspace-trash-title",
                    count = files.len() as u64
                )))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("workspace-trash-body")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            destructive,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-trash"),
                            !destructive,
                            cx.listener(|this, _, window, cx| this.trash_confirmed(window, cx)),
                        )),
                ),
            LayoutDialog::ConfirmDelete(ask) => card
                .child(div().child(ask.title.clone()))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(ask.body.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            destructive,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            ask.yes.clone(),
                            !destructive,
                            cx.listener(|this, _, window, cx| this.delete_confirmed(window, cx)),
                        )),
                ),
            LayoutDialog::ConfirmConvert => {
                let note = |key: &'static str| {
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!(key))
                };

                card.child(div().child(rox_i18n::t!("workspace-dialog-convert-title")))
                    .child(note("workspace-dialog-convert-one-body"))
                    .child(note("workspace-dialog-convert-each-body"))
                    .child(note("workspace-dialog-convert-body"))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .justify_end()
                            .gap(tokens::SPACE_SM)
                            .child(dialog_button(
                                rox_i18n::t!("workspace-dialog-cancel"),
                                destructive,
                                cx.listener(|this, _, window, cx| {
                                    this.close_layout_dialog(window, cx)
                                }),
                            ))
                            .child(dialog_button(
                                rox_i18n::t!("workspace-dialog-convert-one"),
                                !destructive,
                                cx.listener(|this, _, window, cx| {
                                    this.convert_confirmed(Conversion::OneGrid, window, cx)
                                }),
                            ))
                            .child(dialog_button(
                                rox_i18n::t!("workspace-dialog-convert-each"),
                                !destructive,
                                cx.listener(|this, _, window, cx| {
                                    this.convert_confirmed(Conversion::EachGroup, window, cx)
                                }),
                            )),
                    )
            }
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p(tokens::SPACE_MD)
                .bg(rgba(0x00000066))
                .child(card)
                .into_any_element(),
        )
    }
}

fn dialog_button(
    label: impl Into<SharedString>,
    primary: bool,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex_none()
        .px(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .map(|d| {
            if primary {
                d.bg(palette::accent())
                    .text_color(palette::text_on_accent())
                    .hover(|d| d.opacity(0.9))
            } else {
                d.bg(palette::bg_control())
                    .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
                    .hover(|d| d.bg(palette::bg_control_hover()))
            }
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            window.prevent_default();
            on_click(event, window, cx);
        })
        .child(label.into())
}
