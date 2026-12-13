use std::cell::RefCell;

use super::*;

use gpui::{ListAlignment, ListState};
use rox_core::settings::icons::{self as icon_rules, Broken, Refusal};
use rox_design::assets::{builtin_icons, icon_path, replaceable_icons, replacement_path};

const CELL_W: f32 = 300.;
const GLYPH: f32 = 16.;

/// Building all 195 cells cost about 19 ms a frame in a release build, so a long grid scrolls in a
/// list of this height that builds only the rows in view.
const GRID_H: f32 = 420.;

/// No row is shorter than a glyph in its padding plus the gap, so a grid with more rows than
/// this always fills GRID_H and the list never leaves a gap below its last row.
const PLAIN_ROWS: usize = (GRID_H / (GLYPH + 3. * 4.)) as usize;

#[derive(Clone, Debug, PartialEq, Eq)]
enum GridRow {
    Heading {
        replaced: bool,
    },
    Cells {
        names: Vec<&'static str>,
        replaced: bool,
        notes: Vec<bool>,
    },
}

pub(super) struct IconEditor {
    filter: Entity<InputState>,
    /// Why the last file picked for an icon was turned away, by icon name.
    refused: BTreeMap<String, SharedString>,
    picking: bool,
    grid: ListState,
    /// The rows the grid list was last measured for.
    grid_rows: RefCell<Vec<GridRow>>,
    _filter_changed: Subscription,
}

impl IconEditor {
    pub(super) fn new(window: &mut Window, cx: &mut Context<SettingsWindow>) -> IconEditor {
        let filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "settings-workspace-icons-filter",
                window,
                cx,
            )
        });
        let _filter_changed = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });

        IconEditor {
            filter,
            refused: BTreeMap::new(),
            picking: false,
            grid: ListState::new(0, ListAlignment::Top, px(200.)),
            grid_rows: RefCell::new(Vec::new()),
            _filter_changed,
        }
    }
}

fn refusal_text(refusal: &Refusal, file: &str) -> SharedString {
    match refusal {
        Refusal::NotReplaceable { name } => {
            rox_i18n::t!(
                "settings-workspace-icons-not-replaceable",
                name = name.as_str()
            )
        }

        Refusal::NotSvg => rox_i18n::t!("settings-workspace-icons-not-svg", file = file),

        Refusal::TooLarge { kib } => rox_i18n::t!(
            "settings-workspace-icons-too-large",
            file = file,
            kib = kib.to_string()
        ),

        Refusal::ReadsFiles => rox_i18n::t!("settings-workspace-icons-embeds-image", file = file),

        Refusal::DoesntParse(_) => {
            rox_i18n::t!("settings-workspace-icons-doesnt-parse", file = file)
        }

        Refusal::Unreadable(reason) => rox_i18n::t!(
            "settings-workspace-icons-unreadable",
            file = file,
            reason = reason.as_str()
        ),

        Refusal::Unsaved(reason) => rox_i18n::t!(
            "settings-workspace-icons-unsaved",
            file = file,
            reason = reason.as_str()
        ),
    }
}

/// A pick just refused says so first. Otherwise a replacement the live look holds that fell back
/// to the built-in says why, in the same words.
fn cell_note(refused: Option<SharedString>, broken: Option<Broken>) -> Option<SharedString> {
    refused.or_else(|| broken.map(|broken| refusal_text(&broken.refusal, &broken.file)))
}

/// Built-in icon names holding `filter`, the replaced ones first.
fn listed<'a>(filter: &str, replaced: &BTreeMap<String, String>) -> (Vec<&'a str>, Vec<&'a str>)
where
    'static: 'a,
{
    let filter = filter.trim().to_lowercase();

    replaceable_icons()
        .filter(|name| filter.is_empty() || name.contains(filter.as_str()))
        .partition(|name| replaced.contains_key(*name))
}

