//! The Workspace settings page: workspaces, layout presets and panel presets,
//! the composition of the opening window's dock (the view the Composition
//! window shows, in [`crate::composition_window`]), and the confirm dialog
//! every destructive action in the window goes through.

use super::*;

use std::sync::atomic::{AtomicBool, Ordering};

use rox_core::settings::assets;
use rox_core::settings::panel_presets::SaveScope;
use rox_core::settings::{Asset, AssetKind};
use rox_panel_kit::PlaceholderKey as _;

/// Built when a row's details open and dropped when they close.
pub(crate) struct CardEditor {
    name: String,
    /// The card as the bundle arrived; the whole readout for a shipped bundle.
    meta: WorkspaceMeta,
    /// None for a shipped bundle, whose file lives in the app's assets.
    fields: Option<Vec<Entity<InputState>>>,
}

/// Dates stay out: a save stamps them. The label and placeholder are i18n keys,
/// since a `const` table can't call the translator.
type CardField = (
    &'static str,
    &'static str,
    fn(&mut WorkspaceMeta) -> &mut String,
);
const DESCRIPTION_LABEL: &str = "settings-workspace-card-description";
const CARD_FIELDS: [CardField; 5] = [
    (
        "settings-workspace-card-author",
        "settings-workspace-card-author-placeholder",
        |meta| &mut meta.author,
    ),
    (
        DESCRIPTION_LABEL,
        "settings-workspace-card-description-placeholder",
        |meta| &mut meta.description,
    ),
    (
        "settings-workspace-card-website",
        "settings-workspace-card-website-placeholder",
        |meta| &mut meta.website,
    ),
    (
        "settings-workspace-card-version",
        "settings-workspace-card-version-placeholder",
        |meta| &mut meta.version,
    ),
    (
        "settings-workspace-card-license",
        "settings-workspace-card-license-placeholder",
        |meta| &mut meta.license,
    ),
];

/// Soft: past this an export logs a note, never a refusal. Image assets push a
/// look into megabytes.
const EXPORT_SIZE_WARN: u64 = 4 * 1024 * 1024;

/// What the export confirm's screenshot yes asked for: one or both themes, and
/// the caption typed for each.
struct Capture {
    both: bool,
    light: String,
    dark: String,
}

impl Capture {
    /// Each picture takes the caption typed for its theme, cleaned and capped
    /// as a reader would show it.
    fn caption(&self, mut pictures: crate::previews::Pictures) -> crate::previews::Pictures {
        for (picture, _) in &mut pictures {
            let typed = match picture.theme {
                Some(rox_package::preview::Theme::Light) => &self.light,
                Some(rox_package::preview::Theme::Dark) => &self.dark,
                None => continue,
            };
            picture.caption =
                rox_package::text::plain(typed.trim(), rox_package::preview::CAPTION_MAX, false);
        }
        pictures
    }
}

/// One batch of asset imports at a time, across every window, with its files
/// copied one after another. Add stays inert while a batch runs.
static ADDING_ASSETS: AtomicBool = AtomicBool::new(false);

/// Clears [`ADDING_ASSETS`] however the import task ends, a closed window
/// dropping it included.
struct AddingAssets;

impl Drop for AddingAssets {
    fn drop(&mut self) {
        ADDING_ASSETS.store(false, Ordering::Release);
    }
}

/// The order the Assets section groups by, with each group's heading.
const ASSET_GROUPS: [(AssetKind, &str, &str); 2] = [
    (
        AssetKind::Image,
        icons::IMAGE,
        "settings-workspace-assets-kind-image",
    ),
    (
        AssetKind::Font,
        icons::A_LARGE_SMALL,
        "settings-workspace-assets-kind-font",
    ),
];

/// Most dialogs only see `First`; the two that split read `Second` as the wider
/// answer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Yes {
    First,
    Second,
}

fn apply_yes(split: bool) -> SharedString {
    if split {
        rox_i18n::t!("workspace-dialog-without-shaders")
    } else {
        rox_i18n::t!("workspace-dialog-apply")
    }
}

fn apply_second_yes(split: bool, unapproved: bool) -> Option<SharedString> {
    split.then(|| {
        if unapproved {
            rox_i18n::t!("workspace-dialog-approve-apply")
        } else {
            rox_i18n::t!("workspace-dialog-with-shaders")
        }
    })
}

impl CardEditor {
    fn typed(&self, cx: &App) -> WorkspaceMeta {
        let mut meta = self.meta.clone();
        let Some(fields) = self.fields.as_ref() else {
            return meta;
        };
        for ((_, _, field), input) in CARD_FIELDS.iter().zip(fields) {
            *field(&mut meta) = input.read(cx).value().trim().to_string();
        }
        meta
    }
}

impl SettingsWindow {
    pub(crate) fn workspace_page(&self, q: &Query, cx: &mut Context<Self>) -> PageBody {
        let live = self.workspace.upgrade().is_some();
        PageBody::new()
            .section(self.workspaces_section(q, live, cx))
            .section(self.presets_section(q, live, cx))
            .section(self.panel_presets_section(q, cx))
            .section(self.global_presets_section(q, cx))
            .section(self.assets_section(q, cx))
            // The same view the Composition window shows, built once per
            // settings window.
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
    }

