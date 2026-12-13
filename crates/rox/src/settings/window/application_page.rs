use gpui::Focusable as _;
use rox_net::sources::addons::Origin;

use super::*;
use crate::integrations::notifications;

pub(super) struct AddonsAddress {
    pub(super) input: Entity<InputState>,
    refused: bool,
    /// Typed into since the last commit. Only then does a commit write, so closing the window
    /// can't put the field's old text back over a hand edit to the file.
    touched: bool,
    _change: Subscription,
}

impl AddonsAddress {
    pub(super) fn new(
        value: &str,
        window: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) -> AddonsAddress {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(crate::addons::ORIGIN)
                .default_value(value.to_string())
        });

        let _change = cx.subscribe_in(
            &input,
            window,
            |this: &mut SettingsWindow, input, event: &InputEvent, _, cx| match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    let address = &mut this.addons_address;
                    address.refused = !address_reads(&text);
                    address.touched |= text.trim() != Settings::load().addons_origin;
                    cx.notify();
                }

                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    this.commit_addons_address(cx);
                    this.field_left(cx);
                }

                _ => {}
            },
        );

        AddonsAddress {
            input,
            refused: !address_reads(value),
            touched: false,
            _change,
        }
    }

    /// Untouched and unfocused, the field takes the file's address.
    pub(super) fn follow_file(&self, saved: &Settings, window: &mut Window, cx: &mut App) {
        let state = self.input.read(cx);
        let focused = state.focus_handle(cx).is_focused(window);
        if self.touched || focused || state.value().trim() == saved.addons_origin {
            return;
        }

        let value = saved.addons_origin.clone();
        self.input
            .update(cx, |input, cx| input.set_value(value, window, cx));
    }
}

fn address_reads(text: &str) -> bool {
    text.trim().is_empty() || Origin::user(text).is_ok()
}

impl SettingsWindow {
    pub(super) fn commit_addons_address(&mut self, cx: &mut App) {
        let text = self
            .addons_address
            .input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if !self.addons_address.touched || !address_reads(&text) {
            return;
        }
        self.addons_address.touched = false;

        let saved = match text.is_empty() {
            true => String::new(),
            false => Origin::user(&text)
                .map(|origin| origin.as_str().to_string())
                .unwrap_or_default(),
        };
        if Settings::load().addons_origin == saved {
            return;
        }

        crate::addons::readdress(&saved, cx);
        Settings::update(move |s| s.addons_origin = saved);
    }

