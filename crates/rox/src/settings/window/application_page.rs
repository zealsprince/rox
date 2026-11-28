//! The Application settings page: the AI and plugin gates, launch and
//! updates, layout, window residency and the mini pin, the data folder and the
//! control socket.

use rox_net::sources::catalog::Origin;

use super::*;

/// The Catalog's address field (ADR 36, amended). The one place the
/// address is set: an edit is checked as it's typed and saved when it ends,
/// and only an address [`Origin::user`] reads, or an empty one for rox's
/// own, is ever saved.
pub(super) struct CatalogAddress {
    pub(super) input: Entity<InputState>,
    /// The text as typed doesn't read as an address.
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

/// Empty is rox's own catalog.
fn address_reads(text: &str) -> bool {
    text.trim().is_empty() || Origin::user(text).is_ok()
}

impl SettingsWindow {
    /// Saves an address that reads, normalized, and moves the catalog to it.
    /// Nothing installed is touched: the record keeps where each came from.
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
                // Wider than the field, so the example address in it stays
                // on one line.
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

    /// Reads the static, so it matches the Window menu toggle.
    fn set_quit_to_tray(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_quit_to_tray(on, cx);
        Settings::update(move |s| s.quit_to_tray = on);
        tray::sync(cx);
        cx.notify();
    }

    fn set_mini_pinned(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(mini) = self.mini_layout.clone() else {
            return;
        };
        crate::workspace::set_mini_pinned(mini, on, cx);
        cx.notify();
    }

    /// On creates rox-data beside the executable, seeded from the current data
    /// folder when new, and drops the marker launch checks for. Off removes the
    /// marker and leaves rox-data alone. The running app stays on the folder it
    /// started with.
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
            // An earlier portable stint's rox-data is reused, not overwritten.
            let _ = std::fs::write(&marker, b"");
            self.portable = marker.exists();
            cx.notify();
            return;
        }
        // Drop the marker only after the copy finishes, so a restart mid-copy
        // never boots on a half folder. The copy is best-effort over live
        // databases.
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
        // Needs a mini layout to pin and a platform that can keep a window
        // above the rest.
        let mini_pin = self
            .mini_layout
            .as_deref()
            .filter(|_| placement::available(cx))
            .map(settings::layout_pinned);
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
        // Keys on the marker not matching this run, so the note survives window
        // reopens until a launch applies it.
        if self.portable != settings::portable() && !self.portable_busy {
            portable_row = portable_row.child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-application-portable-restart-note")),
            );
        }
        PageBody::new()
            // At the head of the page: it gates two whole pages.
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
                        // Only where the install can replace itself.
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
                    // Only where something can bring a window back: a resident
                    // process with no way in is worse than quitting.
                    rows.when(tray::supported(), |rows| {
                        rows.keyed(
                            "settings-application-remain-in-tray",
                            &["quit", "minimize", "background"],
                            panel::toggle(settings::quit_to_tray(), Self::set_quit_to_tray, cx),
                        )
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
            // Here rather than on the MCP page: rox-mcp is just one caller of
            // the socket.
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
                            // On its own line: runtime dirs run long, and a truncated
                            // path is wrong.
                            .child(readout(text))
                            .into_any_element()
                    })
                },
            ))
            // AppImage only: every other channel registers its own desktop
            // entry.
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

    /// Turning it off counts as declining, so the welcome window stops offering
    /// it.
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

    /// Recompute the menubar chip now, so a cached candidate shows or hides at
    /// once.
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
        // Leave a page the toggle just hid.
        if !on && matches!(self.page, Page::Mcp | Page::MlModels) {
            self.page = Page::Application;
        }
        cx.notify();
    }
}

/// Stops on the first error, so a half copy reports as one.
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