/// How many cells fit across the page, matching how the settings page lays out its width.
fn grid_columns(window: &Window) -> usize {
    let page_w =
        window.viewport_size().width - rox_panel_kit::ui::SIDEBAR_W - tokens::SPACE_MD * 2.;
    let cell = px(CELL_W) + tokens::SPACE_XS;

    ((page_w + tokens::SPACE_XS) / cell).floor().max(1.) as usize
}

/// The grid's rows: a heading per group, then its names `columns` to a row.
fn grid_rows(
    mine: &[&'static str],
    rest: &[&'static str],
    columns: usize,
    noted: impl Fn(&'static str, bool) -> bool,
) -> Vec<GridRow> {
    let mut rows = Vec::new();

    for (names, replaced) in [(mine, true), (rest, false)] {
        if names.is_empty() {
            continue;
        }

        rows.push(GridRow::Heading { replaced });
        rows.extend(names.chunks(columns).map(|names| GridRow::Cells {
            names: names.to_vec(),
            replaced,
            notes: names.iter().map(|name| noted(name, replaced)).collect(),
        }));
    }

    rows
}

impl SettingsWindow {
    pub(super) fn icons_section(
        &self,
        q: &Query,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Section {
        let replaced = Settings::load().look.bundle.icons;
        let filter = self.icon_editor.filter.read(cx).value().to_string();
        let (mine, rest) = listed(&filter, &replaced);
        let grid = grid_rows(&mine, &rest, grid_columns(window), |name, replaced| {
            self.icon_editor.refused.contains_key(name)
                || (replaced && crate::workspace_icons::broken(name).is_some())
        });
        let long = grid.len() > PLAIN_ROWS;
        if long {
            self.measure_grid(&grid);
        }

        let controls = div()
            .w(px(220.))
            .child(Input::new(&self.icon_editor.filter).small())
            .into_any_element();

        Section::new(
            q,
            icons::IMAGE,
            rox_i18n::t!("settings-workspace-section-icons"),
            Some(controls),
            |rows| {
                rows.custom(
                    &["icon", "icons", "svg", "symbol", "skin", "replace"],
                    || {
                        let hint = |text: SharedString| {
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(text)
                        };

                        let list = div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_XS)
                            .child(hint(rox_i18n::t!("settings-workspace-icons-hint")))
                            .when(!rox_design::assets::workspace_icons(), |list| {
                                list.child(hint(rox_i18n::t!("settings-workspace-icons-off")))
                            });

                        if grid.is_empty() {
                            return list
                                .child(hint(rox_i18n::t!("settings-workspace-icons-none")))
                                .into_any_element();
                        }

                        if !long {
                            return list
                                .children(grid.iter().map(|row| self.grid_row(row, cx)))
                                .into_any_element();
                        }

                        let scrolled = div()
                            .relative()
                            .h(px(GRID_H))
                            .w_full()
                            .child(
                                gpui::list(
                                    self.icon_editor.grid.clone(),
                                    cx.processor(|this, ix: usize, _, cx| {
                                        let row =
                                            this.icon_editor.grid_rows.borrow().get(ix).cloned();
                                        match row {
                                            Some(row) => this.grid_row(&row, cx),
                                            None => div().into_any_element(),
                                        }
                                    }),
                                )
                                .size_full(),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .child(Scrollbar::vertical(&self.icon_editor.grid)),
                            );

                        list.child(scrolled).into_any_element()
                    },
                )
            },
        )
    }

    /// The list keeps each row's measured height, so a row that changed is measured again. A
    /// change in the row count starts the grid over from its top.
    fn measure_grid(&self, rows: &[GridRow]) {
        let mut shown = self.icon_editor.grid_rows.borrow_mut();
        if *shown == rows {
            return;
        }

        if shown.len() == rows.len() {
            for (ix, _) in shown
                .iter()
                .zip(rows)
                .enumerate()
                .filter(|(_, (a, b))| a != b)
            {
                self.icon_editor.grid.splice(ix..ix + 1, 1);
            }
        } else {
            self.icon_editor.grid.reset(rows.len());
        }

        *shown = rows.to_vec();
    }

    fn grid_row(&self, row: &GridRow, cx: &mut Context<Self>) -> AnyElement {
        match row {
            GridRow::Heading { replaced } => div()
                .pt(tokens::SPACE_XS)
                .pb(tokens::SPACE_XS)
                .text_xs()
                .text_color(palette::text_muted())
                .child(if *replaced {
                    rox_i18n::t!("settings-workspace-icons-replaced")
                } else {
                    rox_i18n::t!("settings-common-built-in")
                })
                .into_any_element(),

            GridRow::Cells {
                names, replaced, ..
            } => div()
                .flex()
                .flex_row()
                .items_start()
                .gap(tokens::SPACE_XS)
                .pb(tokens::SPACE_XS)
                .children(names.iter().map(|name| self.icon_cell(name, *replaced, cx)))
                .into_any_element(),
        }
    }

    fn icon_cell(&self, name: &'static str, replaced: bool, cx: &mut Context<Self>) -> AnyElement {
        let picking = self.icon_editor.picking;
        let refused = cell_note(
            self.icon_editor.refused.get(name).cloned(),
            replaced
                .then(|| crate::workspace_icons::broken(name))
                .flatten(),
        );

        let glyph = |path: SharedString| {
            svg()
                .path(path)
                .size(px(GLYPH))
                .flex_none()
                .text_color(palette::text_bright())
        };
        let empty = || div().size(px(GLYPH)).flex_none();

        // The left glyph is the original, whatever the look replaced.
        let original = builtin_icons(glyph(icon_path(name).into()));
        let replacement = match replacement_path(name).filter(|_| replaced) {
            Some(path) => glyph(path).into_any_element(),
            None => empty().into_any_element(),
        };

        let mut buttons = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(
                small_button(
                    rox_i18n::t!("settings-workspace-icons-replace"),
                    icons::UPLOAD,
                    picking,
                    cx.listener(move |this, _, window, cx| this.replace_icon(name, window, cx)),
                )
                .keyed(SharedString::from(format!("icon-replace-{name}"))),
            );
        if replaced {
            buttons = buttons.child(
                small_button(
                    rox_i18n::t!("settings-workspace-icons-reset"),
                    icons::SEEK_BACK,
                    false,
                    cx.listener(move |this, _, _, cx| this.reset_icon(name, cx)),
                )
                .keyed(SharedString::from(format!("icon-reset-{name}"))),
            );
        }

        div()
            .id(ElementId::Name(format!("icon-cell:{name}").into()))
            .w(px(CELL_W))
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .p(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .when(replaced, |cell| {
                cell.bg(palette::alpha(palette::accent(), 0x14))
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(original)
                    .child(replacement)
                    .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                    .child(buttons),
            )
            .children(refused.map(|why| div().text_xs().text_color(palette::tone_bad()).child(why)))
            .into_any_element()
    }

    fn replace_icon(&mut self, name: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.icon_editor.picking {
            return;
        }
        self.icon_editor.picking = true;
        cx.notify();

        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "settings workspace: replace an icon",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            },
        );

        cx.spawn_in(window, async move |this, cx| {
            let path = match rx.await {
                Ok(Ok(Some(mut paths))) => paths.pop(),
                _ => None,
            };

            let read = match path.clone() {
                Some(path) => Some(
                    cx.background_executor()
                        .spawn(async move { icon_rules::read_svg(&path) })
                        .await,
                ),
                None => None,
            };

            this.update(cx, |this, cx| {
                this.icon_editor.picking = false;

                if let (Some(path), Some(read)) = (path, read) {
                    let file = path
                        .file_name()
                        .map(|file| file.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());

                    match read.and_then(|bytes| icon_rules::replace(name, &file, &bytes)) {
                        Ok(()) => {
                            this.icon_editor.refused.remove(name);
                            crate::workspace_icons::show(&Settings::load().look.bundle.icons, cx);
                        }

                        Err(refusal) => {
                            log::warn!("workspace icons: {name}: {}", refusal.describe(&file));
                            this.icon_editor
                                .refused
                                .insert(name.to_string(), refusal_text(&refusal, &file));
                        }
                    }
                }

                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn reset_icon(&mut self, name: &'static str, cx: &mut Context<Self>) {
        self.icon_editor.refused.remove(name);

        if icon_rules::reset(name) {
            crate::workspace_icons::show(&Settings::load().look.bundle.icons, cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_replaced_icons_list_first_and_the_filter_narrows_both() {
        let replaced = BTreeMap::from([
            ("play".to_string(), "disc".to_string()),
            ("pause".to_string(), "diamond".to_string()),
        ]);

        let (mine, rest) = listed("", &replaced);
        assert_eq!(mine, ["pause", "play"]);
        assert_eq!(mine.len() + rest.len(), icon_rules::max());

        let (mine, rest) = listed("  PLAY ", &replaced);
        assert_eq!(mine, ["play"]);
        assert!(rest.iter().all(|name| name.contains("play")));
        assert!(!rest.contains(&"play"));

        let (mine, rest) = listed("no-such-icon", &replaced);
        assert!(mine.is_empty() && rest.is_empty());
    }

    #[test]
    fn the_grid_heads_each_group_and_fills_rows_to_the_width() {
        let rows = grid_rows(
            &["pause", "play"],
            &["a", "b", "c", "d", "e"],
            2,
            |name, _| name == "c",
        );

        assert_eq!(
            rows,
            [
                GridRow::Heading { replaced: true },
                GridRow::Cells {
                    names: vec!["pause", "play"],
                    replaced: true,
                    notes: vec![false, false],
                },
                GridRow::Heading { replaced: false },
                GridRow::Cells {
                    names: vec!["a", "b"],
                    replaced: false,
                    notes: vec![false, false],
                },
                GridRow::Cells {
                    names: vec!["c", "d"],
                    replaced: false,
                    notes: vec![true, false],
                },
                GridRow::Cells {
                    names: vec!["e"],
                    replaced: false,
                    notes: vec![false],
                },
            ]
        );
        assert!(grid_rows(&[], &[], 4, |_, _| false).is_empty());
    }

    #[test]
    fn a_broken_replacement_says_why_unless_a_pick_was_just_refused() {
        let broken = Broken {
            name: "menu".to_string(),
            file: "menu-shape.svg".to_string(),
            refusal: Refusal::DoesntParse("unexpected end of stream".to_string()),
        };
        let picked: SharedString = "picked.svg isn't an .svg file".into();

        assert_eq!(cell_note(None, None), None);
        assert_eq!(
            cell_note(None, Some(broken.clone())),
            Some(refusal_text(&broken.refusal, "menu-shape.svg")),
            "the same words a refused pick gets"
        );
        assert_eq!(cell_note(Some(picked.clone()), Some(broken)), Some(picked));
    }

    #[test]
    fn every_refusal_reads_in_every_language() {
        let refusals = [
            Refusal::NotReplaceable {
                name: "triangle-alert".to_string(),
            },
            Refusal::NotSvg,
            Refusal::TooLarge { kib: 64 },
            Refusal::ReadsFiles,
            Refusal::DoesntParse("unexpected end of stream".to_string()),
            Refusal::Unreadable("permission denied".to_string()),
            Refusal::Unsaved("disk full".to_string()),
        ];

        for locale in rox_i18n::LOCALES.iter().map(|locale| locale.id) {
            rox_i18n::pin_thread_locale(locale);
            for refusal in &refusals {
                let text = refusal_text(refusal, "shape.svg");
                assert!(
                    !text.contains("settings-workspace-icons"),
                    "{locale}: {text}"
                );
            }
        }
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
    }
}
