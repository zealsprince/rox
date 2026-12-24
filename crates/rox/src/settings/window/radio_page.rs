use rox_library::rusqlite;
use rox_panel_api::library_wait;
use rox_services::library_io;

use super::*;

impl SettingsWindow {
    pub(super) fn radio_page(&self, q: &Query, cx: &mut Context<Self>) -> PageBody {
        PageBody::new()
            .section(self.stations_section(q, cx))
            .section(self.capture_section(q, cx))
    }

    fn stations_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let controls = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(small_button(
                rox_i18n::t!("settings-sources-stations-find"),
                icons::SEARCH,
                false,
                cx.listener(|this, _, _, cx| {
                    rox_panel_api::openers::station_directory(this.state.clone(), cx);
                }),
            ))
            .child(small_button(
                rox_i18n::t!("settings-sources-stations-import"),
                icons::DOWNLOAD,
                false,
                cx.listener(|this, _, window, cx| this.import_stations(window, cx)),
            ))
            .into_any_element();

        let mut table = div().flex().flex_col();
        if !self.stations_read.landed() {
            table = table.child(library_wait::wait(&self.library_wait));
        } else if self.stations.is_empty() {
            table = table.child(
                div()
                    .py(tokens::SPACE_XS)
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-sources-stations-none")),
            );
        }
        for station in &self.stations {
            table = table.child(self.station_row(station, cx));
        }