    fn addons_address_field(&self) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_end()
            .gap(tokens::SPACE_XS)
            .child(Input::new(&self.addons_address.input).w(px(280.)))
            .when(self.addons_address.refused, |d| {
                d.child(
                    div()
                        .max_w(px(440.))
                        .text_xs()
                        .text_color(palette::tone_bad())
                        .child(rox_i18n::t!("settings-application-addons-address-refused")),
                )
            })
            .into_any_element()
    }

    fn set_track_notifications(&mut self, on: bool, cx: &mut Context<Self>) {
        declared::TRACK_NOTIFICATIONS.set(on, cx);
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
                        "settings-playback-restore-last-session",
                        &["resume", "reopen", "track", "queue"],
                        panel::toggle(self.restore_last_track, Self::set_restore_last_track, cx),
                    )
                    .keyed(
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
                rox_i18n::t!("settings-application-section-addons"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-application-addons-address",
                        &["addons", "add-ons", "address", "origin", "host", "server"],
                        self.addons_address_field(),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::LAYOUT_DASHBOARD,
                rox_i18n::t!("settings-application-section-layout"),
                None,
                |rows| rows.toggle(&declared::RESIZE_LOCK, cx),
            ))
            .section(Section::new(
                q,
                icons::APP_WINDOW,
                rox_i18n::t!("settings-application-section-window"),
                None,
                |rows| {
                    rows.when(tray::supported(), |rows| {
                        rows.toggle(&declared::QUIT_TO_TRAY, cx)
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
            .section(self.conversion_section(q, cx))
            .section(Section::new(
                q,
                icons::LINK,
                rox_i18n::t!("settings-application-section-control-socket"),
                None,
                |rows| {
                    rows.custom(&["socket", "ipc", "control", "roxctl", "mcp"], || {
                        let path = crate::integrations::ipc::listening_at();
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

    fn set_restore_last_track(&mut self, on: bool, cx: &mut Context<Self>) {
        self.restore_last_track = on;
        Settings::update(move |s| s.restore_last_track = on);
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

    fn conversion_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        Section::new(
            q,
            icons::AUDIO_LINES,
            rox_i18n::t!("settings-integrations-section-conversion"),
            None,
            |rows| {
                let flatpak = rox_core::install::kind() == rox_core::install::Kind::Flatpak;
                rows.keyed(
                    plugins_page::PROGRAM_FOLDERS_KEY,
                    plugins_page::PROGRAM_FOLDERS_KEYWORDS,
                    plugins_page::ProgramFolders::field(&self.program_folders.convert),
                )
                .keyed(
                    "settings-integrations-ffmpeg-binary",
                    &["ffmpeg", "convert", "encoder", "binary", "test"],
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_SM)
                        .child(Input::new(&self.ffmpeg_path).w(px(240.)))
                        .child(small_button(
                            rox_i18n::t!("settings-integrations-ffmpeg-test"),
                            icons::FLASK,
                            false,
                            cx.listener(|this, _, _, cx| this.test_ffmpeg(cx)),
                        )),
                )
                .when_some(self.ffmpeg_test.as_ref(), |rows, answer| {
                    rows.custom(&["ffmpeg", "convert", "test", "version"], || {
                        match answer {
                            Ok(version) => panel::banner(
                                panel::Tone::Good,
                                version.clone(),
                                vec![rox_i18n::t!("settings-integrations-ffmpeg-ok-note")],
                            ),
                            Err(reason) => panel::banner(
                                panel::Tone::Bad,
                                rox_i18n::t!("settings-integrations-ffmpeg-fail-title"),
                                vec![
                                    reason.clone().into(),
                                    rox_i18n::t!("settings-integrations-ffmpeg-fail-note"),
                                ],
                            ),
                        }
                        .into_any_element()
                    })
                })
                .when(
                    !convert::available() && self.ffmpeg_test.is_none(),
                    |rows| {
                        // In a Flatpak the host's binary can't run; `convert::binary()`
                        // checks the data folder.
                        let note = if flatpak {
                            rox_i18n::t!("settings-integrations-ffmpeg-missing-note-flatpak")
                        } else {
                            rox_i18n::t!("settings-integrations-ffmpeg-missing-note")
                        };
                        rows.custom(&["ffmpeg", "convert", "missing"], || {
                            panel::banner(
                                panel::Tone::Warn,
                                rox_i18n::t!("settings-integrations-ffmpeg-missing-title"),
                                vec![note],
                            )
                            .into_any_element()
                        })
                    },
                )
                .when(flatpak, |rows| {
                    rows.custom(
                        &["ffmpeg", "convert", "flatpak", "data", "folder", "reveal"],
                        || {
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .child(small_button(
                                    rox_i18n::t!("settings-integrations-ffmpeg-reveal"),
                                    icons::FOLDER,
                                    false,
                                    move |_, _, cx| {
                                        rox_core::desktop::reveal_path(
                                            cx,
                                            "settings integrations: reveal data folder",
                                            &settings::data_dir(),
                                        );
                                    },
                                ))
                                .into_any_element()
                        },
                    )
                })
            },
        )
    }

    fn test_ffmpeg(&mut self, cx: &mut Context<Self>) {
        self.commit_typed(cx);
        cx.spawn(async move |this, cx| {
            let answer = cx
                .background_executor()
                .spawn(async { convert::test() })
                .await;
            this.update(cx, |this, cx| {
                this.ffmpeg_test = Some(answer);
                cx.notify();
            })
            .ok();
        })
        .detach();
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
