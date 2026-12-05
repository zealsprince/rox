use rox_net::sources::catalog::Origin;

use super::*;
use crate::integrations::notifications;

pub(super) struct CatalogAddress {
    pub(super) input: Entity<InputState>,
    refused: bool,
    _change: Subscription,
}

impl CatalogAddress {
    pub(super) fn new(
        value: &str,
        window: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) -> CatalogAddress {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(crate::catalog::ORIGIN)
                .default_value(value.to_string())
        });

        let _change = cx.subscribe_in(
            &input,
            window,
            |this: &mut SettingsWindow, input, event: &InputEvent, _, cx| match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    this.catalog_address.refused = !address_reads(&text);
                    cx.notify();
                }

                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    this.commit_catalog_address(cx);
                    cx.notify();
                }

                _ => {}
            },
        );

        CatalogAddress {
            input,
            refused: !address_reads(value),
            _change,
        }
    }
}

fn address_reads(text: &str) -> bool {
    text.trim().is_empty() || Origin::user(text).is_ok()
}

impl SettingsWindow {
    pub(super) fn commit_catalog_address(&mut self, cx: &mut App) {
        let text = self
            .catalog_address
            .input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if !address_reads(&text) {
            return;
        }

        let saved = match text.is_empty() {
            true => String::new(),
            false => Origin::user(&text)
                .map(|origin| origin.as_str().to_string())
                .unwrap_or_default(),
        };
        if Settings::load().catalog_origin == saved {
            return;
        }

        log::info!(
            "catalog: address set to {}",
            match saved.is_empty() {
                true => "rox's own",
                false => saved.as_str(),
            }
        );
        crate::catalog::set_address(&saved);
        Settings::update({
            let saved = saved.clone();
            move |s| s.catalog_origin = saved
        });
        crate::catalog::moved(cx);
    }

