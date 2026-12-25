use super::*;

use std::sync::atomic::{AtomicBool, Ordering};

use rox_core::settings::assets;
use rox_core::settings::{Asset, AssetKind, IconsView};
use rox_panel_kit::PlaceholderKey as _;

use super::asset_previews::Preview;

pub(crate) struct CardEditor {
    name: String,
    meta: WorkspaceMeta,
    fields: Option<Vec<Entity<InputState>>>,
}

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

const WORKSPACE_ROW: &str = "workspace-row";

const CARD_LABEL_WIDTH: Pixels = px(96.);
// Past this the fields run wider than anything typed into them.
const CARD_FORM_WIDTH: Pixels = px(640.);

const EXPORT_SIZE_WARN: u64 = 4 * 1024 * 1024;

struct Capture {
    both: bool,
    light: String,
    dark: String,
}

impl Capture {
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

/// An asset's picture in the list.
const ASSET_ICON: Pixels = px(24.);
const ASSET_TILE_MIN_W: Pixels = px(136.);
const ASSET_TILE_PAD: Pixels = px(4.);

/// How the tiles fill a page.
#[derive(Clone, Copy)]
struct AssetGrid {
    columns: usize,
    tile_w: Pixels,
    thumb_h: Pixels,
}

fn asset_grid(page_w: Pixels) -> AssetGrid {
    let gap = tokens::SPACE_SM;
    let columns = ((page_w + gap) / (ASSET_TILE_MIN_W + gap)).floor().max(1.);
    let tile_w = ((page_w - gap * (columns - 1.)) / columns).floor();

    let thumb_h = ((tile_w - ASSET_TILE_PAD * 2.) * (9. / 16.)).max(px(0.));
    AssetGrid {
        columns: columns as usize,
        tile_w,
        thumb_h: thumb_h.round(),
    }
}

/// A picture's size in pixels, or a font's family.
fn asset_detail(preview: &Preview) -> Option<SharedString> {
    match preview {
        Preview::Picture { size: [w, h], .. } => Some(rox_i18n::t!(
            "cover-inspector-pixels",
            width = w.to_string(),
            height = h.to_string()
        )),
        Preview::Font { family } => Some(family.clone()),
        Preview::Pending | Preview::Failed => None,
    }
}

/// The caller gives it its width.
fn asset_thumb(kind: AssetKind, preview: Preview, height: Pixels, sample: gpui::Rems) -> Div {
    let slot = div()
        .h(height)
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control());

    match preview {
        Preview::Picture { image, .. } => slot.child(
            gpui::img(image)
                .size_full()
                .object_fit(gpui::ObjectFit::Contain),
        ),
        Preview::Font { family } => slot
            .font_family(family)
            .text_size(sample)
            .text_color(palette::text())
            .child("Aa"),
        Preview::Pending => slot,
        Preview::Failed => {
            let icon = match kind {
                AssetKind::Font => icons::A_LARGE_SMALL,
                _ => icons::IMAGE,
            };
            slot.child(svg().path(icon).size_4().text_color(palette::text_faint()))
        }
    }
}

static ADDING_ASSETS: AtomicBool = AtomicBool::new(false);

struct AddingAssets;

