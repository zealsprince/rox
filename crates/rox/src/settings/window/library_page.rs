use super::*;
use gpui_component::tooltip::Tooltip;
use rox_library::intake::{Rule, Source};
use rox_panel_api::panel::{ArrangeEntry, Captions, arrange_editor_captioned};

/// Dots fill empty stars, so 0-10 has nothing for them to mark. The row hides there and
/// its stored value stays for a switch back.
fn dots_apply(style: RatingStyle) -> bool {
    style != RatingStyle::Numeric
}

fn intake_source_key(source: Source) -> &'static str {
    match source {
        Source::Modified => "settings-library-intake-modified",
        Source::Scanned => "settings-library-intake-scanned",
        Source::Created => "settings-library-intake-created",
    }
}

impl SettingsWindow {
    fn set_rating_style(&mut self, style: RatingStyle, cx: &mut Context<Self>) {
        self.rating_style = style;
        declared::RATING_STYLE.set(style, cx);
        cx.notify();
    }

    fn set_rating_dots(&mut self, on: bool, cx: &mut Context<Self>) {
        self.rating_dots = on;
        declared::RATING_DOTS.set(on, cx);
        cx.notify();
    }

    fn set_watch_library(&mut self, on: bool, cx: &mut Context<Self>) {
        self.library
            .update(cx, |library, cx| library.set_watch(on, cx));
        cx.notify();
    }

    fn set_link_recordings(&mut self, on: bool, cx: &mut Context<Self>) {
        self.library
            .update(cx, |library, cx| library.set_link_recordings(on, cx));
        cx.notify();
    }

    fn set_fold_case(&mut self, on: bool, cx: &mut Context<Self>) {
        self.fold_case = on;
        declared::FOLD_CASE.set(on, cx);
        self.library
            .update(cx, |library, cx| library.reload_projection(cx));
        cx.notify();
    }

    fn set_nameless_last(&mut self, on: bool, cx: &mut Context<Self>) {
        self.nameless_last = on;
        declared::NAMELESS_LAST.set(on, cx);
        self.library
            .update(cx, |library, cx| library.reload_projection(cx));
        cx.notify();
    }

    fn set_split_genre_compounds(&mut self, on: bool, cx: &mut Context<Self>) {
        self.split_genre_compounds = on;
        declared::SPLIT_GENRE_COMPOUNDS.set(on, cx);
        self.library
            .update(cx, |library, cx| library.reload_projection(cx));
        cx.notify();
    }

    pub(super) fn add_exclusion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pattern = self.exclude_input.read(cx).value().trim().to_string();
        if pattern.is_empty() {
            return;
        }

        if let Err(reason) = rox_library::exclude::check(&pattern) {
            self.exclude_notice = Some(rox_i18n::t!(
                "settings-library-exclude-invalid",
                reason = reason
            ));
            cx.notify();
            return;
        }

        if !self.library_exclude.contains(&pattern) {
            self.library_exclude.push(pattern);
            self.write_exclusions(cx);
        }
        self.exclude_notice = None;
        self.exclude_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn remove_exclusion(&mut self, pattern: &str, cx: &mut Context<Self>) {
        self.library_exclude.retain(|p| p != pattern);
        self.write_exclusions(cx);
        cx.notify();
    }

    fn write_exclusions(&self, cx: &mut Context<Self>) {
        let patterns = self.library_exclude.clone();
        self.library
            .update(cx, |library, _| library.set_exclusions(patterns));
    }

