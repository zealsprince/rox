use rox_panel_api::spin::Spinner;

use super::*;

/// Where launch keeps what an earlier release left, under the data folder.
const BACKUPS: &str = "backup";

#[derive(Clone, Default)]
pub(crate) struct StorageInfo {
    music: Stats,
    breakdown: Storage,
    models: Vec<rox_library::embeddings::ModelRows>,
    pub(super) listens: rox_library::listens::Tally,
    thumbs: u64,
    waveforms: u64,
    lyrics: u64,
    artists: u64,
    weights: u64,
    programs: u64,
    app_data: u64,
    backups: u64,
    logs: u64,
}

impl StorageInfo {
    /// A missing database is left alone: opening one creates it.
    fn measure(db: &Path) -> Self {
        let data = data_dir();
        let conn = db
            .exists()
            .then(|| rox_library::store::open(db).ok())
            .flatten();
        let (music, breakdown, models, listens) = match &conn {
            Some(conn) => (
                rox_library::store::stats(conn).unwrap_or_default(),
                rox_library::store::storage_breakdown(conn).unwrap_or_default(),
                rox_library::embeddings::models(conn).unwrap_or_default(),
                rox_library::listens::tally(conn).unwrap_or_default(),
            ),
            None => Default::default(),
        };
        Self {
            music,
            breakdown,
            models,
            listens,
            thumbs: db_size(&data.join("thumbs.db")),
            waveforms: dir_size(&rox_services::peaks::cache_dir()),
            lyrics: dir_size(&settings::lyrics_dir()),
            artists: dir_size(&settings::artists_dir()),
            weights: dir_size(&rox_acoustic::models::dir()),
            programs: dir_size(&rox_services::ffmpeg::download::dir()),
            app_data: file_size(&settings::look_path())
                + dir_size(&settings::workspaces_dir())
                + dir_size(&settings::shaders_dir()),
            backups: dir_size(&data.join(BACKUPS)),
            logs: rox_core::logging::log_path()
                .parent()
                .map(dir_size)
                .unwrap_or(0),
        }
    }
}