        let table = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-sources-stations-intro")),
            )
            .child(table)
            .child(self.station_add_row(cx))
            .when_some(self.station_notice.clone(), |d, notice| {
                let line = div().text_xs();
                d.child(match self.station_probing {
                    true => line
                        .text_color(palette::text_muted())
                        .child(rox_panel_api::spin::working(notice)),
                    false => line.text_color(palette::tone_warn()).child(notice),
                })
            });

        Section::new(
            q,
            icons::RADIO,
            rox_i18n::t!("settings-sources-section-stations"),
            Some(controls),
            |rows| {
                rows.custom(
                    &[
                        "radio",
                        "station",
                        "stream",
                        "url",
                        "pls",
                        "m3u",
                        "shoutcast",
                    ],
                    || table.into_any_element(),
                )
            },
        )
    }

    fn station_row(&self, station: &Station, cx: &mut Context<Self>) -> Stateful<Div> {
        let url: SharedString = station.url.clone().into();
        let name = station.name.trim();
        let title: SharedString = if name.is_empty() {
            url.clone()
        } else {
            name.to_string().into()
        };
        let remove = action_cell(icon_button(icons::CLOSE, false, {
            let url = station.url.clone();
            let name = title.to_string();
            cx.listener(move |this, _, _, cx| {
                this.pending = Some(Pending::RemoveStation {
                    url: url.clone(),
                    name: name.clone(),
                });
                cx.notify();
            })
        }));

        div()
            .id(ElementId::Name(url.clone()))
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
                    .child(div().truncate().child(title))
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(url),
                    ),
            )
            .child(remove)
    }

    fn station_add_row(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.station_url)),
            )
            .child(div().w(px(180.)).child(Input::new(&self.station_name)))
            .child(small_button(
                rox_i18n::t!("settings-common-add"),
                icons::PLUS,
                self.station_probing,
                cx.listener(|this, _, window, cx| this.add_station(window, cx)),
            ))
    }

    pub(super) fn read_stations_if_shown(&mut self, cx: &mut Context<Self>) {
        if !self.shows(Page::Radio, cx) || !self.stations_owed {
            return;
        }

        // Refused while the library opens, and its landing owes the read again.
        self.stations_owed = false;
        let library = self.library.clone();
        self.stations_read.read(
            &library,
            "settings radio",
            cx,
            |this| &mut this.stations_read,
            stations::all,
            |this, rows, _| this.stations = rows,
        );
    }

    /// The list follows from the reload after it. Writes queue on the library's one writer, so two
    /// quick ones land in the order they were asked for.
    fn write_stations(
        &mut self,
        found: Vec<Station>,
        cx: &mut Context<Self>,
    ) -> Task<rusqlite::Result<()>> {
        let count = found.len();
        library_io::write_reported(
            &self.library,
            cx,
            move |library, e, cx| library.station_save_failed(count, e, cx),
            move |conn| stations::put(conn, &found).map(|()| ((), true)),
        )
    }

    pub(super) fn add_station(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.station_url.read(cx).value().trim().to_string();
        if url.is_empty() || self.station_probing {
            return;
        }

        if let Some(refusal) = stations::refusal(&url) {
            self.station_notice = Some(match refusal {
                Refusal::Scheme => rox_i18n::t!("stations-not-a-stream"),
                Refusal::Hls => rox_i18n::t!("stations-is-hls"),
                Refusal::Playlist => rox_i18n::t!("stations-is-a-playlist"),
            });
            cx.notify();
            return;
        }

        self.station_probing = true;
        self.station_notice = Some(rox_i18n::t!("stations-checking"));

        let name = self.station_name.read(cx).value().trim().to_string();
        let ask = cx.background_executor().spawn({
            let url = url.clone();
            async move { rox_net::sources::stream_probe::probe(&url) }
        });

        cx.spawn_in(window, async move |this, cx| {
            let answer = ask.await;

            this.update_in(cx, |this, window, cx| {
                this.finish_add_station(url, name, answer, window, cx);
            })
            .ok();
        })
        .detach();

        cx.notify();
    }

    fn finish_add_station(
        &mut self,
        url: String,
        name: String,
        answer: Probe,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Probe::Document { content_type } = answer {
            self.station_probing = false;
            self.station_notice = Some(rox_i18n::t!("stations-not-audio", kind = content_type));
            cx.notify();
            return;
        }

        let notice = match answer {
            Probe::Unknown { reason } => {
                Some(rox_i18n::t!("stations-added-unchecked", reason = reason))
            }

            _ => None,
        };
        let station = Station {
            url,
            name,
            genre: String::new(),
        };
        let wrote = self.write_stations(vec![station], cx);

        // Still probing until the write lands, so a second Add can't slip in meanwhile. A closed
        // window lets the write finish and skips this, and a failed write keeps the fields.
        cx.spawn_in(window, async move |this, cx| {
            let wrote = wrote.await;

            this.update_in(cx, |this, window, cx| {
                this.station_probing = false;
                if wrote.is_ok() {
                    this.station_notice = notice;
                    this.station_url
                        .update(cx, |input, cx| input.set_value("", window, cx));
                    this.station_name
                        .update(cx, |input, cx| input.set_value("", window, cx));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn import_stations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "settings radio: import stations",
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
            let Ok(text) = std::fs::read_to_string(&path) else {
                return;
            };

            let found = stations::import(&text);
            let wrote = this.update(cx, |this, cx| {
                if found.is_empty() {
                    this.station_notice = Some(rox_i18n::t!("stations-import-empty"));
                    cx.notify();
                    return None;
                }

                Some(this.write_stations(found, cx))
            });
            let Ok(Some(wrote)) = wrote else {
                return;
            };

            if wrote.await.is_ok() {
                this.update(cx, |this, cx| {
                    this.station_notice = None;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub(super) fn remove_station(&mut self, url: &str, cx: &mut Context<Self>) {
        let url = url.to_string();
        library_io::write_reported(
            &self.library,
            cx,
            |library, e, cx| library.station_remove_failed(1, e, cx),
            move |conn| stations::remove(conn, &url).map(|()| ((), true)),
        )
        .detach();
    }

    fn capture_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        Section::new(
            q,
            icons::DOWNLOAD,
            rox_i18n::t!("settings-playback-section-capture"),
            None,
            |rows| {
                let buffer = self.playback.read(cx).live_buffer_secs();
                let enabled = rox_playback::icy::capturing();

                rows.keyed(
                    "settings-playback-capture-enable",
                    &[
                        "capture", "record", "save", "rip", "radio", "station", "stream",
                    ],
                    panel::toggle(enabled, Self::set_capture_enabled, cx),
                )
                .when(enabled, |rows| {
                    rows.custom(&["capture", "boundary", "title", "buffer"], || {
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(rox_i18n::t!("settings-playback-capture-caveat"))
                            .into_any_element()
                    })
                })
                .when(
                    enabled && buffer < settings::DEFAULT_LIVE_BUFFER_SECS,
                    |rows| {
                        let note = rox_i18n::t!(
                            "settings-playback-capture-buffer-note",
                            buffer = settings_ui::fmt_duration_secs(buffer as f32),
                            default = settings_ui::fmt_duration_secs(
                                settings::DEFAULT_LIVE_BUFFER_SECS as f32
                            ),
                        );
                        rows.described(
                            rox_i18n::t!("settings-playback-capture-buffer-title").as_ref(),
                            &note.clone(),
                            &["capture", "buffer", "short", "length"],
                            || {
                                panel::banner(
                                    panel::Tone::Warn,
                                    rox_i18n::t!("settings-playback-capture-buffer-title"),
                                    vec![note],
                                )
                                .into_any_element()
                            },
                        )
                    },
                )
                .when(enabled, |rows| {
                    let folder = self.capture_folder.clone();

                    let library = self.library.read(cx);
                    let roots = library.roots();
                    let busy = library.busy().is_some();
                    let in_library = roots.iter().any(|root| folder.starts_with(root));
                    let holder = roots
                        .iter()
                        .find(|root| **root != folder && folder.starts_with(root))
                        .map(|root| root.display().to_string());
                    let held = holder.is_some();
                    let library_keywords = ["capture", "library", "source", "folder", "add"];

                    let notes = vec![
                        rox_i18n::t!("settings-playback-capture-pattern-station"),
                        rox_i18n::t!("settings-playback-capture-pattern-source"),
                        rox_i18n::t!("settings-playback-capture-pattern-date"),
                    ];
                    let sample =
                        capture::Sample::playing(self.playback.read(cx)).unwrap_or_default();
                    let preview =
                        capture::preview(self.capture_pattern.read(cx).value().trim(), &sample);
                    let pattern_input = self.capture_pattern.clone();
                    let album_input = self.capture_album.clone();

                    rows.row_dyn(
                        &[
                            "capture",
                            "folder",
                            "where",
                            "destination",
                            "save",
                            "reveal",
                        ],
                        rox_i18n::t!("settings-playback-capture-folder"),
                        Some(self.capture_folder.display().to_string().into()),
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(small_button(
                                rox_i18n::t!("settings-playback-capture-choose"),
                                icons::FOLDER,
                                false,
                                cx.listener(|this, _, window, cx| {
                                    this.pick_capture_folder(window, cx)
                                }),
                            ))
                            .child(small_button(
                                rox_i18n::t!("settings-common-reveal"),
                                icons::FOLDER,
                                false,
                                move |_, _, cx| {
                                    if let Err(e) = std::fs::create_dir_all(&folder) {
                                        log::warn!("capture: creating the folder failed: {e}");
                                        return;
                                    }
                                    rox_core::desktop::reveal_path(
                                        cx,
                                        "settings radio: reveal capture folder",
                                        &folder,
                                    );
                                },
                            )),
                    )
                    .when_some(holder, |rows, holder| {
                        rows.row_dyn(
                            &library_keywords,
                            rox_i18n::t!("settings-playback-capture-library"),
                            Some(rox_i18n::t!(
                                "settings-playback-capture-library-held",
                                source = holder
                            )),
                            panel::toggle_locked(true),
                        )
                    })
                    .when(!held, |rows| {
                        let control = if busy {
                            panel::toggle_locked(in_library).into_any_element()
                        } else {
                            panel::toggle(in_library, Self::set_capture_in_library, cx)
                                .into_any_element()
                        };
                        rows.keyed(
                            "settings-playback-capture-library",
                            &library_keywords,
                            control,
                        )
                    })
                    .described(
                        rox_i18n::t!("settings-playback-capture-pattern").as_ref(),
                        rox_i18n::t!("settings-playback-capture-pattern.description").as_ref(),
                        &[
                            "capture",
                            "pattern",
                            "name",
                            "naming",
                            "folder",
                            "structure",
                        ],
                        move || {
                            let note = match preview {
                                Ok(name) => PatternNote::Preview(rox_i18n::t!(
                                    "settings-playback-capture-pattern-preview",
                                    name = name
                                )),

                                Err(e) => PatternNote::Wrong(e.into()),
                            };

                            panel::setting_block(
                                rox_i18n::t!("settings-playback-capture-pattern"),
                                Some(rox_i18n::t!(
                                    "settings-playback-capture-pattern.description"
                                )),
                                None,
                                panel::pattern_input(
                                    "capture-pattern",
                                    &pattern_input,
                                    rox_core::pattern::PLACEHOLDERS,
                                    notes,
                                    Some(note),
                                )
                                .flex_1()
                                .min_w_0(),
                            )
                            .into_any_element()
                        },
                    )
                    .described(
                        rox_i18n::t!("settings-playback-capture-album").as_ref(),
                        rox_i18n::t!("settings-playback-capture-album.description").as_ref(),
                        &["capture", "album", "tag", "station", "singles", "radio"],
                        move || {
                            panel::setting_block(
                                rox_i18n::t!("settings-playback-capture-album"),
                                Some(rox_i18n::t!("settings-playback-capture-album.description")),
                                None,
                                Input::new(&album_input).small(),
                            )
                            .into_any_element()
                        },
                    )
                })
            },
        )
    }

    fn set_capture_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        Settings::update(move |s| s.capture.enabled = on);
        rox_services::capture::apply();
        cx.notify();
    }

    fn set_capture_in_library(&mut self, on: bool, cx: &mut Context<Self>) {
        let folder = self.capture_folder.clone();
        self.library.update(cx, |library, cx| {
            if !on {
                library.remove_root(&folder, cx);
                return;
            }

            if let Err(e) = std::fs::create_dir_all(&folder) {
                log::warn!("capture: creating the folder failed: {e}");
            }
            library.add_root(folder, cx);
        });
        cx.notify();
    }

    fn pick_capture_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "settings radio: pick capture folder",
            PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: None,
            },
        );

        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = rx.await else {
                return;
            };
            let Some(folder) = paths.pop() else {
                return;
            };

            this.update(cx, |this, cx| {
                this.capture_folder = folder.clone();
                Settings::update(move |s| s.capture.folder = folder.clone());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