    fn workspaces_section(&self, q: &Query, live: bool, cx: &mut Context<Self>) -> Section {
        let entries = crate::workspaces::all();

        let controls = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(Input::new(&self.workspace_name).small().w(px(150.)))
            .child(small_button(
                rox_i18n::t!("workspace-save-current"),
                icons::DOWNLOAD,
                false,
                cx.listener(|this, _, window, cx| this.save_workspace(window, cx)),
            ))
            .child(small_button(
                rox_i18n::t!("workspace-import"),
                icons::DOWNLOAD,
                false,
                cx.listener(|this, _, window, cx| this.import_workspace(window, cx)),
            ));
        let previous = crate::workspaces::previous_name();

        Section::new(
            q,
            icons::APP_WINDOW,
            rox_i18n::t!("settings-workspace-section-workspaces"),
            Some(controls.into_any_element()),
            |rows| {
                rows.custom(
                    &["look", "bundle", "theme", "import", "export", "apply"],
                    || {
                        let mut list = div().flex().flex_col().gap(tokens::SPACE_XS).child(
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("settings-workspace-hint")),
                        );
                        if let Some(previous) = previous {
                            list = list.child(self.restore_row(&previous, live, cx));
                        }
                        if entries.is_empty() {
                            list = list.child(
                                div()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("settings-workspace-empty")),
                            );
                        } else {
                            list = list.child(
                                div().flex().flex_col().children(
                                    entries
                                        .into_iter()
                                        .flat_map(|entry| {
                                            let open = self
                                                .workspace_card
                                                .as_ref()
                                                .is_some_and(|card| card.name == entry.name);
                                            let row = self.workspace_row(entry, live, cx);
                                            [Some(row), open.then(|| self.workspace_card_body(cx))]
                                        })
                                        .flatten(),
                                ),
                            );
                        }
                        list.into_any_element()
                    },
                )
            },
        )
    }

    fn workspace_row(
        &self,
        entry: crate::workspaces::Entry,
        live: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = entry.name.clone();
        let title = entry.title.clone();
        let author = entry
            .author
            .clone()
            .or_else(|| self.workspace_authors.get(&name).cloned());
        let open = self
            .workspace_card
            .as_ref()
            .is_some_and(|card| card.name == name);
        div()
            // Named after the workspace: every row says Apply and Export, and
            // ids nest. See `rox_panel_kit::ui::control_focus`.
            .id(ElementId::Name(format!("workspace-row:{name}").into()))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            // The chevron leads so it points at the name it expands, apart from
            // the action buttons.
            .child(icon_button(
                if open {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_RIGHT
                },
                false,
                {
                    let name = name.clone();
                    let builtin = entry.builtin;
                    cx.listener(move |this, _, window, cx| {
                        this.toggle_workspace_card(&name, builtin, window, cx)
                    })
                },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().truncate().child(title.clone()))
                    .when_some(author, |d, author| {
                        d.child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("workspace-byline-author", author = author)),
                        )
                    }),
            )
            .when(entry.builtin, |d| d.child(shipped_tag()))
            .when_some(
                entry
                    .path
                    .as_deref()
                    .and_then(crate::catalog::workspace_mark),
                |d, update| {
                    d.child(tag(rox_i18n::t!("settings-workspace-from-catalog")))
                        .when(update, |d| {
                            d.child(small_button(
                                rox_i18n::t!("settings-workspace-update-available"),
                                icons::DOWNLOAD,
                                false,
                                cx.listener(|_, _, _, cx| crate::catalog_window::open_updates(cx)),
                            ))
                        })
                },
            )
            .child(small_button(
                rox_i18n::t!("workspace-dialog-apply"),
                icons::CHECK,
                !live,
                {
                    let name = name.clone();
                    cx.listener(move |this, _, _, cx| {
                        this.pending = Some(Pending::ApplyWorkspace {
                            card: crate::workspaces::ApplyCard::for_name(&name),
                            imported: false,
                        });
                        cx.notify();
                    })
                },
            ))
            .child(small_button(
                rox_i18n::t!("workspace-dialog-export"),
                icons::UPLOAD,
                false,
                {
                    let name = name.clone();
                    cx.listener(move |this, _, window, cx| this.export_workspace(&name, window, cx))
                },
            ))
            .when(!entry.builtin, |d| {
                // A shipped workspace has no overwrite or delete.
                d.child(small_button(
                    rox_i18n::t!("workspace-dialog-overwrite"),
                    icons::REFRESH_CW,
                    !live,
                    {
                        let name = name.clone();
                        cx.listener(move |this, _, _, cx| {
                            this.pending = Some(Pending::OverwriteWorkspace(name.clone()));
                            cx.notify();
                        })
                    },
                ))
                .child(icon_button(icons::TRASH, false, {
                    let name = name.clone();
                    cx.listener(move |this, _, _, cx| {
                        this.pending = Some(Pending::DeleteWorkspace(name.clone()));
                        cx.notify();
                    })
                }))
            })
            .into_any_element()
    }

    /// The look the last apply replaced, one press from coming back.
    fn restore_row(&self, previous: &str, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let said = match previous.trim() {
            "" => rox_i18n::t!("settings-workspace-previous-unnamed"),
            name => rox_i18n::t!(
                "settings-workspace-previous",
                name = crate::workspaces::display_title(name)
            ),
        };

        div()
            .id("workspace-restore-previous")
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(said),
            )
            .child(small_button(
                rox_i18n::t!("workspace-restore-previous"),
                icons::ITERATION_CCW,
                !live,
                cx.listener(|this, _, window, cx| this.restore_previous(window, cx)),
            ))
            .into_any_element()
    }

    fn restore_previous(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = self.workspace.clone();
        let restored = self
            .workspace_window
            .update(cx, |_, window, cx| {
                workspace.upgrade().is_some_and(|workspace| {
                    workspace.update(cx, |workspace, cx| {
                        workspace.restore_previous_look(window, cx)
                    })
                })
            })
            .unwrap_or(false);

        if restored {
            self.mirror_look(&Settings::load().look.bundle, window, cx);
        }
        cx.notify();
    }

    fn workspace_card_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(card) = self.workspace_card.as_ref() else {
            return div().into_any_element();
        };
        let muted = |text: SharedString| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(text)
        };
        // Indented past the chevron to where the row's name starts.
        let mut body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .pb(tokens::SPACE_SM)
            .pl(px(14.) + tokens::SPACE_XS * 2. + tokens::SPACE_SM);
        match card.fields.as_ref() {
            Some(fields) => {
                body = body.child(muted(rox_i18n::t!("settings-workspace-card-hint")));
                for ((label, _, _), input) in CARD_FIELDS.iter().zip(fields) {
                    body = body.child(panel::setting_row(
                        rox_i18n::t!(*label),
                        None,
                        Input::new(input).small().w(px(240.)),
                    ));
                }
                body = body.child(div().flex().flex_row().justify_end().child(small_button(
                    rox_i18n::t!("settings-workspace-card-save"),
                    icons::CHECK,
                    false,
                    cx.listener(|this, _, _, cx| this.save_workspace_card(cx)),
                )));
            }
            // Fork a shipped bundle with Save Current to get a card of your
            // own.
            None if card.meta.is_empty() => {
                body = body.child(muted(rox_i18n::t!("settings-workspace-card-empty")));
            }
            None => {
                // A shipped look's blurb is rox's own prose, so it resolves
                // through the locales like the apply dialog does.
                let mut meta = card.meta.clone();
                if let Some(blurb) = crate::workspaces::display_blurb(&card.name, &meta.description)
                {
                    meta.description = blurb.to_string();
                }
                for (label, _, field) in CARD_FIELDS {
                    let value = field(&mut meta).clone();
                    if value.trim().is_empty() {
                        continue;
                    }
                    body = body.child(card_readout_line(rox_i18n::t!(label), value));
                }
            }
        }
        // Read out on both sides: a save stamps the dates.
        let dates = match (card.meta.created.trim(), card.meta.updated.trim()) {
            ("", "") => None,
            ("", updated) => Some(rox_i18n::t!(
                "settings-workspace-card-updated",
                date = rox_i18n::format::format_iso_date(updated)
            )),
            (created, "") => Some(rox_i18n::t!(
                "settings-workspace-card-created",
                date = rox_i18n::format::format_iso_date(created)
            )),
            (created, updated) => Some(rox_i18n::t!(
                "settings-workspace-card-created-updated",
                created = rox_i18n::format::format_iso_date(created),
                updated = rox_i18n::format::format_iso_date(updated)
            )),
        };
        body.children(dates.map(muted)).into_any_element()
    }

    /// Reads the bundle once on open, so the fields show the file, not a stale
    /// copy.
    fn toggle_workspace_card(
        &mut self,
        name: &str,
        builtin: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .workspace_card
            .as_ref()
            .is_some_and(|card| card.name == name)
        {
            self.workspace_card = None;
            cx.notify();
            return;
        }
        let Some(bundle) = crate::workspaces::resolve(name) else {
            return;
        };
        let meta = bundle.meta.clone();
        let fields = (!builtin).then(|| {
            CARD_FIELDS
                .iter()
                .map(|(label, placeholder, field)| {
                    let mut seed = meta.clone();
                    let value = field(&mut seed).clone();
                    cx.new(|cx| {
                        let input = InputState::new(window, cx);
                        // A description can run to paragraphs.
                        let input = match *label == DESCRIPTION_LABEL {
                            true => input.auto_grow(3, 10),
                            false => input,
                        };
                        input
                            .placeholder_key(placeholder, window, cx)
                            .default_value(value)
                    })
                })
                .collect()
        });
        self.workspace_card = Some(CardEditor {
            name: name.to_string(),
            meta,
            fields,
        });
        cx.notify();
    }

    /// Replaces only the card. Resolved by name: `read_bundle` is the import
    /// path and dedupes, which would rename the workspace out from under the
    /// edit.
    fn save_workspace_card(&mut self, cx: &mut Context<Self>) {
        let Some(card) = self.workspace_card.as_ref() else {
            return;
        };
        if card.fields.is_none() {
            return;
        }
        let Some(mut bundle) = crate::workspaces::resolve(&card.name) else {
            return;
        };
        bundle.meta = card.typed(cx);
        // Saved under the file's name, or a hand-dropped file whose bundle says
        // otherwise would get a second file.
        bundle.name = card.name.clone();
        crate::workspaces::store(&bundle);
        if let Some(card) = self.workspace_card.as_mut() {
            card.meta = bundle.meta;
        }
        self.workspace_authors = crate::workspaces::saved_authors();
        cx.notify();
    }

    fn presets_section(&self, q: &Query, live: bool, cx: &mut Context<Self>) -> Section {
        let settings = Settings::load();
        let presets = rox_core::settings::layouts::all(&settings);

        let save = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(Input::new(&self.layout_name).small().w(px(150.)))
            .child(small_button(
                rox_i18n::t!("workspace-save-current"),
                icons::DOWNLOAD,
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
                            list = list.child(
                                div().flex().flex_col().children(
                                    presets
                                        .into_iter()
                                        .map(|preset| self.preset_row(preset, live, cx)),
                                ),
                            );
                        }
                        list.into_any_element()
                    },
                )
            },
        )
    }

    fn panel_presets_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let presets = rox_core::settings::panel_presets::all(&Settings::load());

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
                            // The save dialog's instruction, with the same keycaps.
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
                                presets.into_iter().map(|preset| {
                                    self.panel_preset_row(preset, SaveScope::Workspace, cx)
                                }),
                            ));
                        }
                        list.into_any_element()
                    },
                )
            },
        )
    }

    /// The presets every workspace lists, kept in `presets.json`.
    fn global_presets_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let presets = rox_core::settings::panel_presets::global(&Settings::load());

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
                                presets.into_iter().map(|preset| {
                                    self.panel_preset_row(preset, SaveScope::Global, cx)
                                }),
                            ));
                        }
                        list.into_any_element()
                    },
                )
            },
        )
    }

    /// The live look's files. Removing one doesn't look for what names it:
    /// a shader whose image is gone says so in its own error readout.
    fn assets_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let table = assets::all();
        let adding = ADDING_ASSETS.load(Ordering::Acquire);
        let dir = assets::dir();

        let add_label = if adding {
            rox_i18n::t!("settings-workspace-assets-adding")
        } else {
            rox_i18n::t!("settings-common-add")
        };
        let controls = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(
                small_button(
                    add_label,
                    icons::PLUS,
                    adding,
                    cx.listener(|this, _, window, cx| this.add_assets(window, cx)),
                )
                .keyed("workspace-assets-add"),
            )
            .child(
                small_button(
                    rox_i18n::t!("settings-workspace-assets-reveal"),
                    icons::FOLDER,
                    false,
                    move |_, _, cx| {
                        // The store never makes the folder for a look without
                        // files; this is where the user asks for it.
                        if let Err(e) = std::fs::create_dir_all(&dir) {
                            log::warn!("assets: creating {}: {e}", dir.display());
                        }
                        rox_core::desktop::reveal_path(
                            cx,
                            "settings workspace: reveal assets folder",
                            &dir,
                        );
                    },
                )
                .keyed("workspace-assets-reveal"),
            );

        Section::new(
            q,
            icons::FOLDER,
            rox_i18n::t!("settings-workspace-section-assets"),
            Some(controls.into_any_element()),
            |rows| {
                rows.custom(&["asset", "file", "image", "font"], || {
                    let mut list = div().flex().flex_col().gap(tokens::SPACE_XS).child(
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(rox_i18n::t!("settings-workspace-assets-hint")),
                    );

                    for (kind, icon, heading) in ASSET_GROUPS {
                        let mut group: Vec<&Asset> =
                            table.iter().filter(|asset| asset.kind == kind).collect();
                        if group.is_empty() {
                            continue;
                        }
                        group.sort_by(|a, b| a.file.cmp(&b.file));

                        list = list.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(tokens::SPACE_XS)
                                .pt(tokens::SPACE_XS)
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(svg().path(icon).size_3().text_color(palette::text_muted()))
                                .child(rox_i18n::t!(heading)),
                        );
                        list =
                            list.child(div().flex().flex_col().children(
                                group.into_iter().map(|asset| self.asset_row(asset, cx)),
                            ));
                    }

                    list.into_any_element()
                })
            },
        )
    }

    fn asset_row(&self, asset: &Asset, cx: &mut Context<Self>) -> AnyElement {
        let id = asset.id.clone();

        div()
            .id(ElementId::Name(format!("asset-row:{id}").into()))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(SharedString::from(asset.file.clone())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_core::fmt::fmt_bytes(asset.bytes)),
            )
            .child(icon_button(icons::TRASH, false, {
                let file = asset.file.clone();
                cx.listener(move |this, _, _, cx| {
                    this.pending = Some(Pending::RemoveAsset {
                        id: id.clone(),
                        file: file.clone(),
                    });
                    cx.notify();
                })
            }))
            .into_any_element()
    }

    /// Each file goes in on its own and a failure toasts for that file
    /// alone. The copy and the hash run in the background, one file at a
    /// time; the table write comes back to the UI thread, where an apply
    /// would swap it.
    fn add_assets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if ADDING_ASSETS.swap(true, Ordering::AcqRel) {
            return;
        }
        let adding = AddingAssets;
        cx.notify();

        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "settings workspace: add assets",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: true,
                prompt: None,
            },
        );

        cx.spawn_in(window, async move |this, cx| {
            let paths = match rx.await {
                Ok(Ok(Some(paths))) => paths,
                _ => Vec::new(),
            };

            for path in paths {
                let file = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());

                if let Some(refusal) = crate::asset_import::refusal(&path, &file) {
                    let why = refusal.reason();
                    this.update_in(cx, |_, window, cx| asset_failed(&file, why, window, cx))
                        .ok();
                    continue;
                }

                let max_bytes = crate::asset_import::max_bytes(&file);
                let src = path.clone();
                let staged = cx
                    .background_executor()
                    .spawn(async move { assets::stage(&src, max_bytes) })
                    .await;

                this.update_in(cx, |_, window, cx| {
                    match staged.and_then(|staged| crate::asset_import::commit(staged, cx)) {
                        Ok(_) => {}
                        Err(e) => {
                            log::warn!("assets: adding {}: {e}", path.display());
                            asset_failed(&file, e.into(), window, cx);
                        }
                    }
                    cx.notify();
                })
                .ok();
            }

            drop(adding);
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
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

    fn preset_row(&self, preset: Preset, live: bool, cx: &mut Context<Self>) -> AnyElement {
        let is_primary = self.primary_layout.as_deref() == Some(preset.name.as_str());
        let is_mini = self.mini_layout.as_deref() == Some(preset.name.as_str());
        let name = preset.name.clone();
        div()
            .id(ElementId::Name(format!("preset-row:{name}").into()))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(SharedString::from(preset.name.clone())),
            )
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
            .child(small_button(
                rox_i18n::t!("workspace-dialog-apply"),
                icons::CHECK,
                !live,
                {
                    let name = name.clone();
                    cx.listener(move |this, _, _, cx| this.apply_preset(&name, cx))
                },
            ))
            .child(small_button(
                rox_i18n::t!("workspace-dialog-export"),
                icons::UPLOAD,
                false,
                {
                    let name = name.clone();
                    cx.listener(move |this, _, _, cx| this.export_preset(&name, cx))
                },
            ))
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
            }))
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

    fn overwrite_preset(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(workspace) = self.workspace.upgrade() {
            let dump = workspace.read(cx).dock().read(cx).dump(cx);
            if let Ok(dump) = serde_json::to_value(dump) {
                let size = self.workspace_window_size(cx);
                Settings::update(move |s| {
                    if let Some(existing) =
                        s.look.bundle.layouts.iter_mut().find(|l| l.name == name)
                    {
                        existing.dump = dump;
                        existing.size = size;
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

    fn delete_preset(&mut self, name: &str, cx: &mut Context<Self>) {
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

    /// A split yes also takes Enter away: a question gets a click.
    fn splits_yes(&self, pending: &Pending) -> bool {
        match pending {
            // Unapproved code splits an apply, and so does any look with
            // shaders.
            Pending::ApplyWorkspace { card, .. } => card.splits_apply(),
            Pending::ExportWorkspace { .. } => true,
            // Only with imported rows to tell apart; otherwise "none" and "all"
            // are one answer.
            Pending::ClearListens => self.listens().imported > 0,
            _ => false,
        }
    }

    /// Read off the storage walk: every path here starts from a row that walk
    /// drew.
    fn listens(&self) -> rox_library::listens::Tally {
        self.storage.as_ref().map(|s| s.listens).unwrap_or_default()
    }

    /// Escape backs out. Enter takes the yes, except where it splits and on a
    /// destructive confirm, where it backs out too.
    fn confirm_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pending) = self.pending.as_ref() else {
            return false;
        };
        if event.keystroke.modifiers.modified() {
            return false;
        }
        match event.keystroke.key.as_str() {
            "escape" => {
                self.pending = None;
                cx.notify();
                true
            }
            // Only while the dialog itself holds focus: Enter on a focused
            // Cancel must not mean yes.
            "enter" if self.dialog_focus.is_focused(window) => {
                if pending.destructive() {
                    self.pending = None;
                    cx.notify();
                    return true;
                }

                if self.splits_yes(pending) {
                    return false;
                }
                self.confirm_pending(Yes::First, window, cx);
                true
            }
            _ => false,
        }
    }

    /// A scrim occludes the page; only the buttons, Enter and Escape close it,
    /// no click-away.
    pub(crate) fn confirm_overlay(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        // An apply reads out who made the look, what it is, and any unapproved
        // shader code.
        let card = match self.pending.as_ref()? {
            Pending::ApplyWorkspace { card, .. } => Some(card),
            _ => None,
        };
        let shaders = card.and_then(|card| card.shader_line());
        let screen = card.and_then(|card| card.screen_shader.clone());
        // A plugin's card draws its own words, as every host of it does.
        let plugin = match self.pending.as_ref()? {
            Pending::EnablePlugin(card) => Some(card),
            _ => None,
        };
        // What a renderer's signals offer would add, a line each.
        let signals = match self.pending.as_ref()? {
            Pending::AddSignals { words, .. } => words.clone(),
            _ => Vec::new(),
        };
        let offer = matches!(self.pending.as_ref()?, Pending::AddSignals { .. });
        let split = self.splits_yes(self.pending.as_ref()?);
        let destructive = self.pending.as_ref()?.destructive();
        // The shader list and the hotkey line need the room.
        let width = if plugin.is_some() {
            crate::enable_card::WIDTH
        } else if split || screen.is_some() {
            380.
        } else {
            320.
        };
        let listens = self.listens();
        let (title, body, confirm, second): (
            SharedString,
            SharedString,
            SharedString,
            Option<SharedString>,
        ) = match self.pending.as_ref()? {
            Pending::OverwritePreset(name) => (
                rox_i18n::t!("workspace-dialog-overwrite-title", name = name.as_str()),
                rox_i18n::t!("workspace-layout-overwrite-body"),
                rox_i18n::t!("workspace-dialog-overwrite"),
                None,
            ),
            Pending::OverwriteWorkspace(name) => (
                rox_i18n::t!(
                    "settings-confirm-overwrite-workspace-title",
                    name = name.as_str()
                ),
                rox_i18n::t!("settings-confirm-overwrite-workspace-body"),
                rox_i18n::t!("workspace-dialog-overwrite"),
                None,
            ),
            Pending::ApplyWorkspace {
                card,
                imported: true,
            } => (
                rox_i18n::t!("workspace-apply-imported-title", name = card.name.as_str()),
                rox_i18n::t!("settings-confirm-apply-imported-body"),
                apply_yes(split),
                apply_second_yes(split, shaders.is_some()),
            ),
            Pending::ApplyWorkspace { card, .. } => (
                rox_i18n::t!("workspace-dialog-apply-title", name = card.name.as_str()),
                rox_i18n::t!("settings-confirm-apply-body"),
                apply_yes(split),
                apply_second_yes(split, shaders.is_some()),
            ),
            Pending::ClearEmbeddings(model) => (
                rox_i18n::t!(
                    "settings-confirm-clear-embeddings-title",
                    model = model.as_str()
                ),
                rox_i18n::t!("settings-confirm-clear-embeddings-body"),
                rox_i18n::t!("settings-confirm-clear"),
                None,
            ),
            Pending::ClearMeasuredBpm => (
                rox_i18n::t!("settings-confirm-clear-measured-bpm-title"),
                rox_i18n::t!("settings-confirm-clear-measured-bpm-body"),
                rox_i18n::t!("settings-confirm-clear"),
                None,
            ),
            Pending::ClearListens if split => (
                rox_i18n::t!("listens-clear-title"),
                rox_i18n::t!(
                    "listens-clear-body",
                    imported = listens.imported,
                    total = listens.total
                ),
                rox_i18n::t!("listens-clear-imported"),
                Some(rox_i18n::t!("listens-clear-everything")),
            ),
            Pending::RemoveSubsonic(id) => (
                rox_i18n::t!(
                    "settings-confirm-remove-subsonic-title",
                    name = self.subsonic_label(*id, cx).to_string()
                ),
                rox_i18n::t!("settings-confirm-remove-subsonic-body"),
                rox_i18n::t!("settings-common-remove"),
                None,
            ),
            Pending::EnablePlugin(card) => (
                card.title(),
                SharedString::default(),
                rox_i18n::t!("settings-plugins-switch-on"),
                None,
            ),
            Pending::AddSignals { name, .. } => (
                rox_i18n::t!("canvas-target-signals-title", name = name.as_str()),
                rox_i18n::t!("canvas-target-signals-body"),
                rox_i18n::t!("canvas-target-signals-confirm"),
                None,
            ),
            Pending::ExportWorkspace { name, .. } => (
                rox_i18n::t!("previews-export-title", name = name.as_str()),
                rox_i18n::t!("previews-export-body"),
                rox_i18n::t!("previews-export-plain"),
                Some(rox_i18n::t!("previews-export-capture")),
            ),
            Pending::RemovePlugin(id) => (
                rox_i18n::t!("settings-plugins-remove-title", name = self.plugin_name(id)),
                match self.plugin_folder_present(id) {
                    // A renderer has no tracks or collections to lose.
                    true if self.plugin_is_renderer(id) && self.plugin_is_package(id) => {
                        rox_i18n::t!("settings-plugins-remove-renderer-package-body")
                    }
                    true if self.plugin_is_renderer(id) => {
                        rox_i18n::t!("settings-plugins-remove-renderer-body")
                    }
                    true if self.plugin_is_package(id) => {
                        rox_i18n::t!("settings-plugins-remove-package-body")
                    }
                    true => rox_i18n::t!("settings-plugins-remove-body"),
                    false => rox_i18n::t!("settings-plugins-remove-body-missing"),
                },
                rox_i18n::t!("settings-common-remove"),
                None,
            ),
            Pending::RemoveFolder(folder) => (
                rox_i18n::t!(
                    "workspace-dialog-remove-title",
                    name = folder.to_string_lossy().into_owned()
                ),
                rox_i18n::t!("settings-library-remove-folder-body"),
                rox_i18n::t!("settings-common-remove"),
                None,
            ),
            Pending::RemoveStation { name, .. } => (
                rox_i18n::t!("workspace-dialog-remove-title", name = name.as_str()),
                rox_i18n::t!("stations-remove-body", count = 1),
                rox_i18n::t!("settings-common-remove"),
                None,
            ),
            Pending::DeleteWorkspace(name) => (
                rox_i18n::t!("workspace-dialog-delete-title", name = name.as_str()),
                rox_i18n::t!("settings-confirm-delete-workspace-body"),
                rox_i18n::t!("settings-common-delete"),
                None,
            ),
            Pending::DeletePreset(name) => (
                rox_i18n::t!("workspace-dialog-delete-title", name = name.as_str()),
                rox_i18n::t!("settings-confirm-delete-layout-body"),
                rox_i18n::t!("settings-common-delete"),
                None,
            ),
            Pending::DeletePanelPreset { name, .. } => (
                rox_i18n::t!("workspace-dialog-delete-title", name = name.as_str()),
                rox_i18n::t!("settings-confirm-delete-panel-preset-body"),
                rox_i18n::t!("settings-common-delete"),
                None,
            ),
            Pending::RemoveAsset { file, .. } => (
                rox_i18n::t!("workspace-dialog-delete-title", name = file.as_str()),
                rox_i18n::t!("settings-confirm-delete-asset-body"),
                rox_i18n::t!("settings-common-delete"),
                None,
            ),
            Pending::DeleteDictionary(dictionary) => (
                rox_i18n::t!("workspace-dialog-delete-title", name = dictionary.label),
                rox_i18n::t!(
                    "settings-dictionary-delete-body",
                    size = human_size(dictionary.bytes)
                ),
                rox_i18n::t!("settings-common-delete"),
                None,
            ),
            Pending::DeleteModel(model) => (
                rox_i18n::t!("workspace-dialog-delete-title", name = model.label),
                rox_i18n::t!(
                    "settings-mlmodels-delete-body",
                    size = human_size(model.weights.as_ref().map_or(0, |w| w.bytes))
                ),
                rox_i18n::t!("settings-common-delete"),
                None,
            ),
            Pending::ClearListens => (
                rox_i18n::t!("listens-clear-title"),
                rox_i18n::t!(
                    "listens-clear-body-plain",
                    listens = rox_i18n::t!("listens-count", count = listens.total).to_string()
                ),
                rox_i18n::t!("settings-confirm-clear"),
                None,
            ),
        };
        let line = |text: SharedString| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(text)
        };
        // Take focus unless it's already inside, or Tab through the buttons
        // would snap back each frame.
        if !self.dialog_focus.contains_focused(window, cx) {
            window.focus(&self.dialog_focus);
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .track_focus(&self.dialog_focus)
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                    if this.confirm_key(event, window, cx) {
                        cx.stop_propagation();
                    }
                }))
                .p(tokens::SPACE_MD)
                .bg(gpui::rgba(0x00000066))
                .child(
                    dialog_card(
                        "settings-confirm-body",
                        match plugin {
                            Some(card) => card.body(),
                            None => div()
                                .flex()
                                .flex_col()
                                .gap(tokens::SPACE_MD)
                                .child(div().child(title))
                                .children(card.and_then(|card| card.byline.clone()).map(line))
                                .children(card.and_then(|card| card.description.clone()).map(line))
                                .children(card.and_then(|card| {
                                    crate::previews::Strip::new(card.previews.clone())
                                }))
                                .children(
                                    card.map(|card| card.requires.clone())
                                        .unwrap_or_default()
                                        .into_iter()
                                        .map(line),
                                )
                                .children(card.and_then(|card| card.heavy.clone()).map(line))
                                .children(
                                    card.into_iter()
                                        .flat_map(|card| card.weight.iter().cloned())
                                        .map(line),
                                )
                                .child(line(body))
                                .children(signals.into_iter().map(|word| line(word.into())))
                                .children(self.export_both_row(cx))
                                // A screen shader covers the window, so say so before the
                                // apply, with the way back off.
                                .children(screen.clone().map(line))
                                .children(screen.map(|_| {
                                    kbd_line([
                                        Seg::Text(rox_i18n::t!(
                                            "workspace-screen-shader-hint-before"
                                        )),
                                        Seg::Key(chord("Shift+X")),
                                        Seg::Text(rox_i18n::t!("workspace-hint-or")),
                                        Seg::Key(rox_i18n::t!("menu-window")),
                                        Seg::Text(rox_i18n::t!("workspace-hint-then")),
                                        Seg::Key(rox_i18n::t!("menu-overlay-shader")),
                                    ])
                                    .text_xs()
                                }))
                                .children(shaders.clone().map(line))
                                // Shaders from a look are somebody else's code, so the
                                // yes that runs them says so. Only an apply's split is
                                // about shaders.
                                .children((split && card.is_some()).then(|| {
                                    line(if shaders.is_some() {
                                        rox_i18n::t!("workspace-apply-shaders-approve-body")
                                    } else {
                                        rox_i18n::t!("workspace-apply-shaders-plain-body")
                                    })
                                })),
                        },
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .justify_end()
                            .gap(tokens::SPACE_SM)
                            .child(dialog_button(
                                match offer {
                                    true => rox_i18n::t!("canvas-target-signals-not-now"),
                                    false => rox_i18n::t!("workspace-dialog-cancel"),
                                },
                                destructive,
                                cx.listener(|this, _, _, cx| {
                                    this.pending = None;
                                    cx.notify();
                                }),
                            ))
                            .child(dialog_button(
                                confirm,
                                !split && !destructive,
                                cx.listener(|this, _, window, cx| {
                                    this.confirm_pending(Yes::First, window, cx)
                                }),
                            ))
                            .children(second.map(|label| {
                                dialog_button(
                                    label,
                                    !destructive,
                                    cx.listener(|this, _, window, cx| {
                                        this.confirm_pending(Yes::Second, window, cx)
                                    }),
                                )
                            })),
                    )
                    .w(px(width)),
                ),
        )
    }

    /// On an apply, `Yes::Second` approves the bundle's shaders, the only write
    /// to the approved list on this path. On a listens clear it widens the
    /// delete to the whole record.
    fn confirm_pending(&mut self, yes: Yes, window: &mut Window, cx: &mut Context<Self>) {
        match self.pending.take() {
            Some(Pending::OverwritePreset(name)) => self.overwrite_preset(name, window, cx),
            Some(Pending::OverwriteWorkspace(name)) => self.overwrite_workspace(name, window, cx),
            Some(Pending::ApplyWorkspace { card, .. }) => {
                let shaders = match yes {
                    Yes::Second => ApplyShaders::Wear,
                    Yes::First => ApplyShaders::Skip,
                };
                if shaders == ApplyShaders::Wear {
                    card.approve_shaders();
                }
                self.apply_workspace(&card.name, shaders, window, cx);
            }
            Some(Pending::ClearEmbeddings(model)) => self.clear_embeddings(&model, cx),
            Some(Pending::ClearMeasuredBpm) => self.clear_measured_bpm(cx),
            Some(Pending::RemoveSubsonic(id)) => self.remove_subsonic(id, cx),
            Some(Pending::EnablePlugin(card)) => self.confirm_enable_plugin(card, cx),
            Some(Pending::AddSignals { id, .. }) => self.add_renderer_signals(&id, cx),
            Some(Pending::RemovePlugin(id)) => self.remove_plugin(id, cx),
            Some(Pending::RemoveFolder(folder)) => {
                self.library
                    .update(cx, |library, cx| library.remove_root(&folder, cx));
            }
            Some(Pending::RemoveStation { url, .. }) => self.remove_station(&url, cx),
            Some(Pending::DeleteWorkspace(name)) => self.delete_workspace(&name, cx),
            Some(Pending::ExportWorkspace {
                name,
                both,
                light,
                dark,
            }) => {
                let capture = matches!(yes, Yes::Second).then(|| Capture {
                    both,
                    light: light.read(cx).value().to_string(),
                    dark: dark.read(cx).value().to_string(),
                });
                self.export_workspace_to(&name, capture, window, cx)
            }
            Some(Pending::DeletePreset(name)) => self.delete_preset(&name, cx),
            Some(Pending::DeletePanelPreset { scope, name }) => {
                rox_core::settings::panel_presets::remove_from(scope, &name);
                cx.notify();
            }
            Some(Pending::RemoveAsset { id, .. }) => {
                assets::remove(&id);
                cx.notify();
            }
            Some(Pending::DeleteDictionary(dictionary)) => self.delete_dictionary(dictionary, cx),
            Some(Pending::DeleteModel(model)) => self.delete_model(model, cx),
            Some(Pending::ClearListens) => {
                // The first yes means imported only where the dialog offered
                // both.
                let split = self.listens().imported > 0;
                self.clear_listens(
                    match yes {
                        Yes::First if split => rox_library::listens::Clear::Imported,
                        _ => rox_library::listens::Clear::Everything,
                    },
                    cx,
                );
            }
            None => {}
        }
    }

    fn export_preset(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(preset) = rox_core::settings::layouts::resolve(&Settings::load(), name) else {
            return;
        };
        // Denoise on export too: presets saved before the store-time pass still
        // carry widened f64 tails.
        let mut dump = preset.dump;
        crate::workspace::denoise_f32(&mut dump);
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
            let Some(dump) = std::fs::read_to_string(&path)
                .ok()
                .and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok())
                .filter(|value| serde_json::from_value::<DockAreaState>(value.clone()).is_ok())
            else {
                return;
            };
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

    /// Panel config like the library's columns only reaches disk on the next
    /// dump, so flush before a workspace save.
    fn flush_workspace_layout(&self, cx: &mut Context<Self>) {
        let ws = self.workspace.clone();
        let _ = self.workspace_window.update(cx, |_, window, cx| {
            if let Some(ws) = ws.upgrade() {
                ws.update(cx, |this, cx| this.persist(window, cx));
            }
        });
    }

    fn save_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.workspace_name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.flush_workspace_layout(cx);
        if crate::workspaces::path_for(&name).exists() {
            self.pending = Some(Pending::OverwriteWorkspace(name));
            cx.notify();
            return;
        }
        crate::workspaces::store(&crate::workspaces::snapshot(&name, &Settings::load()));
        self.workspace_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.workspace_authors = crate::workspaces::saved_authors();
        cx.notify();
    }

    fn overwrite_workspace(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.flush_workspace_layout(cx);
        // Written back to the same file, keeping the card it already had.
        crate::workspaces::store(&crate::workspaces::snapshot(&name, &Settings::load()));
        self.workspace_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.workspace_authors = crate::workspaces::saved_authors();
        // Re-read a card open on the replaced workspace.
        let reopen = self
            .workspace_card
            .as_ref()
            .filter(|card| card.name == name)
            .map(|card| card.name.clone());
        if let Some(name) = reopen {
            self.workspace_card = None;
            self.toggle_workspace_card(&name, false, window, cx);
        }
        cx.notify();
    }

    fn delete_workspace(&mut self, name: &str, cx: &mut Context<Self>) {
        let removed = crate::workspaces::remove(name);
        crate::catalog::forget(&removed, cx);

        if self
            .workspace_card
            .as_ref()
            .is_some_and(|card| card.name == name)
        {
            self.workspace_card = None;
        }
        self.workspace_authors = crate::workspaces::saved_authors();
        cx.notify();
    }

    /// Where a screenshot can be taken, the export asks first whether to add
    /// one. Otherwise it goes straight to the save prompt.
    fn export_workspace(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        // A capture is of the window as it is, so it's offered only for the
        // look that's showing.
        let can = crate::previews::can_capture()
            && rox_panel_api::windows::front_workspace(cx).is_some()
            && Settings::load().look.bundle.name == name;
        if can {
            let caption = |window: &mut Window, cx: &mut Context<Self>| {
                cx.new(|cx| {
                    InputState::new(window, cx).placeholder_key(
                        "previews-export-caption-placeholder",
                        window,
                        cx,
                    )
                })
            };
            self.pending = Some(Pending::ExportWorkspace {
                name: name.to_string(),
                both: false,
                light: caption(window, cx),
                dark: caption(window, cx),
            });
            cx.notify();
            return;
        }

        self.export_workspace_to(name, None, window, cx);
    }

    /// The export confirm's switch for a second screenshot in the other theme,
    /// and a caption for each picture it would take.
    fn export_both_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        let Some(Pending::ExportWorkspace {
            both, light, dark, ..
        }) = self.pending.as_ref()
        else {
            return None;
        };

        let now = crate::previews::current_theme();
        let caption = |theme: rox_package::preview::Theme, input: &Entity<InputState>| {
            let label = match theme {
                rox_package::preview::Theme::Light => "previews-export-caption-light",
                rox_package::preview::Theme::Dark => "previews-export-caption-dark",
            };
            (*both || theme == now).then(|| {
                panel::setting_row(
                    rox_i18n::t!(label),
                    None,
                    Input::new(input).small().w(px(200.)),
                )
            })
        };

        Some(
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_SM)
                .child(panel::setting_row(
                    rox_i18n::t!("previews-export-both"),
                    None,
                    panel::toggle(
                        *both,
                        |this: &mut Self, on, cx| {
                            if let Some(Pending::ExportWorkspace { both, .. }) =
                                this.pending.as_mut()
                            {
                                *both = on;
                            }
                            cx.notify();
                        },
                        cx,
                    ),
                ))
                .children(caption(rox_package::preview::Theme::Light, light))
                .children(caption(rox_package::preview::Theme::Dark, dark)),
        )
    }

    /// A saved workspace exports as its archive, byte for byte, so a shared
    /// file and a saved one are the same file. With `capture` the front
    /// window is captured after the save prompt answers, and the file is
    /// packed fresh with the screenshots in its card. Past
    /// [`EXPORT_SIZE_WARN`] that goes to the log, never a cap (ADR 23).
    fn export_workspace_to(
        &mut self,
        name: &str,
        capture: Option<Capture>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, origin)) = crate::workspaces::resolve_with_origin(name) else {
            return;
        };
        let toast_on = window.window_handle();
        let home = dirs::home_dir().unwrap_or_default();
        let file = format!(
            "{}.{}",
            rox_core::settings::safe_file_stem(name, "workspace"),
            rox_core::settings::roxw::EXT
        );
        let label = name.to_string();
        let rx = rox_core::desktop::prompt_for_new_path(
            cx,
            "settings workspace: export workspace",
            &home,
            Some(file.as_str()),
        );
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = rx.await else {
                return;
            };

            let pictures = match capture {
                Some(capture) => {
                    let taking = cx.update(|cx| crate::previews::capture_look(capture.both, cx));
                    let taken = match taking {
                        Ok(task) => task.await,
                        Err(e) => Err(e.to_string()),
                    };
                    match taken {
                        Ok(pictures) => capture.caption(pictures),
                        Err(e) => {
                            log::warn!("workspace {label:?}: capturing a preview: {e}");
                            let toast = rox_panel_api::toast::Toast::new(panel::Tone::Bad, e)
                                .title(rox_i18n::t!("previews-export-failed"));
                            cx.update(|cx| toast.post(toast_on, cx)).ok();
                            return;
                        }
                    }
                }
                None => Vec::new(),
            };
            let count = pictures.len();

            let target = path.clone();
            let exporting = {
                let label = label.clone();
                cx.background_executor().spawn(async move {
                    crate::workspaces::export_to(&label, &origin, &target, pictures)
                })
            };
            let written = match exporting.await {
                Ok(written) => written,
                Err(e) => {
                    log::warn!("workspace {label:?}: exporting to {}: {e}", path.display());
                    return;
                }
            };
            if count > 0 {
                let toast = rox_panel_api::toast::Toast::new(
                    panel::Tone::Good,
                    rox_i18n::t!("previews-exported", name = label.as_str(), count = count as u64),
                );
                cx.update(|cx| toast.post(toast_on, cx)).ok();
            }
            if written > EXPORT_SIZE_WARN {
                log::warn!(
                    "workspace {label:?}: exported at {:.1} MiB, heavier than a look usually runs. Its assets ride inside the archive.",
                    written as f64 / (1024.0 * 1024.0)
                );
            }
        })
        .detach();
    }

    /// Deduped so an import never shadows an existing workspace. A bundle with
    /// unapproved shaders opens the apply confirm on the way in, so its code
    /// gets read out at import; backing out leaves it saved and unapproved.
    fn import_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "settings workspace: import workspace",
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
            let imported = crate::workspaces::import_file(&path);
            this.update_in(cx, |this, window, cx| {
                let bundle = match imported {
                    Ok(bundle) => bundle,
                    Err(e) => {
                        log::warn!("workspace: importing {}: {e}", path.display());
                        let file = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        rox_panel_api::toast::Toast::new(rox_panel_api::panel::Tone::Bad, e)
                            .title(rox_i18n::t!(
                                "settings-workspace-import-failed",
                                file = file
                            ))
                            .show(window, cx);
                        return;
                    }
                };
                this.pending = Some(Pending::ApplyWorkspace {
                    card: crate::workspaces::ApplyCard::of(&bundle),
                    imported: true,
                });
                this.workspace_authors = crate::workspaces::saved_authors();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn apply_workspace(
        &mut self,
        name: &str,
        shaders: ApplyShaders,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((bundle, origin)) = crate::workspaces::resolve_with_origin(name) else {
            return;
        };
        // The workspace's own apply strips its copy too; this one feeds the
        // no-dock fallback and the editor copy.
        let bundle = match shaders {
            ApplyShaders::Wear => bundle,
            ApplyShaders::Skip => crate::workspaces::without_shaders(&bundle),
        };
        let workspace = self.workspace.clone();
        let name = name.to_string();
        // None when there's no workspace window to apply in, otherwise
        // whether its apply went ahead.
        let applied = self
            .workspace_window
            .update(cx, |_, window, cx| {
                workspace.upgrade().map(|workspace| {
                    workspace.update(cx, |workspace, cx| {
                        workspace.apply_workspace(
                            &name,
                            shaders,
                            crate::workspace::ShaderNotice::Told,
                            window,
                            cx,
                        )
                    })
                })
            })
            .ok()
            .flatten();
        match applied {
            // The workspace window said why in its own toast.
            Some(false) => return,
            Some(true) => {}
            // The workspace window can be gone; the look still applies, with
            // no dock to swap.
            None => {
                if let Err(e) = crate::workspaces::swap_in_files(&bundle, &origin) {
                    log::warn!("workspace: applying {name:?}: {e}");
                    rox_panel_api::toast::Toast::new(rox_panel_api::panel::Tone::Bad, e)
                        .title(rox_i18n::t!("settings-workspace-apply-failed", name = name))
                        .show(window, cx);
                    return;
                }
                crate::workspaces::apply_look(&bundle, cx);
            }
        }
        self.mirror_look(&bundle, window, cx);
    }

    /// The applied look into the editor. The apply may have flipped the
    /// theme side.
    fn mirror_look(
        &mut self,
        bundle: &rox_core::settings::WorkspaceBundle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor_mode = palette::mode();
        let mirrored = match self.editor_mode {
            palette::Mode::Dark => Palette::from_map(&bundle.palette_dark),
            palette::Mode::Light => Palette::from_map_over(Palette::light(), &bundle.palette_light),
        };
        self.apply_palette(mirrored, window, cx);
        let a = &bundle.appearance;
        self.surface_opacity = a.surface_opacity;
        self.backdrop_strength = a.backdrop_strength;
        self.frame = a.frame;
        self.keep_theme = a.keep_theme;
        self.rating_style = a.rating_style;
        self.primary_layout = bundle.primary_layout.clone();
        self.mini_layout = bundle.mini_layout.clone();
        cx.notify();
    }
}

fn asset_failed(file: &str, why: SharedString, window: &mut Window, cx: &mut App) {
    rox_panel_api::toast::Toast::new(rox_panel_api::panel::Tone::Bad, why)
        .title(rox_i18n::t!(
            "settings-workspace-assets-add-failed",
            file = file
        ))
        .show(window, cx);
}

/// The value wraps in its own column: a description runs as long as its author
/// wrote it.
fn card_readout_line(label: impl Into<SharedString>, value: String) -> Div {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(tokens::SPACE_MD)
        .text_xs()
        .child(
            div()
                .w(px(72.))
                .flex_none()
                .text_color(palette::text_muted())
                .child(label.into()),
        )
        .child(div().flex_1().min_w_0().child(SharedString::from(value)))
}

fn shipped_tag() -> Div {
    tag(rox_i18n::t!("settings-common-built-in"))
}

fn tag(text: SharedString) -> Div {
    div()
        .flex_none()
        .px(tokens::SPACE_SM)
        .py(px(2.))
        .text_xs()
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .text_color(palette::text_muted())
        .child(text)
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

#[cfg(test)]
mod tests {
    use super::*;
    use rox_package::preview::{CAPTION_MAX, Preview, Theme};

    fn taken(theme: Option<Theme>) -> (Preview, Vec<u8>) {
        let preview = Preview {
            file: "previews/shot.png".into(),
            theme,
            ..Preview::default()
        };
        (preview, Vec::new())
    }

    #[test]
    fn each_picture_takes_the_caption_typed_for_its_theme() {
        let capture = Capture {
            both: true,
            light: "  A sunny\nmorning  ".into(),
            dark: "x".repeat(CAPTION_MAX + 20),
        };

        let pictures = capture.caption(vec![
            taken(Some(Theme::Light)),
            taken(Some(Theme::Dark)),
            taken(None),
        ]);

        assert_eq!(pictures[0].0.caption, "A sunny morning");
        assert!(pictures[1].0.caption.chars().count() <= CAPTION_MAX);
        assert!(pictures[1].0.caption.ends_with("..."));
        assert!(pictures[2].0.caption.is_empty());
    }
}