    fn exclusion_row(&self, pattern: &str, cx: &mut Context<Self>) -> Stateful<Div> {
        let remove = icon_button(icons::CLOSE, false, {
            let pattern = pattern.to_string();
            cx.listener(move |this, _, _, cx| this.remove_exclusion(&pattern, cx))
        });

        div()
            .id(ElementId::Name(format!("exclude:{pattern}").into()))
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
                    .truncate()
                    .child(pattern.to_string()),
            )
            .child(action_cell(remove))
    }

    fn exclusion_table(&self, cx: &mut Context<Self>) -> Div {
        let mut table = div().flex().flex_col().child(
            div()
                .pb(tokens::SPACE_XS)
                .border_b_1()
                .border_color(palette::border())
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("settings-library-exclude-col")),
        );
        if self.library_exclude.is_empty() {
            table = table.child(
                div()
                    .py(tokens::SPACE_XS)
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-library-exclude-none")),
            );
        }
        for pattern in &self.library_exclude {
            table = table.child(self.exclusion_row(pattern, cx));
        }

        let add = div()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.exclude_input)),
            )
            .child(small_button(
                rox_i18n::t!("settings-common-add"),
                icons::PLUS,
                false,
                cx.listener(|this, _, window, cx| this.add_exclusion(window, cx)),
            ));

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-library-exclude-intro")),
            )
            .child(table)
            .child(add)
            .when_some(self.exclude_notice.clone(), |d, notice| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(palette::tone_warn())
                        .child(notice),
                )
            })
            .when(self.library_exclude != self.library_exclude_scanned, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("settings-library-exclude-nudge")),
                )
            })
    }

    fn folder_row(
        &self,
        root: &Path,
        stats: Stats,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let path: SharedString = root.to_string_lossy().into_owned().into();

        let unreachable = self.unreachable_roots.iter().any(|r| r == root).then(|| {
            div()
                .id(SharedString::from(format!("unreachable-{path}")))
                .flex_none()
                .child(
                    svg()
                        .path(icons::ALERT)
                        .size(px(14.))
                        .text_color(palette::tone_bad()),
                )
                .tooltip(|window, cx| {
                    Tooltip::new(rox_i18n::t!("settings-library-unreachable-tip")).build(window, cx)
                })
        });

        let remove = icon_button(icons::CLOSE, locked, {
            let root = root.to_path_buf();
            cx.listener(move |this, _, _, cx| {
                this.pending = Some(Pending::RemoveFolder(root.clone()));
                cx.notify();
            })
        });
        div()
            .id(ElementId::Name(path.clone()))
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
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .children(unreachable)
                    .child(div().min_w_0().truncate().child(path)),
            )
            .child(number_cell(TRACKS_COL_W, stats.tracks.to_string()))
            .child(number_cell(ALBUMS_COL_W, stats.albums.to_string()))
            .child(number_cell(SIZE_COL_W, human_size(stats.bytes)))
            .child(action_cell(remove))
    }

    pub(super) fn library_page(
        &self,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let busy = self.library.read(cx).busy();
        let scanning = busy.is_some();
        let scan = self.library.read(cx).scan_status();

        // A folder can go during a scan, and not during any other job.
        let locked = scanning && scan.is_none();

        let dirs = self.root_stats.iter().map(|(_, s)| s.dirs).sum::<u64>();
        let over_limit = rox_services::catalog::watch_limit_dirs().filter(|limit| dirs > *limit);
        let watch_on = self.library.read(cx).watch_on();
        let link_on = self.library.read(cx).link_recordings();
        let lead_in = div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("settings-library-folders-intro"));

        let separators_moved = self.split_genre_compounds != self.split_genre_compounds_scanned;
        let nudge = div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("settings-library-genre-separator-nudge"));

        let mut table = div().flex().flex_col().child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_MD)
                .pb(tokens::SPACE_XS)
                .border_b_1()
                .border_color(palette::border())
                .text_xs()
                .text_color(palette::text_muted())
                .child(
                    div()
                        .flex_1()
                        .child(rox_i18n::t!("settings-library-col-source")),
                )
                .child(
                    div()
                        .w(TRACKS_COL_W)
                        .flex_none()
                        .text_right()
                        .child(rox_i18n::t!("settings-library-folder-col-tracks")),
                )
                .child(
                    div()
                        .w(ALBUMS_COL_W)
                        .flex_none()
                        .text_right()
                        .child(rox_i18n::t!("settings-library-folder-col-albums")),
                )
                .child(
                    div()
                        .w(SIZE_COL_W)
                        .flex_none()
                        .text_right()
                        .child(rox_i18n::t!("settings-library-folder-col-size")),
                )
                .child(div().w(ACTION_COL_W).flex_none()),
        );
        let servers = self.subsonic_rows(cx);
        let plugins = self.plugin_rows();
        if self.root_stats.is_empty() && servers.is_empty() && plugins.is_empty() {
            table = table.child(
                div()
                    .py(tokens::SPACE_XS)
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-library-no-sources")),
            );
        }
        for (root, stats) in &self.root_stats {
            table = table.child(self.folder_row(root, *stats, locked, cx));

            if rox_core::install::is_portal_path(root) {
                table = table.child(portal_banner(root));
            }
        }
        table = table.children(servers).children(plugins);
        let this = cx.entity().downgrade();
        let note: Option<SharedString> = busy.or_else(|| {
            let status = self.library.read(cx).status();
            (!status.is_empty()).then_some(status)
        });
        let note = note.map(|note| {
            let line = div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(palette::text_muted());

            match scanning {
                true => line.child(rox_panel_api::spin::working(note)),
                false => line.child(note),
            }
        });
        let stop = scan.map(|scan| {
            small_button(
                rox_i18n::t!("tasks-stop"),
                icons::STOP,
                scan.stopping,
                cx.listener(|this, _, _, cx| {
                    this.library
                        .update(cx, |library, cx| library.abort_scan(cx));
                }),
            )
        });
        table = table.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_MD)
                .pt(tokens::SPACE_XS)
                .child(
                    settings_ui::menu_button(
                        "add-source-foot",
                        rox_i18n::t!("settings-common-add"),
                        icons::PLUS,
                    )
                    .dropdown_menu(move |menu, _, _| add_source_menu(menu, &this, scanning)),
                )
                .children(note)
                .children(stop),
        );
        let this = cx.entity().downgrade();
        let controls = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(
                settings_ui::menu_button(
                    "add-source",
                    rox_i18n::t!("settings-common-add"),
                    icons::PLUS,
                )
                .dropdown_menu(move |menu, _, _| add_source_menu(menu, &this, scanning)),
            )
            .child(small_button(
                rox_i18n::t!("settings-common-rescan"),
                icons::REFRESH_CW,
                scanning || self.root_stats.is_empty(),
                cx.listener(|this, _, _, cx| {
                    this.library.update(cx, |library, cx| library.rescan(cx));
                }),
            ))
            .child(small_button(
                rox_i18n::t!("settings-library-repair-tags"),
                icons::FILE_TEXT,
                scanning,
                cx.listener(|this, _, _, cx| {
                    let library = this.library.clone();
                    let now_art = this.now_art.clone();
                    crate::tags::repair::open(library, now_art, cx);
                }),
            ))
            .child(small_button(
                rox_i18n::t!("settings-library-duplicates"),
                icons::COPY,
                scanning,
                cx.listener(|this, _, _, cx| {
                    let library = this.library.clone();
                    let thumbs = this.thumbs.clone();
                    let now_art = this.now_art.clone();
                    crate::duplicates::open(library, thumbs, now_art, cx);
                }),
            ));
        let excludes = self.exclusion_table(cx);

        let mut folders = vec![
            "scan", "rescan", "music", "add", "remove", "folder", "source",
        ];
        folders.extend_from_slice(subsonic::KEYWORDS);
        if self
            .root_stats
            .iter()
            .any(|(root, _)| rox_core::install::is_portal_path(root))
        {
            folders.extend(["flatpak", "portal", "permission", "override", "folder"]);
        }
        PageBody::new()
            .section(Section::new(
                q,
                icons::FOLDER,
                rox_i18n::t!("settings-library-section-sources"),
                Some(controls.into_any_element()),
                |rows| {
                    let rows = rows
                        .custom(&folders, || lead_in.into_any_element())
                        .custom(&folders, || table.into_any_element())
                        .custom(
                            &["exclude", "ignore", "skip", "pattern", "glob", "rescan"],
                            || excludes.into_any_element(),
                        );

                    match over_limit {
                        Some(limit) => rows.row_dyn(
                            &["monitor", "auto", "rescan", "folder"],
                            rox_i18n::t!("settings-library-watch-folders"),
                            Some(rox_i18n::t!(
                                "settings-library-watch-over-limit",
                                dirs = dirs.to_string(),
                                limit = limit.to_string()
                            )),
                            panel::toggle_locked(false),
                        ),
                        None => rows.keyed(
                            "settings-library-watch-folders",
                            &["monitor", "auto", "live"],
                            panel::toggle(watch_on, Self::set_watch_library, cx),
                        ),
                    }
                },
            ))
            .section(Section::new(
                q,
                icons::A_LARGE_SMALL,
                rox_i18n::t!("settings-library-section-names"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-library-merge-case",
                        &["fold", "duplicates", "capitalization"],
                        panel::toggle(self.fold_case, Self::set_fold_case, cx),
                    )
                    .keyed(
                        "settings-library-link-recordings",
                        &[
                            "compilation",
                            "musicbrainz",
                            "isrc",
                            "duplicates",
                            "same song",
                        ],
                        panel::toggle(link_on, Self::set_link_recordings, cx),
                    )
                    .keyed(
                        "settings-library-nameless-last",
                        &["unknown", "untitled", "blank", "sort", "order"],
                        panel::toggle(self.nameless_last, Self::set_nameless_last, cx),
                    )
                    .toggle(&declared::SHOW_READINGS, cx)
                    .toggle(&declared::LEADING_ZERO, cx)
                    .keyed(
                        "settings-library-split-genres",
                        &["separator", "multi-genre"],
                        panel::toggle(
                            self.split_genre_compounds,
                            Self::set_split_genre_compounds,
                            cx,
                        ),
                    )
                    .when(separators_moved, |rows| {
                        rows.custom(&["genre", "separator", "split", "rescan"], || {
                            nudge.into_any_element()
                        })
                    })
                },
            ))
            .section(self.intake_section(q, scanning, cx))
            .section(self.ratings_section(q, cx))
            .section(self.saved_orders_section(q, window, cx))
            .section(self.acoustic_section(q, cx))
            .section(self.tempo_section(q, cx))
            .section(self.dictionary_section(q, cx))
            .section(self.embed_section(q, cx))
    }

    fn set_intake_rule(&mut self, rule: Rule, cx: &mut Context<Self>) {
        self.intake.rule = rule;
        self.write_intake(cx);
    }

    fn set_intake_sources(&mut self, sources: Vec<Source>, cx: &mut Context<Self>) {
        self.intake.sources = sources;
        self.write_intake(cx);
    }

    fn write_intake(&self, cx: &mut Context<Self>) {
        let chain = self.intake.clone();
        rox_library::intake::set_chain(chain.clone());
        Settings::update(move |s| s.intake = chain);
        cx.notify();
    }

    fn intake_section(&self, q: &Query, busy: bool, cx: &mut Context<Self>) -> Section {
        let again = small_button(
            rox_i18n::t!("settings-library-intake-again"),
            icons::REFRESH_CW,
            busy || self.intake.sources.is_empty(),
            cx.listener(|this, _, _, cx| {
                this.pending = Some(Pending::SetIntakeAgain);
                cx.notify();
            }),
        )
        .into_any_element();

        Section::new(
            q,
            icons::CALENDAR,
            rox_i18n::t!("order-key-intake"),
            Some(again),
            |rows| {
                let rows = rows.keyed(
                    "settings-library-intake-rule",
                    &["date", "oldest", "first", "added", "download", "order"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("settings-library-intake-oldest"), Rule::Oldest),
                            (rox_i18n::t!("settings-library-intake-first"), Rule::First),
                        ],
                        self.intake.rule,
                        Self::set_intake_rule,
                        cx,
                    ),
                );

                // The oldest date is the same in any order, so there is none to arrange.
                match self.intake.rule {
                    Rule::Oldest => Source::ALL.into_iter().fold(rows, |rows, source| {
                        let on = self.intake.uses(source);

                        rows.keyed(
                            intake_source_key(source),
                            &["date", "intake"],
                            panel::toggle(
                                on,
                                move |this: &mut Self, on, cx| {
                                    let mut sources = this.intake.sources.clone();
                                    sources.retain(|kept| *kept != source);
                                    if on {
                                        sources.push(source);
                                    }
                                    this.set_intake_sources(sources, cx);
                                },
                                cx,
                            ),
                        )
                    }),

                    Rule::First => rows.custom(
                        &["date", "intake", "modified", "scanned", "created", "order"],
                        || self.intake_order(cx).into_any_element(),
                    ),
                }
            },
        )
    }

    fn intake_order(&self, cx: &mut Context<Self>) -> Div {
        let entries: Vec<ArrangeEntry<Source>> = Source::ALL
            .into_iter()
            .map(|source| {
                let key = intake_source_key(source);

                ArrangeEntry {
                    id: SharedString::new_static(key),
                    label: rox_i18n::t!(key),
                    icon: None,
                    value: source,
                    repeats: false,
                    variants: Vec::new(),
                }
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(arrange_editor_captioned(
                "intake-sources",
                entries,
                &self.intake.sources,
                Captions {
                    placed: rox_i18n::t!("settings-library-intake-order"),
                    tray: rox_i18n::t!("order-unused"),
                },
                Self::set_intake_sources,
                cx,
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-library-intake-created-note")),
            )
    }

    fn ratings_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        Section::new(
            q,
            icons::STAR,
            rox_i18n::t!("settings-playback-section-ratings"),
            None,
            |rows| {
                rows.keyed(
                    "settings-playback-rating-scale",
                    &["stars", "half", "numeric"],
                    panel::choices_shared(
                        &[
                            (
                                rox_i18n::t!("settings-playback-rating-scale-stars"),
                                RatingStyle::Stars,
                            ),
                            (
                                rox_i18n::t!("settings-playback-rating-scale-half-stars"),
                                RatingStyle::HalfStars,
                            ),
                            (
                                rox_i18n::t!("settings-playback-rating-scale-numeric"),
                                RatingStyle::Numeric,
                            ),
                        ],
                        self.rating_style,
                        Self::set_rating_style,
                        cx,
                    ),
                )
                .when(dots_apply(self.rating_style), |rows| {
                    rows.keyed(
                        "settings-playback-unrated-dots",
                        &["stars", "empty"],
                        panel::toggle(self.rating_dots, Self::set_rating_dots, cx),
                    )
                })
            },
        )
    }

    fn embed_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let button = small_button(
            rox_i18n::t!("settings-library-embed-button"),
            icons::UPLOAD,
            self.library.read(cx).busy().is_some(),
            cx.listener(|this, _, _, cx| {
                let library = this.library.clone();
                let now_art = this.now_art.clone();
                crate::bake_dialog::open(library, now_art, None, cx);
            }),
        )
        .into_any_element();
        Section::new(
            q,
            icons::TAG,
            rox_i18n::t!("settings-library-section-stored-metadata"),
            Some(button),
            |rows| {
                rows.keyed(
                    "settings-library-write-stored",
                    &[
                        "embed",
                        "bake",
                        "tags",
                        "lyrics",
                        "replaygain",
                        "acoustic",
                        "tempo",
                        "bpm",
                        "portable",
                    ],
                    div(),
                )
                .toggle(&declared::BREAK_HARD_LINKS, cx)
            },
        )
    }

    pub(super) fn measure_root_stats(library: &Entity<Library>, cx: &mut Context<Self>) {
        let db = library.read(cx).db_path();
        let roots = library.read(cx).roots();
        cx.spawn(async move |this, cx| {
            let measured = cx
                .background_executor()
                .spawn(async move {
                    let conn = rox_library::store::open(&db).ok()?;
                    let unreachable = roots
                        .iter()
                        .filter(|root| {
                            rox_library::scanner::root_unreachable(&conn, root).unwrap_or(false)
                        })
                        .cloned()
                        .collect::<Vec<_>>();
                    let stats = roots
                        .into_iter()
                        .map(|root| {
                            let stats =
                                rox_library::store::stats_under(&conn, &root).unwrap_or_default();
                            (root, stats)
                        })
                        .collect::<Vec<_>>();
                    Some((stats, unreachable))
                })
                .await;

            let Some((measured, unreachable)) = measured else {
                return;
            };
            this.update(cx, |this, cx| {
                this.root_stats = measured;
                this.unreachable_roots = unreachable;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Measures the dictionary folder while the page can build, again only when a download
    /// starts or ends, the page is opened, or the dictionary is deleted.
    pub(super) fn sync_dictionary_disk(&mut self, building: bool, cx: &App) {
        if !building {
            return;
        }

        let running = crate::romanize_job::dictionary::progress(cx).is_some();
        if self
            .dictionary_disk
            .is_some_and(|disk| disk.running == running)
        {
            return;
        }

        let dictionary = &rox_romanize::dictionary::IPADIC;
        self.dictionary_disk = Some(DictionaryDisk {
            running,
            installed: dictionary.installed(),
            size: dictionary.size_on_disk(),
        });
    }

    fn dictionary_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let dictionary = &rox_romanize::dictionary::IPADIC;
        let disk = self.dictionary_disk.unwrap_or_default();
        let note = self.dictionary_note(cx);
        let working = self.dictionary_job.is_some();
        Section::new(
            q,
            icons::GLOBE,
            rox_i18n::t!("settings-dictionary-heading"),
            None,
            move |rows| {
                let DictionaryDisk {
                    installed, size, ..
                } = disk;
                let summary =
                    rox_i18n::try_translate(&format!("dictionary-summary-{}", dictionary.id))
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| dictionary.summary.to_string());
                let mut description = rox_i18n::t!(
                    "settings-dictionary-description",
                    summary = summary,
                    licence = dictionary.licence
                )
                .to_string();
                if installed && size > 0 {
                    description.push_str(&rox_i18n::t!(
                        "settings-mlmodels-on-disk",
                        size = human_size(size)
                    ));
                } else {
                    description.push_str(&rox_i18n::t!(
                        "settings-mlmodels-to-download",
                        size = human_size(dictionary.bytes)
                    ));
                }
                let rows = rows.row_dyn(
                    &["dictionary", "japanese", "romanize", "kanji", "download"],
                    dictionary.label,
                    Some(description.into()),
                    self.dictionary_controls(dictionary, installed, cx),
                );
                match note {
                    Some(note) => rows.custom(&["dictionary", "download", "progress"], || {
                        note_for(note, working).into_any_element()
                    }),
                    None => rows,
                }
            },
        )
    }

    fn dictionary_controls(
        &self,
        dictionary: &'static rox_romanize::dictionary::Dictionary,
        installed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let downloading = self
            .dictionary_job
            .as_ref()
            .is_some_and(|job| job.dictionary() == dictionary.id);
        let source = dictionary.source;
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .id(SharedString::from(format!(
                        "dictionary-source-{}",
                        dictionary.id
                    )))
                    .child(settings_ui::icon_button(
                        icons::EXTERNAL_LINK,
                        false,
                        move |_, _, cx| {
                            rox_core::desktop::open_url(
                                cx,
                                "settings library: open dictionary source",
                                source,
                            )
                        },
                    )),
            )
            .child(if downloading {
                let job = self
                    .dictionary_job
                    .clone()
                    .expect("downloading implies a job");
                small_button(
                    rox_i18n::format::format_percent(f64::from(job.fraction() * 100.0).round()),
                    icons::STOP,
                    false,
                    cx.listener(|_, _, _, cx| crate::romanize_job::dictionary::stop(cx)),
                )
            } else if installed {
                small_button(
                    rox_i18n::t!("settings-common-delete"),
                    icons::TRASH,
                    crate::romanize_job::progress(cx).is_some(),
                    cx.listener(move |this, _, _, cx| {
                        this.pending = Some(Pending::DeleteDictionary(dictionary));
                        cx.notify();
                    }),
                )
            } else {
                small_button(
                    rox_i18n::t!("settings-common-download"),
                    icons::DOWNLOAD,
                    self.dictionary_job.is_some(),
                    cx.listener(move |this, _, _, cx| this.download_dictionary(dictionary, cx)),
                )
            })
            .into_any_element()
    }

    fn dictionary_note(&self, cx: &Context<Self>) -> Option<String> {
        if let Some(job) = &self.dictionary_job {
            if job.stopping() {
                return Some(rox_i18n::t!("settings-dictionary-stopping").to_string());
            }
            return Some(
                rox_i18n::t!(
                    "settings-dictionary-downloading",
                    done = human_size(job.done()),
                    total = human_size(job.total())
                )
                .to_string(),
            );
        }
        let (_, reason) = crate::romanize_job::dictionary::last_failure(cx)?;
        Some(rox_i18n::t!("settings-dictionary-download-failed", reason = reason).to_string())
    }

    fn download_dictionary(
        &mut self,
        dictionary: &'static rox_romanize::dictionary::Dictionary,
        cx: &mut Context<Self>,
    ) {
        crate::romanize_job::dictionary::start(dictionary, cx);
        self.dictionary_job = crate::romanize_job::dictionary::progress(cx);
        Self::poll_dictionary(cx);
        cx.notify();
    }

    pub(super) fn delete_dictionary(
        &mut self,
        dictionary: &'static rox_romanize::dictionary::Dictionary,
        cx: &mut Context<Self>,
    ) {
        if let Err(e) = dictionary.delete() {
            log::error!("deleting {}: {e}", dictionary.id);
        }

        self.dictionary_disk = None;
        rox_romanize::reload();
        cx.notify();
    }

    pub(super) fn poll_dictionary(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(RG_POLL).await;
                let live = this.update(cx, |this, cx| {
                    this.dictionary_job = crate::romanize_job::dictionary::progress(cx);
                    cx.notify();
                    this.dictionary_job.is_some()
                });
                if !matches!(live, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct DictionaryDisk {
    running: bool,
    installed: bool,
    size: u64,
}

fn add_source_menu(
    menu: PopupMenu,
    this: &WeakEntity<SettingsWindow>,
    scanning: bool,
) -> PopupMenu {
    let folder = this.clone();
    let server = this.clone();

    menu.item(
        PopupMenuItem::new(rox_i18n::t!("settings-library-add-folder"))
            .icon(Icon::default().path(icons::FOLDER))
            .disabled(scanning)
            .on_click(move |_, _, cx| {
                if let Some(this) = folder.upgrade() {
                    let library = this.read(cx).library.clone();
                    rox_services::catalog::browse(&library, cx);
                }
            }),
    )
    .item(
        PopupMenuItem::new(rox_i18n::t!("settings-library-add-subsonic"))
            .icon(Icon::default().path(icons::DATABASE))
            .on_click(move |_, window, cx| {
                if let Some(this) = server.upgrade() {
                    this.update(cx, |this, cx| this.add_subsonic(window, cx));
                }
            }),
    )
}

/// The portal never tells a sandboxed app where the folder lives (`Documents.info` is host-only).
fn portal_banner(root: &Path) -> Div {
    let name = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let command = format!(
        "flatpak override --user --filesystem=\"/path/to/{name}\" {}",
        rox_core::install::APP_ID_RDNS
    );
    let copy = command.clone();

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .py(tokens::SPACE_XS)
        .child(panel::banner_flow(
            panel::Tone::Warn,
            rox_i18n::t!("settings-library-portal-title"),
            vec![
                rox_i18n::t!("settings-library-portal-note"),
                rox_i18n::t!("settings-library-portal-hint"),
            ],
        ))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(div().flex_1().min_w_0().child(readout(command)))
                .child(small_button(
                    rox_i18n::t!("settings-common-copy"),
                    icons::COPY,
                    false,
                    move |_, window, cx| {
                        rox_panel_api::toast::copy(copy.clone(), window, cx);
                    },
                )),
        )
}

pub(super) fn seed_root_stats(library: &Entity<Library>, cx: &App) -> Vec<(PathBuf, Stats)> {
    library
        .read(cx)
        .roots()
        .into_iter()
        .map(|root| (root, Stats::default()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unrated_dots_show_for_both_star_styles_and_not_for_numbers() {
        assert!(dots_apply(RatingStyle::Stars));
        assert!(dots_apply(RatingStyle::HalfStars));
        assert!(!dots_apply(RatingStyle::Numeric));
    }
}