    fn catalog_address_field(&self) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_end()
            .gap(tokens::SPACE_XS)
            .child(Input::new(&self.catalog_address.input).w(px(280.)))
            .when(self.catalog_address.refused, |d| {
                d.child(
                    div()
                        .max_w(px(440.))
                        .text_xs()
                        .text_color(palette::tone_bad())
                        .child(rox_i18n::t!("settings-application-catalog-address-refused")),
                )
            })
            .into_any_element()
    }

    fn set_quit_to_tray(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_quit_to_tray(on, cx);
        Settings::update(move |s| s.quit_to_tray = on);
        tray::sync(cx);
        cx.notify();
    }

    fn set_track_notifications(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_track_notifications(on);
        Settings::update(move |s| s.track_notifications = on);
        notifications::sync(cx);
        cx.notify();
    }

    fn set_mini_pinned(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(mini) = self.mini_layout.clone() else {
            return;
        };
        crate::workspace::set_mini_pinned(mini, on, cx);
        cx.notify();
    }

    fn set_portable(&mut self, on: bool, cx: &mut Context<Self>) {
        let (Some(marker), Some(portable_dir)) =
            (settings::portable_marker(), settings::portable_data_dir())
        else {
            return;
        };
        if !on {
            let _ = std::fs::remove_file(&marker);
            self.portable = marker.exists();
            cx.notify();
            return;
        }
        if portable_dir.exists() {
            let _ = std::fs::write(&marker, b"");
            self.portable = marker.exists();
            cx.notify();
            return;
        }
        // Drop the marker only after the copy, so a restart mid-copy never boots on a half folder.
        self.portable = true;
        self.portable_busy = true;
        let source = settings::data_dir();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async move {
                    if copy_dir(&source, &portable_dir).is_ok() {
                        let _ = std::fs::write(&marker, b"");
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                this.portable_busy = false;
                this.portable = settings::portable_marker().is_some_and(|marker| marker.exists());
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn set_resize_lock(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_resize_lock(on, cx);
        Settings::update(move |s| s.resize_lock = on);
        cx.notify();
    }

    pub(super) fn application_page(&self, q: &Query, cx: &mut Context<Self>) -> PageBody {
        let mini_pin = self
            .mini_layout
            .as_deref()
            .filter(|_| placement::available(cx))
            .map(settings::layout_pinned);
        let tray_missing = settings::quit_to_tray() && !tray::resident(cx);
        let portable_control: AnyElement = if !self.portable_writable {
            readout(rox_i18n::t!("settings-application-portable-not-writable").to_string())
                .into_any_element()
        } else if self.portable_busy {
            readout(rox_i18n::t!("settings-application-portable-copying").to_string())
                .into_any_element()
        } else {
            panel::toggle(self.portable, Self::set_portable, cx).into_any_element()
        };
        let mut portable_row =
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(panel::setting_row(
                    rox_i18n::t!("settings-application-portable-mode"),
                    Some(rox_i18n::t!(
                        "settings-application-portable-mode.description"
                    )),
                    portable_control,
                ));

        if self.portable != settings::portable() && !self.portable_busy {
            portable_row = portable_row.child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-application-portable-restart-note")),
            );
        }
        PageBody::new()
            .section(Section::new(
                q,
                icons::LINK,
                rox_i18n::t!("settings-application-section-ai"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-application-enable-ai",
                        &["ai", "mcp", "agent", "assistant", "llm", "model"],
                        panel::toggle(self.ai_enabled, Self::set_ai_enabled, cx),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::PLAY,
                rox_i18n::t!("settings-application-section-startup"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-application-check-updates",
                        &["release", "version", "upgrade"],
                        panel::toggle(self.check_updates, Self::set_check_updates, cx),
                    )
                    .when(self.check_updates, |rows| {
                        rows.keyed(
                            "settings-application-prerelease-updates",
                            &[
                                "release",
                                "candidate",
                                "rc",
                                "prerelease",
                                "beta",
                                "preview",
                            ],
                            panel::toggle(
                                self.prerelease_updates,
                                Self::set_prerelease_updates,
                                cx,
                            ),
                        )
                        .when(updater::can_update(), |rows| {
                            rows.keyed(
                                "settings-application-download-updates",
                                &["release", "download", "auto", "update"],
                                panel::toggle(
                                    self.download_updates,
                                    Self::set_download_updates,
                                    cx,
                                ),
                            )
                        })
                    })
                },
            ))
            .section(Section::new(
                q,
                icons::DOWNLOAD,
                rox_i18n::t!("settings-application-section-catalog"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-application-catalog-address",
                        &[
                            "catalog",
                            "catalogue",
                            "address",
                            "origin",
                            "host",
                            "server",
                        ],
                        self.catalog_address_field(),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::LAYOUT_DASHBOARD,
                rox_i18n::t!("settings-application-section-layout"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-application-lock-panel-resize",
                        &["resize", "lock", "design", "drag", "seam"],
                        panel::toggle(settings::resize_lock(), Self::set_resize_lock, cx),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::APP_WINDOW,
                rox_i18n::t!("settings-application-section-window"),
                None,
                |rows| {
                    rows.when(tray::supported(), |rows| {
                        rows.keyed(
                            "settings-application-remain-in-tray",
                            &["quit", "minimize", "background"],
                            panel::toggle(settings::quit_to_tray(), Self::set_quit_to_tray, cx),
                        )
                        .when(tray_missing, |rows| {
                            rows.custom(&["tray", "icon", "quit"], || {
                                div()
                                    .text_xs()
                                    .text_color(palette::tone_warn())
                                    .child(rox_i18n::t!(
                                        "settings-application-remain-in-tray-unavailable"
                                    ))
                                    .into_any_element()
                            })
                        })
                    })
                    .when(notifications::supported(), |rows| {
                        let key = "settings-application-track-notifications";
                        let keywords = [
                            "notification",
                            "notify",
                            "popup",
                            "now playing",
                            "track change",
                        ];
                        let toggle = panel::toggle(
                            settings::track_notifications(),
                            Self::set_track_notifications,
                            cx,
                        );

                        match notifications::blocked() {
                            true => rows.row_dyn(
                                &keywords,
                                rox_i18n::t!(key),
                                Some(rox_i18n::t!(
                                    "settings-application-track-notifications-blocked"
                                )),
                                toggle,
                            ),
                            false => rows.keyed(key, &keywords, toggle),
                        }
                    })
                    .when_some(mini_pin, |rows, pinned| {
                        rows.keyed(
                            "settings-application-mini-on-top",
                            &["pin", "always on top", "above", "float", "mini"],
                            panel::toggle(pinned, Self::set_mini_pinned, cx),
                        )
                    })
                },
            ))
            .section(Section::new(
                q,
                icons::DATABASE,
                rox_i18n::t!("settings-application-section-data"),
                None,
                |rows| {
                    rows.custom(&["portable mode", "usb", "folder", "executable"], || {
                        portable_row.into_any_element()
                    })
                },
            ))
            .section(Section::new(
                q,
                icons::LINK,
                rox_i18n::t!("settings-application-section-control-socket"),
                None,
                |rows| {
                    rows.custom(&["socket", "ipc", "control", "roxctl", "mcp"], || {
                        let path = rox_ipc::socket_path(&settings::data_dir());
                        let text = path.display().to_string();
                        let copy = text.clone();
                        div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_XS)
                            .child(panel::setting_row(
                                rox_i18n::t!("settings-application-socket-path"),
                                Some(rox_i18n::t!("settings-application-socket-path.description")),
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(tokens::SPACE_SM)
                                    .child(small_button(
                                        rox_i18n::t!("settings-common-copy"),
                                        icons::COPY,
                                        false,
                                        move |_, window, cx| {
                                            rox_panel_api::toast::copy(copy.clone(), window, cx);
                                        },
                                    ))
                                    .when(!cfg!(windows), |d| {
                                        d.child(small_button(
                                            rox_i18n::t!("settings-common-reveal"),
                                            icons::FOLDER,
                                            false,
                                            move |_, _, cx| {
                                                rox_core::desktop::reveal_path(
                                                    cx,
                                                    "settings application: reveal control socket",
                                                    &path,
                                                );
                                            },
                                        ))
                                    })
                                    .into_any_element(),
                            ))
                            .child(readout(text))
                            .into_any_element()
                    })
                },
            ))
            .when(rox_core::install::appimage().is_some(), |page| {
                page.section(Section::new(
                    q,
                    icons::APP_WINDOW,
                    rox_i18n::t!("settings-application-section-desktop"),
                    None,
                    |rows| {
                        rows.keyed(
                            "settings-application-menu-entry",
                            &[
                                "appimage",
                                "menu",
                                "launcher",
                                "desktop",
                                "integration",
                                "open with",
                            ],
                            panel::toggle(
                                matches!(
                                    crate::startup::desktop_integration::status(),
                                    crate::startup::desktop_integration::Status::Integrated { .. }
                                ),
                                Self::set_menu_entry,
                                cx,
                            ),
                        )
                    },
                ))
            })
    }

    fn set_menu_entry(&mut self, on: bool, cx: &mut Context<Self>) {
        use crate::startup::desktop_integration;

        let outcome = if on {
            desktop_integration::install()
        } else {
            desktop_integration::remove()
        };
        if let Err(reason) = outcome {
            log::warn!("desktop entry: {reason}");
        }

        if !on {
            Settings::update(|s| s.session.appimage_menu_declined = true);
        }
        cx.notify();
    }

    fn set_check_updates(&mut self, on: bool, cx: &mut Context<Self>) {
        self.check_updates = on;
        Settings::update(move |s| s.check_updates = on);
        cx.notify();
    }

    fn set_prerelease_updates(&mut self, on: bool, cx: &mut Context<Self>) {
        self.prerelease_updates = on;
        Settings::update(move |s| s.prerelease_updates = on);
        updates::refresh_available(&Settings::load());
        cx.refresh_windows();
        cx.notify();
    }

    fn set_download_updates(&mut self, on: bool, cx: &mut Context<Self>) {
        self.download_updates = on;
        Settings::update(move |s| s.download_updates = on);
        cx.notify();
    }

    fn set_ai_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.ai_enabled = on;
        Settings::update(move |s| s.ai_enabled = on);

        if !on && matches!(self.page, Page::Mcp | Page::MlModels) {
            self.page = Page::Application;
        }
        cx.notify();
    }
}

fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}
