use rox_core::settings::ShowIn;
use rox_net::sources::addons::Origin;
use rox_services::ffmpeg;

use super::*;
use crate::quick_play;

const ADDONS_KEYWORDS: &[&str] = &[
    "addons", "add-ons", "address", "origin", "host", "server", "listing",
];

pub(super) struct AddonsListings {
    input: Entity<InputState>,
    listings: Vec<String>,
    refused: bool,
    _change: Subscription,
}

impl AddonsListings {
    pub(super) fn new(
        listings: &[String],
        window: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) -> AddonsListings {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder("https://addons.example.org"));

        let _change = cx.subscribe_in(
            &input,
            window,
            |this: &mut SettingsWindow, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    this.addons_listings.refused = !address_reads(&text);
                    cx.notify();
                }

                InputEvent::PressEnter { .. } => this.add_addons_listing(window, cx),

                _ => {}
            },
        );

        AddonsListings {
            input,
            listings: listings.to_vec(),
            refused: false,
            _change,
        }
    }

    pub(super) fn follow_file(&mut self, saved: &Settings) {
        if self.listings != saved.addons_listings {
            self.listings = saved.addons_listings.clone();
        }
    }
}

/// Empty isn't refused: there's nothing to add yet.
fn address_reads(text: &str) -> bool {
    text.trim().is_empty() || Origin::user(text).is_ok()
}

impl SettingsWindow {
    fn add_addons_listing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self
            .addons_listings
            .input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if text.is_empty() {
            return;
        }

        let Ok(origin) = Origin::user(&text) else {
            self.addons_listings.refused = true;
            cx.notify();
            return;
        };

        let address = origin.as_str().to_string();
        let listed =
            self.addons_listings.listings.iter().any(|kept| {
                crate::addons::plain_address(kept).as_deref() == Some(address.as_str())
            });
        if !listed {
            self.addons_listings.listings.push(address);
            self.save_addons_listings(cx);
        }

        self.addons_listings.refused = false;
        self.addons_listings
            .input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn remove_addons_listing(&mut self, address: &str, cx: &mut Context<Self>) {
        self.addons_listings.listings.retain(|kept| kept != address);
        self.save_addons_listings(cx);
        cx.notify();
    }

    /// Moves Add-ons at once, as settings.json does when it's edited by hand.
    fn save_addons_listings(&self, cx: &mut App) {
        let listings = self.addons_listings.listings.clone();

        crate::addons::readdress(&listings, cx);
        Settings::update(move |s| s.addons_listings = listings);
    }