impl SettingsWindow {
    pub(super) fn refresh_storage(&mut self, cx: &mut Context<Self>) {
        if self.storage_measuring {
            self.storage_remeasure = true;
            return;
        }
        self.storage_measuring = true;
        let db = self.library.read(cx).db_path();
        cx.spawn(async move |this, cx| {
            let info = cx
                .background_executor()
                .spawn(async move { StorageInfo::measure(&db) })
                .await;
            this.update(cx, |this, cx| {
                this.storage_measuring = false;
                this.storage = Some(info);
                cx.notify();
                if std::mem::take(&mut this.storage_remeasure) {
                    this.refresh_storage(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn clear_thumbs(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = self.thumbs.read(cx).store_conn() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async move { rox_library::thumbs::clear(&conn) })
                .await;
            this.update(cx, |this, cx| this.refresh_storage(cx)).ok();
        })
        .detach();
    }

    fn clear_waveforms(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async move { rox_services::peaks::clear() })
                .await;
            this.update(cx, |this, cx| this.refresh_storage(cx)).ok();
        })
        .detach();
    }

    /// Inert during a download, which is writing to the same folder.
    pub(super) fn ffmpeg_delete(
        &self,
        size: u64,
        cx: &mut Context<Self>,
    ) -> settings_ui::SmallButton {
        small_button(
            rox_i18n::t!("settings-common-delete"),
            icons::TRASH,
            crate::ffmpeg_setup::job::progress(cx).is_some(),
            cx.listener(move |this, _, _, cx| {
                this.pending = Some(Pending::DeleteFfmpeg { size });
                cx.notify();
            }),
        )
    }

    pub(super) fn delete_ffmpeg(&mut self, cx: &mut Context<Self>) {
        // One can have started while the confirm was up.
        if crate::ffmpeg_setup::job::progress(cx).is_some() {
            return;
        }

        cx.spawn(async move |this, cx| {
            let gone = cx
                .background_executor()
                .spawn(async { rox_services::ffmpeg::download::delete() })
                .await;
            if let Err(e) = gone {
                log::error!("deleting ffmpeg: {e}");
            }

            this.update(cx, |this, cx| {
                this.ffmpeg_test = None;
                this.refresh_storage(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn clear_artists(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async move { rox_services::artists::clear() })
                .await;
            this.update(cx, |this, cx| this.refresh_storage(cx)).ok();
        })
        .detach();
    }

    pub(super) fn clear_embeddings(&mut self, model: &str, cx: &mut Context<Self>) {
        let model = model.to_owned();
        self.library
            .update(cx, |library, cx| library.clear_embeddings(&model, cx));
    }

    pub(super) fn clear_measured_bpm(&mut self, cx: &mut Context<Self>) {
        self.library
            .update(cx, |library, cx| library.clear_measured_bpm(cx));
    }

    pub(super) fn clear_listens(
        &mut self,
        what: rox_library::listens::Clear,
        cx: &mut Context<Self>,
    ) {
        self.library
            .update(cx, |library, cx| library.clear_listens(what, cx));
    }

    fn embedding_rows(
        &self,
        models: &[rox_library::embeddings::ModelRows],
        cx: &mut Context<Self>,
    ) -> Vec<(String, AnyElement)> {
        // The analysis pass opens the database by path and would write vectors back.
        let inert = self.acoustic_job.is_some() || self.library.read(cx).busy().is_some();
        models
            .iter()
            .map(|entry| {
                let id = entry.model.clone();
                let known = rox_acoustic::models::find(&id).is_some()
                    || id == rox_acoustic::MODEL
                    || self
                        .acoustic_local
                        .as_ref()
                        .is_some_and(|local| local.id == id);
                let description = if known {
                    rox_i18n::t!(
                        "settings-storage-vectors-known",
                        model = self
                            .label_for(
                                &id,
                                rox_i18n::t_static("settings-storage-model-fallback-this")
                            )
                            .to_string(),
                        dim = entry.dim.to_string()
                    )
                    .to_string()
                } else {
                    rox_i18n::t!(
                        "settings-storage-vectors-orphaned",
                        dim = entry.dim.to_string()
                    )
                    .to_string()
                };
                let control = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(readout(
                        rox_i18n::t!("settings-common-tracks-count", count = entry.rows)
                            .to_string(),
                    ))
                    .child(small_button(
                        rox_i18n::t!("settings-common-clear"),
                        icons::TRASH,
                        inert,
                        cx.listener({
                            let id = id.clone();
                            move |this, _, _, cx| {
                                this.pending = Some(Pending::ClearEmbeddings(id.clone()));
                                cx.notify();
                            }
                        }),
                    ));
                let row = rox_panel_kit::setting_row_noted(
                    SharedString::from(id.clone()),
                    Some(description.into()),
                    control,
                )
                .into_any_element();
                (id, row)
            })
            .collect()
    }

    pub(super) fn storage_page(&self, q: &Query, cx: &mut Context<Self>) -> PageBody {
        let info = self.storage.clone().unwrap_or_default();
        let store = info.breakdown;
        let measured = self.storage.is_some();
        let models = self.embedding_rows(&info.models, cx);
        let music = rox_i18n::t!(
            "settings-storage-music-summary",
            tracks = rox_i18n::t!("status-count-tracks", count = info.music.tracks).to_string(),
            albums = rox_i18n::t!("status-count-albums", count = info.music.albums).to_string(),
            size = human_size(info.music.bytes)
        )
        .to_string();

        let reclaimable = store.free >= 1_000_000 && store.free * 10 >= store.total();

        let listens = info.listens;
        let measured_tempos = self.bpm_coverage.measured;
        let tempos_counted = self.coverage_read.landed();
        let tempos_inert = measured_tempos == 0
            || self.tempo_job.is_some()
            || self.library.read(cx).busy().is_some();
        PageBody::new()
            .section(Section::new(
                q,
                icons::DATABASE,
                rox_i18n::t!("settings-storage-section-library"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-storage-music-files",
                        &["size", "disk", "space"],
                        measured_readout(measured, music),
                    )
                    .keyed(
                        "settings-storage-catalog",
                        &["database", "catalog", "index", "size", "disk"],
                        measured_readout(measured, human_size(store.catalog)),
                    )
                    .keyed(
                        "settings-storage-playlists-history",
                        &["playlists", "history", "listens", "genres", "size"],
                        measured_readout(
                            measured,
                            human_size(store.playlists + store.history + store.genres),
                        ),
                    )
                    .keyed(
                        "settings-storage-listening-history",
                        &[
                            "listens",
                            "plays",
                            "history",
                            "scrobbles",
                            "import",
                            "clear",
                        ],
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(measured_readout(
                                measured,
                                rox_i18n::t!("listens-count", count = listens.total).to_string(),
                            ))
                            .child(small_button(
                                rox_i18n::t!("settings-common-clear"),
                                icons::TRASH,
                                listens.is_empty(),
                                cx.listener(|this, _, _, cx| {
                                    this.pending = Some(Pending::ClearListens);
                                    cx.notify();
                                }),
                            )),
                    )
                    .when(reclaimable, |rows| {
                        rows.keyed(
                            "settings-storage-reclaimable",
                            &["free", "reclaim", "vacuum", "deleted", "size"],
                            readout(human_size(store.free)),
                        )
                    })
                    .keyed(
                        "settings-storage-lyrics",
                        &["size", "disk"],
                        measured_readout(measured, human_size(info.lyrics)),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::AUDIO_WAVEFORM,
                rox_i18n::t!("settings-storage-section-acoustic"),
                None,
                move |mut rows| {
                    rows = rows.keyed(
                        "settings-storage-vectors",
                        &["acoustic", "embeddings", "vectors", "similar", "size"],
                        measured_readout(measured, human_size(store.acoustic)),
                    );
                    if models.is_empty() {
                        return rows.keyed(
                            "settings-storage-models-empty",
                            &["acoustic", "analysis", "model", "describe"],
                            measured_readout(
                                measured,
                                rox_i18n::t!("settings-storage-none").to_string(),
                            ),
                        );
                    }
                    for (id, row) in models {
                        let terms = [
                            "acoustic",
                            "embeddings",
                            "vectors",
                            "clear",
                            "model",
                            id.as_str(),
                        ];
                        rows = rows.custom(&terms, || row);
                    }
                    rows
                },
            ))
            .section(Section::new(
                q,
                icons::CLOCK,
                rox_i18n::t!("settings-storage-section-tempo"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-storage-measured-tempos",
                        &["tempo", "bpm", "measured", "clear"],
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(measured_readout(
                                tempos_counted,
                                rox_i18n::t!(
                                    "settings-common-tracks-count",
                                    count = measured_tempos
                                )
                                .to_string(),
                            ))
                            .child(small_button(
                                rox_i18n::t!("settings-common-clear"),
                                icons::TRASH,
                                tempos_inert,
                                cx.listener(|this, _, _, cx| {
                                    this.pending = Some(Pending::ClearMeasuredBpm);
                                    cx.notify();
                                }),
                            )),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::LAYERS,
                rox_i18n::t!("settings-storage-section-caches"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-storage-cover-thumbnails",
                        &["cache", "clear", "artwork", "size"],
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(measured_readout(measured, human_size(info.thumbs)))
                            .child(small_button(
                                rox_i18n::t!("settings-common-clear"),
                                icons::TRASH,
                                false,
                                cx.listener(|this, _, _, cx| this.clear_thumbs(cx)),
                            )),
                    )
                    .keyed(
                        "settings-storage-waveforms",
                        &["cache", "clear", "peaks", "size"],
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(measured_readout(measured, human_size(info.waveforms)))
                            .child(small_button(
                                rox_i18n::t!("settings-common-clear"),
                                icons::TRASH,
                                false,
                                cx.listener(|this, _, _, cx| this.clear_waveforms(cx)),
                            )),
                    )
                    .keyed(
                        "settings-storage-artist-images",
                        &[
                            "cache",
                            "clear",
                            "artist",
                            "images",
                            "portrait",
                            "biography",
                            "size",
                        ],
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(measured_readout(measured, human_size(info.artists)))
                            .child(small_button(
                                rox_i18n::t!("settings-common-clear"),
                                icons::TRASH,
                                false,
                                cx.listener(|this, _, _, cx| this.clear_artists(cx)),
                            )),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::FOLDER,
                rox_i18n::t!("settings-storage-section-app-data"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-storage-model-weights",
                        &["model", "weights", "download", "ml", "size"],
                        measured_readout(measured, human_size(info.weights)),
                    )
                    .keyed(
                        "settings-storage-ffmpeg",
                        &["ffmpeg", "download", "delete", "convert", "video", "size"],
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(measured_readout(measured, human_size(info.programs)))
                            .when(info.programs > 0, |d| {
                                d.child(self.ffmpeg_delete(info.programs, cx))
                            }),
                    )
                    .keyed(
                        "settings-storage-looks-layouts",
                        &["workspace", "layout", "shader", "icons", "look", "size"],
                        measured_readout(measured, human_size(info.app_data)),
                    )
                    .keyed(
                        "settings-storage-backups",
                        &["backup", "copy", "update", "restore", "reveal", "size"],
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(measured_readout(measured, human_size(info.backups)))
                            .when(info.backups > 0, |d| {
                                d.child(small_button(
                                    rox_i18n::t!("settings-common-reveal"),
                                    icons::FOLDER,
                                    false,
                                    cx.listener(|_, _, _, cx| {
                                        rox_core::desktop::reveal_path(
                                            cx,
                                            "settings storage: reveal backups",
                                            &data_dir().join(BACKUPS),
                                        );
                                    }),
                                ))
                            }),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::FILE_TEXT,
                rox_i18n::t!("settings-storage-section-diagnostics"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-storage-logs",
                        &["debug", "reveal", "diagnostics"],
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(measured_readout(measured, human_size(info.logs)))
                            .child(small_button(
                                rox_i18n::t!("settings-common-reveal"),
                                icons::FILE_TEXT,
                                false,
                                cx.listener(|_, _, _, cx| {
                                    rox_core::desktop::reveal_path(
                                        cx,
                                        "settings storage: reveal log",
                                        &rox_core::logging::log_path(),
                                    );
                                }),
                            )),
                    )
                },
            ))
    }
}

/// A value still being measured holds its place with a spinner, so its row doesn't move when it
/// lands.
fn measured_readout(measured: bool, value: String) -> AnyElement {
    if !measured {
        return Spinner::new()
            .xsmall()
            .color(palette::accent().into())
            .into_any_element();
    }

    readout(value).into_any_element()
}

fn db_size(db: &Path) -> u64 {
    ["", "-wal", "-shm"]
        .iter()
        .map(|suffix| {
            let mut file = db.as_os_str().to_owned();
            file.push(suffix);
            std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0)
        })
        .sum()
}

/// Symlinks are measured, not followed, so the walk can't loop.
fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => dir_size(&entry.path()),
            _ => entry.metadata().map(|meta| meta.len()).unwrap_or(0),
        })
        .sum()
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}