impl Drop for AddingAssets {
    fn drop(&mut self) {
        ADDING_ASSETS.store(false, Ordering::Release);
    }
}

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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Yes {
    First,
    Second,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Enter {
    Swallow,
    Cancel,
    Pass,
    Confirm,
}

fn enter_on(pending: &Pending, splits: bool) -> Enter {
    match pending {
        Pending::EnablePlugin(_) => Enter::Swallow,
        Pending::ShowPlugin(_) | Pending::ShowWorkspace(_) => Enter::Cancel,
        _ if pending.destructive() => Enter::Cancel,
        _ if splits => Enter::Pass,
        _ => Enter::Confirm,
    }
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
    pub(crate) fn workspace_page(
        &self,
        q: &Query,
        page_w: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let live = self.workspace.upgrade().is_some();
        PageBody::new()
            .section(self.workspaces_section(q, live, page_w, window, cx))
            .section(self.assets_section(q, page_w, cx))
            .section(self.icons_section(q, cx))
    }

    fn workspaces_section(
        &self,
        q: &Query,
        live: bool,
        page_w: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Section {
        let fit = RowFit::new(page_w, window);
        let entries = crate::workspaces::all();

        let controls = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(name_field(
                &self.workspace_name,
                rox_i18n::t!("settings-workspace-name-placeholder"),
                window,
            ))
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
                                            let row =
                                                self.workspace_row(entry, live, fit, window, cx);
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
        fit: RowFit,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = entry.name.clone();
        let author = entry
            .author
            .clone()
            .or_else(|| self.workspace_authors.get(&name).cloned());
        let open = self
            .workspace_card
            .as_ref()
            .is_some_and(|card| card.name == name);
        let show_card = {
            let name = name.clone();
            cx.listener(move |this, _, _, cx| {
                this.pending = Some(Pending::ShowWorkspace(
                    crate::workspaces::ApplyCard::for_name(&name),
                ));
                cx.notify();
            })
        };

        // A shipped workspace has no Overwrite or trash, so its buttons fit with their labels.
        let fit = RowFit {
            tight: fit.tight && !entry.builtin,
        };

        /// The chevron and the gap after it.
        const CHEVRON: Pixels = px(22. + 8.);
        /// The gap and the info glyph after the name, which hold their room while hidden.
        const GLYPH: Pixels = px(4. + 12.);

        let byline = author.map(|author| rox_i18n::t!("workspace-byline-author", author = author));
        let measure =
            |text: SharedString, size| text_width(text, size, settings::app_font(), window);
        let text = measure(entry.title.clone(), BODY_TEXT) + GLYPH;
        let text = byline
            .clone()
            .map_or(text, |byline| text.max(measure(byline, SMALL_TEXT)));

        let title = row_name()
            .min_w(CHEVRON + fit.name_floor(text, window.rem_size()))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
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
                    .child(settings_ui::card_name(
                        ElementId::Name(format!("workspace-card-name:{name}").into()),
                        WORKSPACE_ROW,
                        entry.title.clone(),
                        rox_i18n::t!("settings-common-show-card"),
                        show_card,
                    ))
                    .when_some(byline, |d, byline| {
                        d.child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(byline),
                        )
                    }),
            );

        let actions = row_actions()
            .when(entry.builtin, |d| d.child(shipped_tag()))
            .when_some(
                entry
                    .path
                    .as_deref()
                    .and_then(crate::addons::workspace_mark),
                |d, update| {
                    d.child(tag(rox_i18n::t!("settings-workspace-from-addons")))
                        .when(update, |d| {
                            d.child(small_button(
                                rox_i18n::t!("settings-workspace-update-available"),
                                icons::DOWNLOAD,
                                false,
                                cx.listener(|_, _, _, cx| crate::addons_window::open_updates(cx)),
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
            .child(fit.export(format!("workspace-export:{name}"), {
                let name = name.clone();
                cx.listener(move |this, _, window, cx| this.export_workspace(&name, window, cx))
            }))
            .when(!entry.builtin, |d| {
                d.child(
                    button_pair()
                        .child(small_button(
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
                        })),
                )
            });

        table_row(ElementId::Name(
            format!("workspace-row:{}", entry.name).into(),
        ))
        .group(WORKSPACE_ROW)
        .child(title)
        .child(actions)
        .into_any_element()
    }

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

        let mut body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .pb(tokens::SPACE_SM)
            .pl(px(14.) + tokens::SPACE_XS * 2. + tokens::SPACE_SM);
        let source = card.meta.forked_from.as_ref().map(|source| {
            let name = crate::workspaces::display_title(&source.name);
            match source.author.trim() {
                "" => rox_i18n::t!("settings-workspace-card-forked", name = name),
                author => rox_i18n::t!(
                    "settings-workspace-card-forked-by",
                    name = name,
                    author = author.to_string()
                ),
            }
        });
        let dates = card_dates(&card.meta);

        match card.fields.as_ref() {
            Some(fields) => {
                let mut form = div()
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_SM)
                    .max_w(CARD_FORM_WIDTH)
                    .child(muted(rox_i18n::t!("settings-workspace-card-hint")));
                for ((label, _, _), input) in CARD_FIELDS.iter().zip(fields) {
                    form = form.child(card_field_row(rox_i18n::t!(*label), input));
                }

                // The save sits under the fields it writes, with what the card says on its own
                // beside it.
                let said = row_name()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .children(source.map(muted))
                    .children(dates.map(muted));
                form = form.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_y(tokens::SPACE_XS)
                        .pl(CARD_LABEL_WIDTH + tokens::SPACE_MD)
                        .child(said)
                        .child(row_actions().child(small_button(
                            rox_i18n::t!("settings-workspace-card-save"),
                            icons::CHECK,
                            false,
                            cx.listener(|this, _, _, cx| this.save_workspace_card(cx)),
                        ))),
                );

                return body.child(form).into_any_element();
            }

            None if card.meta.is_empty() => {
                body = body.child(muted(rox_i18n::t!("settings-workspace-card-empty")));
            }
            None => {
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

        body.children(source.map(muted))
            .children(dates.map(muted))
            .into_any_element()
    }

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

        bundle.name = card.name.clone();
        crate::workspaces::store(&bundle);
        if let Some(card) = self.workspace_card.as_mut() {
            card.meta = bundle.meta;
        }
        self.workspace_authors = crate::workspaces::saved_authors();
        cx.notify();
    }

    fn assets_section(&self, q: &Query, page_w: Pixels, cx: &mut Context<Self>) -> Section {
        let table = assets::all();
        let adding = ADDING_ASSETS.load(Ordering::Acquire);
        let dir = assets::dir();
        let view = self.asset_previews.read(cx).view;
        let shown = |asset: &Asset| ASSET_GROUPS.iter().any(|(kind, ..)| *kind == asset.kind);

        let add_label = if adding {
            rox_i18n::t!("settings-workspace-assets-adding")
        } else {
            rox_i18n::t!("settings-common-add")
        };
        let controls = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .items_center()
            .gap(tokens::SPACE_XS)
            .when(table.iter().any(shown), |controls| {
                controls.child(panel::choices_icons(
                    &[
                        (icons::ROWS_3, IconsView::List),
                        (icons::LAYOUT_GRID, IconsView::Grid),
                    ],
                    view,
                    |this: &mut Self, view, cx| {
                        this.asset_previews
                            .update(cx, |previews, cx| previews.set_view(view, cx));
                    },
                    cx,
                ))
            })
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
                        list = list.child(match view {
                            IconsView::List => div()
                                .flex()
                                .flex_col()
                                .children(group.iter().map(|asset| self.asset_row(asset, cx))),
                            IconsView::Grid => self.asset_tiles(&group, page_w, cx),
                        });
                    }

                    list.into_any_element()
                })
            },
        )
    }

    fn asset_row(&self, asset: &Asset, cx: &mut Context<Self>) -> AnyElement {
        let preview = self.asset_previews.read(cx).get(asset);
        let detail = asset_detail(&preview);

        div()
            .id(ElementId::Name(format!("asset-row:{}", asset.id).into()))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .child(
                asset_thumb(asset.kind, preview, ASSET_ICON, rems(0.75))
                    .flex_none()
                    .w(ASSET_ICON),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(SharedString::from(asset.file.clone())),
            )
            .children(detail.map(|detail| {
                div()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(detail)
            }))
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_core::fmt::fmt_bytes(asset.bytes)),
            )
            .child(self.asset_trash(asset, cx))
            .into_any_element()
    }

    fn asset_tile(&self, asset: &Asset, grid: AssetGrid, cx: &mut Context<Self>) -> AnyElement {
        let preview = self.asset_previews.read(cx).get(asset);
        let detail = asset_detail(&preview);
        let file = SharedString::from(asset.file.clone());

        div()
            .id(ElementId::Name(format!("asset-tile:{}", asset.id).into()))
            .flex_none()
            .w(grid.tile_w)
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .p(ASSET_TILE_PAD)
            .rounded(tokens::RADIUS)
            .text_xs()
            .hover(|tile| tile.bg(palette::bg_menu_hover()))
            .child(asset_thumb(asset.kind, preview, grid.thumb_h, rems(2.)).w_full())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .child(
                        div()
                            .id("name")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(file.clone())
                            .tooltip(move |window, cx| {
                                gpui_component::tooltip::Tooltip::new(file.clone())
                                    .build(window, cx)
                            }),
                    )
                    .child(self.asset_trash(asset, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(tokens::SPACE_XS)
                    .text_color(palette::text_muted())
                    .child(div().flex_1().min_w_0().truncate().children(detail))
                    .child(
                        div()
                            .flex_none()
                            .child(rox_core::fmt::fmt_bytes(asset.bytes)),
                    ),
            )
            .into_any_element()
    }

    fn asset_tiles(&self, group: &[&Asset], page_w: Pixels, cx: &mut Context<Self>) -> Div {
        let grid = asset_grid(page_w);

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .children(group.chunks(grid.columns).map(|row| {
                div()
                    .flex()
                    .flex_row()
                    .gap(tokens::SPACE_SM)
                    .children(row.iter().map(|asset| self.asset_tile(asset, grid, cx)))
            }))
    }

    fn asset_trash(&self, asset: &Asset, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, file) = (asset.id.clone(), asset.file.clone());

        icon_button(
            icons::TRASH,
            false,
            cx.listener(move |this, _, _, cx| {
                this.pending = Some(Pending::RemoveAsset {
                    id: id.clone(),
                    file: file.clone(),
                });
                cx.notify();
            }),
        )
        .keyed(SharedString::from(format!("asset-trash-{}", asset.id)))
    }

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

    fn splits_yes(&self, pending: &Pending) -> bool {
        match pending {
            Pending::ApplyWorkspace { card, .. } => card.splits_apply(),
            Pending::ExportWorkspace { .. } => true,
            Pending::ClearListens => self.listens().imported > 0,
            _ => false,
        }
    }

    fn listens(&self) -> rox_library::listens::Tally {
        self.storage.as_ref().map(|s| s.listens).unwrap_or_default()
    }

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

            "enter" => {
                let does = enter_on(pending, self.splits_yes(pending));
                // Only while the dialog holds focus: Enter on a focused Cancel must not mean yes.
                if does != Enter::Swallow && !self.dialog_focus.is_focused(window) {
                    return false;
                }

                match does {
                    Enter::Swallow => true,

                    Enter::Cancel => {
                        self.pending = None;
                        cx.notify();
                        true
                    }

                    Enter::Pass => false,

                    Enter::Confirm => {
                        self.confirm_pending(Yes::First, window, cx);
                        true
                    }
                }
            }

            _ => false,
        }
    }

    pub(crate) fn confirm_overlay(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let card = match self.pending.as_ref()? {
            Pending::ApplyWorkspace { card, .. } | Pending::ShowWorkspace(card) => Some(card),
            _ => None,
        };
        let shaders = card.and_then(|card| card.shader_line());

        let plugin = match self.pending.as_ref()? {
            Pending::EnablePlugin(card) | Pending::ShowPlugin(card) => Some(card),
            _ => None,
        };
        let shown = matches!(
            self.pending.as_ref()?,
            Pending::ShowPlugin(_) | Pending::ShowWorkspace(_)
        );

        let lines: Vec<SharedString> = match self.pending.as_ref()? {
            Pending::AddSignals { words, .. } => {
                words.iter().map(|word| word.clone().into()).collect()
            }

            Pending::ApplyOrder { kind, reach, .. } => vec![
                rox_i18n::t!(
                    "order-apply-kind",
                    kind = saved_orders::kind_label(*kind).to_string()
                ),
                rox_i18n::t!("order-apply-open", count = reach.open),
                rox_i18n::t!("order-apply-stored", count = reach.stored),
            ],

            _ => Vec::new(),
        };
        let offer = matches!(self.pending.as_ref()?, Pending::AddSignals { .. });
        let split = self.splits_yes(self.pending.as_ref()?);
        let destructive = self.pending.as_ref()?.destructive();

        let width = if plugin.is_some() {
            crate::enable_card::WIDTH
        } else if card.is_some() {
            crate::package_card::WIDTH
        } else if split {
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
            Pending::ApplyWorkspace { imported: true, .. } => (
                SharedString::default(),
                rox_i18n::t!("settings-confirm-apply-imported-body"),
                apply_yes(split),
                apply_second_yes(split, shaders.is_some()),
            ),
            Pending::ApplyWorkspace { .. } => (
                SharedString::default(),
                rox_i18n::t!("settings-confirm-apply-body"),
                apply_yes(split),
                apply_second_yes(split, shaders.is_some()),
            ),
            Pending::ShowWorkspace(_) => (
                SharedString::default(),
                SharedString::default(),
                SharedString::default(),
                None,
            ),
            Pending::ShowPlugin(card) => (
                card.title(),
                SharedString::default(),
                SharedString::default(),
                None,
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
            Pending::RemovePlugin(kind, id) => (
                rox_i18n::t!(
                    "settings-plugins-remove-title",
                    name = self.plugin_name(*kind, id)
                ),
                match self.plugin_folder_present(*kind, id) {
                    true => rox_i18n::t!("settings-plugins-remove-body"),
                    false if *kind == rox_plugins::Kind::Renderer => {
                        rox_i18n::t!("settings-plugins-remove-renderer-body-missing")
                    }
                    false => rox_i18n::t!("settings-plugins-remove-body-missing"),
                },
                rox_i18n::t!("settings-common-remove"),
                None,
            ),
            Pending::UninstallPlugin {
                kind,
                id,
                package,
                data,
            } => {
                let body = match (kind, package) {
                    (rox_plugins::Kind::Renderer, true) => {
                        rox_i18n::t!("settings-plugins-uninstall-renderer-package-body")
                    }
                    (rox_plugins::Kind::Renderer, false) => {
                        rox_i18n::t!("settings-plugins-uninstall-renderer-body")
                    }
                    (rox_plugins::Kind::Plugin, true) => {
                        rox_i18n::t!("settings-plugins-uninstall-package-body")
                    }
                    (rox_plugins::Kind::Plugin, false) => {
                        rox_i18n::t!("settings-plugins-uninstall-body")
                    }
                };
                let body = match data {
                    Some(data) => {
                        let path = data.to_string_lossy().into_owned();
                        let kept = rox_i18n::t!("settings-plugins-uninstall-data", path = path);
                        SharedString::from(format!("{body} {kept}"))
                    }
                    None => body,
                };

                (
                    rox_i18n::t!(
                        "settings-plugins-uninstall-title",
                        name = self.plugin_name(*kind, id)
                    ),
                    body,
                    rox_i18n::t!("settings-plugins-uninstall"),
                    None,
                )
            }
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
            Pending::ApplyOrder { label, .. } => (
                rox_i18n::t!("order-apply-title", order = label.to_string()),
                rox_i18n::t!("order-apply-body"),
                rox_i18n::t!("order-apply-all"),
                None,
            ),
            Pending::DeleteOrder { name, by_hand, .. } => (
                rox_i18n::t!("workspace-dialog-delete-title", name = name.as_str()),
                match by_hand {
                    true => rox_i18n::t!("order-delete-by-hand-body"),

                    false => rox_i18n::t!("order-delete-body"),
                },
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
        // Take focus unless it's already inside, or Tab through the buttons snaps back each frame.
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
                        match (plugin, card) {
                            (Some(card), _) => card.body(),
                            (None, Some(card)) => crate::package_card::apply_body(
                                card,
                                crate::package_card::ApplyText {
                                    lead: (!shown).then_some(body),
                                    version: None,
                                    notes: None,
                                    acts: false,
                                },
                            ),
                            (None, None) => div()
                                .flex()
                                .flex_col()
                                .gap(tokens::SPACE_MD)
                                .child(div().child(title))
                                .child(line(body))
                                .children(lines.into_iter().map(line))
                                .children(self.export_both_row(cx)),
                        },
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .justify_end()
                            .gap(tokens::SPACE_SM)
                            .child(dialog_button(
                                match (shown, offer) {
                                    (true, _) => rox_i18n::t!("workspace-dialog-close"),
                                    (false, true) => rox_i18n::t!("canvas-target-signals-not-now"),
                                    (false, false) => rox_i18n::t!("workspace-dialog-cancel"),
                                },
                                shown || destructive,
                                cx.listener(|this, _, _, cx| {
                                    this.pending = None;
                                    cx.notify();
                                }),
                            ))
                            .children((!shown).then(|| {
                                let yes = cx.listener(|this, _, window, cx| {
                                    this.confirm_pending(Yes::First, window, cx)
                                });
                                match plugin {
                                    Some(card) => {
                                        crate::enable_card::switch_on_button(card.cautious(), yes)
                                    }
                                    None => dialog_button(confirm, !split && !destructive, yes),
                                }
                            }))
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

    /// On an apply, `Yes::Second` is this path's only write to the approved list.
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
            Some(Pending::RemovePlugin(kind, id)) => self.remove_plugin(kind, id, cx),
            Some(Pending::UninstallPlugin { kind, id, .. }) => self.uninstall_plugin(kind, id, cx),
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
            Some(Pending::ApplyOrder { kind, order, .. }) => {
                crate::workspace::order_all(kind, &order, cx);
                self.order_form.forget_reach();
                cx.notify();
            }
            Some(Pending::DeleteOrder { kind, name, .. }) => self.delete_order(kind, &name, cx),
            Some(Pending::ClearListens) => {
                let split = self.listens().imported > 0;
                self.clear_listens(
                    match yes {
                        Yes::First if split => rox_library::listens::Clear::Imported,
                        _ => rox_library::listens::Clear::Everything,
                    },
                    cx,
                );
            }
            Some(Pending::ShowPlugin(_) | Pending::ShowWorkspace(_)) | None => {}
        }
    }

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
        crate::workspaces::save_live(&name, cx);
        self.workspace_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.workspace_authors = crate::workspaces::saved_authors();
        cx.notify();
    }

    fn overwrite_workspace(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.flush_workspace_layout(cx);

        crate::workspaces::save_live(&name, cx);
        self.workspace_name
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.workspace_authors = crate::workspaces::saved_authors();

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
        crate::addons::forget(&removed, cx);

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

    fn export_workspace(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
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

        let bundle = match shaders {
            ApplyShaders::Wear => bundle,
            ApplyShaders::Skip => crate::workspaces::without_shaders(&bundle),
        };
        let workspace = self.workspace.clone();
        let name = name.to_string();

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
            Some(false) => return,
            Some(true) => {}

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

fn card_dates(meta: &WorkspaceMeta) -> Option<SharedString> {
    match (meta.created.trim(), meta.updated.trim()) {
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
    }
}

/// The label is as tall as a one-line field and the row aligns to its top, so it sits beside the
/// first line of a field that grows.
fn card_field_row(label: SharedString, input: &Entity<InputState>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(tokens::SPACE_MD)
        .child(
            div()
                .w(CARD_LABEL_WIDTH)
                .h_6()
                .flex_none()
                .flex()
                .items_center()
                .text_sm()
                .text_color(palette::text_muted())
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(Input::new(input).small()))
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use rox_package::preview::{CAPTION_MAX, Preview, Theme};

    #[test]
    fn enter_never_accepts_a_consent_card_and_other_confirms_keep_it() {
        for card in [
            crate::enable_card::tests::calm_renderer_card(),
            crate::enable_card::tests::plugin_card(),
        ] {
            let pending = Pending::EnablePlugin(Box::new(card));
            assert_eq!(enter_on(&pending, false), Enter::Swallow);
            assert_eq!(enter_on(&pending, true), Enter::Swallow);
        }

        assert_eq!(
            enter_on(&Pending::DeletePreset("Mine".into()), false),
            Enter::Cancel
        );

        let signals = || Pending::AddSignals {
            id: "bars".into(),
            name: "Bars".into(),
            words: Vec::new(),
        };
        assert_eq!(enter_on(&signals(), false), Enter::Confirm);
        assert_eq!(enter_on(&signals(), true), Enter::Pass);
    }

    #[test]
    fn a_card_opened_to_read_closes_on_enter_and_writes_nothing() {
        let shown = Pending::ShowPlugin(Box::new(crate::enable_card::tests::plugin_card()));
        assert_eq!(enter_on(&shown, false), Enter::Cancel);
        assert!(!shown.destructive());
    }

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