    fn addons_listing_row(&self, address: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let reads = crate::addons::plain_address(address).is_some();
        let own = (crate::addons::is_own(address))
            .then(|| rox_i18n::t!("settings-application-addons-own"));

        let remove = icon_button(icons::CLOSE, false, {
            let address = address.to_string();
            cx.listener(move |this, _, _, cx| this.remove_addons_listing(&address, cx))
        });

        div()
            .id(ElementId::Name(format!("addons-listing:{address}").into()))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .border_b_1()
            .border_color(palette::border())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .min_w_0()
                            .child(div().min_w_0().truncate().child(address.to_string()))
                            .children(own.map(|own| {
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(palette::text_muted())
                                    .child(own)
                            })),
                    )
                    .when(!reads, |d| d.child(refused_line())),
            )
            .child(action_cell(remove))
    }

    fn addons_listings_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let listings = &self.addons_listings;

        let mut table = div().flex().flex_col();
        if listings.listings.is_empty() {
            table = table.child(
                div()
                    .py(tokens::SPACE_XS)
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-application-addons-none")),
            );
        }
        for address in &listings.listings {
            table = table.child(self.addons_listing_row(address, cx));
        }

        let add = div()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_SM)
            .child(div().flex_1().min_w_0().child(Input::new(&listings.input)))
            .child(small_button(
                rox_i18n::t!("settings-common-add"),
                icons::PLUS,
                false,
                cx.listener(|this, _, window, cx| this.add_addons_listing(window, cx)),
            ));

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(table)
            .child(add)
            .when(listings.refused, |d| d.child(refused_line()))
            .into_any_element()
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
        fn portable_setting(control: impl IntoElement + 'static) -> Div {
            panel::setting_row(
                rox_i18n::t!("settings-application-portable-mode"),
                Some(rox_i18n::t!(
                    "settings-application-portable-mode.description"
                )),
                control,
            )
        }
        let setting = if !self.portable_writable {
            portable_setting(readout(
                rox_i18n::t!("settings-application-portable-not-writable").to_string(),
            ))
        } else if self.portable_busy {
            portable_setting(div().text_color(palette::text_muted()).child(
                rox_panel_api::spin::working(rox_i18n::t!("settings-application-portable-copying")),
            ))
        } else {
            portable_setting(panel::toggle(self.portable, Self::set_portable, cx))
        };
        let mut portable_row = div().flex().flex_col().gap(tokens::SPACE_XS).child(setting);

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
                self.ai_enabled.then(|| self.model_kind_picker(cx)),
                |rows| {
                    let rows = rows.keyed(
                        "settings-application-enable-ai",
                        &["ai", "mcp", "agent", "assistant", "llm", "model"],
                        panel::toggle(self.ai_enabled, Self::set_ai_enabled, cx),
                    );
                    if !self.ai_enabled {
                        return rows;
                    }
                    let rows = rows.group("settings-acoustic-analysis-heading");
                    self.model_rows(rows, q.active(), cx)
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
                    .toggle(&declared::REFRESH_SHIPPED_WORKSPACES, cx)
                    .group("settings-group-updates")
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
                    rows.block(
                        "settings-application-addons-listings",
                        ADDONS_KEYWORDS,
                        self.addons_listings_field(cx),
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
                icons::SEARCH,
                rox_i18n::t!("settings-application-section-search"),
                None,
                |rows| {
                    rows.keyed(
                        declared::SHOW_IN.label,
                        declared::SHOW_IN.search,
                        show_in_choices(cx),
                    )
                    .keyed(
                        declared::SEARCH_WHOLE.label,
                        declared::SEARCH_WHOLE.search,
                        quick_play::whole_choices(cx),
                    )
                    .keyed(
                        declared::SEARCH_TRACK.label,
                        declared::SEARCH_TRACK.search,
                        quick_play::track_choices(cx),
                    )
                    .toggle(&declared::SEARCH_KEEP_OPEN, cx)
                    .toggle(&declared::SEARCH_COVER, cx)
                    .toggle(&declared::SEARCH_SUBTITLE, cx)
                    .toggle(&declared::SEARCH_DURATION, cx)
                    .toggle(&declared::SEARCH_COMFORTABLE, cx)
                    .toggle(&declared::SEARCH_TERMS, cx)
                    .toggle(&declared::SEARCH_DIM, cx)
                },
            ))
            .section(Section::new(
                q,
                icons::DATABASE,
                rox_i18n::t!("settings-application-section-data"),
                None,
                |rows| {
                    rows.described(
                        rox_i18n::t!("settings-application-portable-mode").as_ref(),
                        rox_i18n::t!("settings-application-portable-mode.description").as_ref(),
                        &["portable mode", "usb", "folder", "executable"],
                        || portable_row.into_any_element(),
                    )
                },
            ))
            .section(self.conversion_section(q, cx))
            .section(Section::new(
                q,
                icons::LINK,
                rox_i18n::t!("settings-application-section-control-socket"),
                None,
                |rows| {
                    let rows = rows.toggle(&declared::CTL_ENABLED, cx);
                    rows.described(
                        rox_i18n::t!("settings-application-socket-path").as_ref(),
                        rox_i18n::t!("settings-application-socket-path.description").as_ref(),
                        &["socket", "ipc", "control", "roxctl", "mcp"],
                        || {
                            let path = crate::integrations::ipc::listening_at();
                            let text = path.display().to_string();
                            let copy = text.clone();
                            div()
                                .flex()
                                .flex_col()
                                .gap(tokens::SPACE_XS)
                                .child(panel::setting_row(
                                    rox_i18n::t!("settings-application-socket-path"),
                                    Some(rox_i18n::t!(
                                        "settings-application-socket-path.description"
                                    )),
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
                                                rox_panel_api::toast::copy(
                                                    copy.clone(),
                                                    window,
                                                    cx,
                                                );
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
                        },
                    )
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

        if !on && self.page == Page::Mcp {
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
                let missing = !ffmpeg::available();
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
                .when(missing && self.ffmpeg_test.is_none(), |rows| {
                    // In a Flatpak the host's binary can't run; `ffmpeg::binary()`
                    // checks the data folder.
                    let note = if flatpak {
                        rox_i18n::t!("settings-integrations-ffmpeg-missing-note-flatpak")
                    } else {
                        rox_i18n::t!("settings-integrations-ffmpeg-missing-note")
                    };
                    rows.described(
                        rox_i18n::t!("settings-integrations-ffmpeg-missing-title").as_ref(),
                        &note.clone(),
                        &["ffmpeg", "convert", "missing"],
                        || {
                            panel::banner(
                                panel::Tone::Warn,
                                rox_i18n::t!("settings-integrations-ffmpeg-missing-title"),
                                vec![note],
                            )
                            .into_any_element()
                        },
                    )
                })
                .when(missing, |rows| {
                    rows.custom(&["ffmpeg", "convert", "missing", "download"], || {
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .child(small_button(
                                rox_i18n::t!("ffmpeg-setup-open"),
                                icons::DOWNLOAD,
                                false,
                                |_, _, cx| crate::ffmpeg_setup::open(cx),
                            ))
                            .into_any_element()
                    })
                })
                .when_some(ffmpeg::download::size_on_disk(), |rows, size| {
                    rows.row_dyn(
                        &["ffmpeg", "convert", "download", "delete", "size"],
                        "FFmpeg",
                        Some(rox_i18n::t!(
                            "settings-integrations-ffmpeg-downloaded",
                            size = human_size(size)
                        )),
                        self.ffmpeg_delete(size, cx),
                    )
                })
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
                .spawn(async { ffmpeg::test() })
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

fn refused_line() -> Div {
    div()
        .max_w(px(440.))
        .text_xs()
        .text_color(palette::tone_bad())
        .child(rox_i18n::t!("settings-application-addons-address-refused"))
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

fn show_in_choices(cx: &mut Context<SettingsWindow>) -> Div {
    panel::choices_shared(
        &[
            (
                rox_i18n::t!("settings-application-show-in-adaptive"),
                ShowIn::Adaptive,
            ),
            (
                rox_i18n::t!("settings-application-show-in-search"),
                ShowIn::Search,
            ),
        ],
        declared::SHOW_IN.now(),
        |_, pick, cx| declared::SHOW_IN.set(pick, cx),
        cx,
    )
}
