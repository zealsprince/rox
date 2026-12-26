//! No group can have every copy checked, and files go to the OS trash, never an unlink.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, Global, ObjectFit, SharedString, Stateful,
    Subscription, UniformListScrollHandle, Window, WindowHandle, div, img, prelude::*, px, size,
    svg, uniform_list,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::{Disableable, Icon, Root, Selectable as _, Sizable, Size};
use rox_core::fmt::fmt_ms;
use rox_library::duplicates::{GroupSpec, match_duplicates};
use rox_panel_api::spin::Spinner;

use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::ui::{
    ConfirmText, MIN_SIZE, block_header, checkbox, destructive_confirm, section, small_button,
};
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::catalog::Library;
use rox_services::thumbs::{Thumb, Thumbs};

const ROW_H: f32 = 42.;

const COVER: f32 = 32.;

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeepPolicy {
    Quality,
    Oldest,
    Newest,
}

impl KeepPolicy {
    fn label(self) -> SharedString {
        match self {
            KeepPolicy::Quality => rox_i18n::t!("duplicates-policy-quality"),
            KeepPolicy::Oldest => rox_i18n::t!("duplicates-policy-oldest"),
            KeepPolicy::Newest => rox_i18n::t!("duplicates-policy-newest"),
        }
    }
}

struct DupMember {
    id: i64,
    path: PathBuf,
    name: SharedString,
    folder: SharedString,
    codec: SharedString,
    bitrate_kbps: u16,
    added: i64,
    apart: bool,
}

struct DupGroup {
    title: SharedString,
    artist: SharedString,
    duration_ms: u32,
    same_album: bool,
    members: Vec<DupMember>,
}

#[derive(Clone, Copy)]
enum RowKind {
    Header(usize),
    Member(usize, usize),
}

#[derive(Default)]
struct OpenDuplicates(Option<WindowHandle<Root>>);

impl Global for OpenDuplicates {}

pub fn open(
    library: Entity<Library>,
    thumbs: Entity<Thumbs>,
    now_art: Entity<NowPlayingArt>,
    cx: &mut App,
) {
    if let Some(handle) = cx.try_global::<OpenDuplicates>().and_then(|o| o.0)
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let bounds = Bounds::centered(None, size(px(760.), px(600.)), cx);
    let handle = rox_panel_api::panel::open_child_window(
        cx,
        || rox_i18n::t!("duplicates-window-title"),
        bounds,
        Some(MIN_SIZE),
        move |window, cx| cx.new(|cx| Duplicates::new(library, thumbs, now_art, window, cx)),
    );
    cx.set_global(OpenDuplicates(Some(handle)));
}

pub struct Duplicates {
    library: Entity<Library>,
    thumbs: Entity<Thumbs>,
    scanning: bool,
    scanned: bool,
    groups: Vec<DupGroup>,
    /// The groups a left-out track would be in. They're only looked at, never linked or trashed.
    left_out: Vec<DupGroup>,
    show_left_out: bool,
    /// Matching again behind the list, which stays up meanwhile.
    rematching: bool,
    checked: Vec<Vec<bool>>,
    policy: KeepPolicy,
    query_input: Entity<InputState>,
    query: String,
    rows: Vec<RowKind>,
    trashing: bool,
    confirming: bool,
    dialog_focus: FocusHandle,
    trash_done: usize,
    trash_total: usize,
    result: Option<SharedString>,
    error: Option<SharedString>,
    scroll: UniformListScrollHandle,
    now_art: Entity<NowPlayingArt>,
    backdrop: WindowBackdrop,
    _backdrop_changed: Subscription,
    _query_changed: Subscription,
}

impl Duplicates {
    fn new(
        library: Entity<Library>,
        thumbs: Entity<Thumbs>,
        now_art: Entity<NowPlayingArt>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let _backdrop_changed = cx.observe(&now_art, |_, _, cx| cx.notify());
        let query_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key("duplicates-filter-placeholder", window, cx)
        });
        let _query_changed = cx.subscribe_in(
            &query_input,
            window,
            |this, input, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.query = input.read(cx).value().trim().to_lowercase();
                    this.rebuild_rows();
                    cx.notify();
                }
            },
        );
        Duplicates {
            library,
            thumbs,
            scanning: false,
            scanned: false,
            groups: Vec::new(),
            left_out: Vec::new(),
            show_left_out: false,
            rematching: false,
            checked: Vec::new(),
            policy: KeepPolicy::Quality,
            query_input,
            query: String::new(),
            rows: Vec::new(),
            trashing: false,
            confirming: false,
            dialog_focus: cx.focus_handle(),
            trash_done: 0,
            trash_total: 0,
            result: None,
            error: None,
            scroll: UniformListScrollHandle::new(),
            now_art,
            backdrop: WindowBackdrop::default(),
            _backdrop_changed,
            _query_changed,
        }
    }

    fn shown(&self) -> &[DupGroup] {
        match self.show_left_out {
            true => &self.left_out,
            false => &self.groups,
        }
    }

    fn rebuild_rows(&mut self) {
        let mut rows = Vec::new();
        for (g, group) in self.shown().iter().enumerate() {
            if !self.query.is_empty() && !group_matches(group, &self.query) {
                continue;
            }
            rows.push(RowKind::Header(g));
            for m in 0..group.members.len() {
                rows.push(RowKind::Member(g, m));
            }
        }
        self.rows = rows;
    }

    fn scan(&mut self, cx: &mut Context<Self>) {
        if self.scanning || self.rematching || self.trashing {
            return;
        }
        if self.library.read(cx).projection().is_none() {
            self.error = Some(rox_i18n::t!("duplicates-library-loading"));
            cx.notify();
            return;
        }

        self.scanning = true;
        self.scanned = false;
        self.show_left_out = false;
        self.groups.clear();
        self.left_out.clear();
        self.checked.clear();
        self.rows.clear();
        self.result = None;
        self.error = None;
        cx.notify();

        self.rematch(cx);
    }

    /// Matches the library and swaps the groups in. The marks on a group that's still the same
    /// or smaller are kept.
    fn rematch(&mut self, cx: &mut Context<Self>) {
        let library = self.library.read(cx);
        let Some(projection) = library.projection().cloned() else {
            return;
        };
        let apart = library.apart();
        self.rematching = true;

        cx.spawn(async move |this, cx| {
            let (listed, left_out, apart) = cx
                .background_executor()
                .spawn(async move {
                    let listed = match_duplicates(&projection, &apart);
                    let mut left_out = Vec::new();
                    if !apart.is_empty() {
                        left_out = match_duplicates(&projection, &HashSet::new());
                        left_out.retain(|spec| spec.members.iter().any(|m| apart.contains(&m.id)));
                    }

                    (listed, left_out, apart)
                })
                .await;

            this.update(cx, |this, cx| {
                let library = this.library.read(cx);
                let resolve = |specs: Vec<GroupSpec>| -> Vec<DupGroup> {
                    specs
                        .into_iter()
                        .filter_map(|spec| resolve_group(spec, library, &apart))
                        .collect()
                };
                let mut groups = resolve(listed);
                groups.retain(|group| {
                    let ids: Vec<i64> = group.members.iter().map(|m| m.id).collect();
                    group.same_album || library.can_link(&ids)
                });
                let left_out = resolve(left_out);

                let marks = this.marks();
                this.groups = groups;
                this.left_out = left_out;
                this.show_left_out &= !this.left_out.is_empty();
                this.apply_policy();
                this.restore_marks(&marks);
                this.rebuild_rows();
                this.scanning = false;
                this.rematching = false;
                this.scanned = true;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn marks(&self) -> HashMap<i64, bool> {
        self.groups
            .iter()
            .zip(&self.checked)
            .flat_map(|(group, marks)| {
                group
                    .members
                    .iter()
                    .map(|m| m.id)
                    .zip(marks.iter().copied())
            })
            .collect()
    }

    /// A group with a member that had no mark keeps the automatic ones, and so does one whose
    /// every copy would be checked.
    fn restore_marks(&mut self, marks: &HashMap<i64, bool>) {
        for (group, checked) in self.groups.iter().zip(&mut self.checked) {
            let kept: Option<Vec<bool>> = group
                .members
                .iter()
                .map(|m| marks.get(&m.id).copied())
                .collect();
            if let Some(kept) = kept.filter(|kept| kept.contains(&false)) {
                *checked = kept;
            }
        }
    }

    fn set_apart(&mut self, id: i64, on: bool, cx: &mut Context<Self>) {
        if self.scanning || self.rematching || self.trashing {
            return;
        }

        self.library
            .update(cx, |library, cx| library.set_apart(id, on, cx));
        self.rematch(cx);
    }

    fn apply_policy(&mut self) {
        let policy = self.policy;
        for group in self.groups.iter_mut().chain(&mut self.left_out) {
            group.members.sort_by(|a, b| match policy {
                KeepPolicy::Quality => b
                    .bitrate_kbps
                    .cmp(&a.bitrate_kbps)
                    .then(a.added.cmp(&b.added)),
                KeepPolicy::Oldest => a
                    .added
                    .cmp(&b.added)
                    .then(b.bitrate_kbps.cmp(&a.bitrate_kbps)),
                KeepPolicy::Newest => b
                    .added
                    .cmp(&a.added)
                    .then(b.bitrate_kbps.cmp(&a.bitrate_kbps)),
            });
        }
        self.auto_select();
    }

    fn set_policy(&mut self, policy: KeepPolicy, cx: &mut Context<Self>) {
        if self.trashing || policy == self.policy {
            return;
        }
        self.policy = policy;
        self.apply_policy();
        self.rebuild_rows();
        cx.notify();
    }

    fn auto_select(&mut self) {
        self.checked = self
            .groups
            .iter()
            .map(|g| {
                if !g.same_album {
                    return vec![false; g.members.len()];
                }
                let mut marks = vec![true; g.members.len()];
                if let Some(first) = marks.first_mut() {
                    *first = false;
                }
                marks
            })
            .collect();
    }

    fn select_none(&mut self) {
        for marks in &mut self.checked {
            marks.iter_mut().for_each(|c| *c = false);
        }
    }

    fn link_group(&mut self, g: usize, cx: &mut Context<Self>) {
        if self.rematching {
            return;
        }
        let Some(group) = self.groups.get(g) else {
            return;
        };
        let ids: Vec<i64> = group.members.iter().map(|m| m.id).collect();
        self.library
            .update(cx, |library, cx| library.link_tracks(&ids, cx));

        self.groups.remove(g);
        if g < self.checked.len() {
            self.checked.remove(g);
        }
        self.rebuild_rows();
        cx.notify();
    }

    fn toggle(&mut self, g: usize, m: usize, cx: &mut Context<Self>) {
        let Some(marks) = self.checked.get_mut(g) else {
            return;
        };
        let Some(&on) = marks.get(m) else { return };
        if !on && marks.iter().enumerate().all(|(i, &c)| c || i == m) {
            marks[m] = true;
            if let Some(keeper) = (0..marks.len()).find(|&i| i != m) {
                marks[keeper] = false;
            }
        } else {
            marks[m] = !on;
        }
        cx.notify();
    }

    fn checked_count(&self) -> usize {
        self.checked
            .iter()
            .map(|marks| marks.iter().filter(|&&c| c).count())
            .sum()
    }

    fn visible_checked_count(&self) -> usize {
        if self.show_left_out {
            return 0;
        }

        self.groups
            .iter()
            .enumerate()
            .filter(|(_, group)| self.query.is_empty() || group_matches(group, &self.query))
            .map(|(g, _)| {
                self.checked
                    .get(g)
                    .map(|marks| marks.iter().filter(|&&c| c).count())
                    .unwrap_or(0)
            })
            .sum()
    }

    fn trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.trashing || self.scanning || self.rematching || self.show_left_out {
            return;
        }
        let mut targets: Vec<(usize, usize, PathBuf)> = Vec::new();
        for (g, group) in self.groups.iter().enumerate() {
            if !self.query.is_empty() && !group_matches(group, &self.query) {
                continue;
            }
            for (m, member) in group.members.iter().enumerate() {
                let marked = self
                    .checked
                    .get(g)
                    .and_then(|marks| marks.get(m))
                    .copied()
                    .unwrap_or(false);
                if marked {
                    targets.push((g, m, member.path.clone()));
                }
            }
        }
        if targets.is_empty() {
            return;
        }
        self.trashing = true;
        self.trash_done = 0;
        self.trash_total = targets.len();
        self.result = None;
        self.error = None;
        cx.notify();
        let library = self.library.clone();
        cx.spawn_in(window, async move |this, cx| {
            let mut removed: HashSet<(usize, usize)> = HashSet::new();
            let mut trashed: Vec<PathBuf> = Vec::new();
            let mut failures = 0usize;
            let mut first_error: Option<String> = None;
            for (g, m, path) in targets {
                let (path, result) = cx
                    .background_executor()
                    .spawn(async move {
                        let r = trash::delete(&path);
                        (path, r)
                    })
                    .await;
                match result {
                    Ok(()) => {
                        removed.insert((g, m));
                        trashed.push(path);
                    }
                    Err(e) => {
                        failures += 1;
                        if first_error.is_none() {
                            first_error = Some(trash_failure(&path, &e));
                        }
                    }
                }
                if this
                    .update(cx, |this, cx| {
                        this.trash_done += 1;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
            let n = trashed.len();
            if !trashed.is_empty() {
                let gone: HashSet<PathBuf> = trashed.iter().cloned().collect();
                library
                    .update(cx, |library, cx| library.remove_files(trashed, cx))
                    .ok();
                this.update(cx, |this, _| {
                    for group in &mut this.left_out {
                        group.members.retain(|m| !gone.contains(&m.path));
                    }
                    this.left_out.retain(|group| {
                        group.members.len() >= 2 && group.members.iter().any(|m| m.apart)
                    });
                })
                .ok();
            }
            this.update(cx, |this, cx| {
                let groups = std::mem::take(&mut this.groups);
                this.groups = groups
                    .into_iter()
                    .enumerate()
                    .filter_map(|(g, group)| {
                        let members: Vec<DupMember> = group
                            .members
                            .into_iter()
                            .enumerate()
                            .filter(|(m, _)| !removed.contains(&(g, *m)))
                            .map(|(_, member)| member)
                            .collect();
                        (members.len() >= 2).then_some(DupGroup {
                            title: group.title,
                            artist: group.artist,
                            duration_ms: group.duration_ms,
                            same_album: group.same_album,
                            members,
                        })
                    })
                    .collect();
                this.auto_select();
                this.rebuild_rows();
                this.trashing = false;
                this.result = Some(if failures > 0 {
                    rox_i18n::t!(
                        "duplicates-trash-result-failed",
                        count = n as u64,
                        failed = failures as u64
                    )
                } else {
                    rox_i18n::t!("duplicates-trash-result", count = n as u64)
                });
                this.error = first_error.map(Into::into);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn scan_controls(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.scanning || self.trashing;
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .when(self.scanning, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_XS)
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(Spinner::new().with_size(Size::Small))
                        .child(rox_i18n::t!("duplicates-scanning")),
                )
            })
            .child(small_button(
                if self.scanned {
                    rox_i18n::t!("dialog-rescan")
                } else {
                    rox_i18n::t!("dialog-scan")
                },
                icons::SEARCH,
                busy,
                cx.listener(|this, _, _, cx| this.scan(cx)),
            ))
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.scanning || self.trashing;
        let count = self.visible_checked_count();

        let warn: Option<SharedString> = if let Some(error) = self.error.clone() {
            Some(error)
        } else if self.trashing {
            let at = (self.trash_done + 1).min(self.trash_total);
            Some(rox_i18n::t!(
                "duplicates-trashing",
                done = at as u64,
                total = self.trash_total as u64
            ))
        } else if count == 0 && !self.groups.is_empty() && !self.show_left_out {
            Some(rox_i18n::t!("duplicates-check-to-trash"))
        } else {
            None
        };
        let result = self.result.clone().filter(|_| !self.trashing);
        let left = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .text_xs()
            .when(count > 0, |d| {
                d.child(div().text_color(palette::text_muted()).child(rox_i18n::t!(
                    "duplicates-selected-count",
                    count = count as u64
                )))
            })
            .when_some(result, |d, result| {
                d.child(div().text_color(palette::text_muted()).child(result))
            })
            .when_some(warn, |d, warn| {
                d.child(match self.trashing && self.error.is_none() {
                    true => div()
                        .text_color(palette::text_muted())
                        .child(rox_panel_api::spin::working(warn)),
                    false => div().text_color(palette::tone_warn()).child(warn),
                })
            });
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_t_1()
            .border_color(palette::border())
            .bg(palette::bg_panel())
            .child(left)
            .child(small_button(
                rox_i18n::t!("duplicates-trash-button", count = count as u64),
                icons::TRASH,
                busy || count == 0,
                cx.listener(|this, _, _, cx| {
                    this.confirming = this.visible_checked_count() > 0;
                    cx.notify();
                }),
            ))
    }

    fn trash_confirm(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        if !self.confirming {
            return None;
        }

        let weak = cx.entity().downgrade();
        let text = ConfirmText {
            title: rox_i18n::t!(
                "workspace-trash-title",
                count = self.visible_checked_count() as u64
            ),
            body: rox_i18n::t!("workspace-trash-body"),
            yes: rox_i18n::t!("workspace-dialog-trash"),
        };

        Some(destructive_confirm(
            &self.dialog_focus,
            text,
            move |_, cx| {
                weak.update(cx, |this, cx| {
                    this.confirming = false;
                    cx.notify();
                })
                .ok();
            },
            cx.listener(|this, _, window, cx| {
                this.confirming = false;
                this.trash(window, cx);
            }),
            window,
            cx,
        ))
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let policy = self.policy;
        let left_out = self
            .left_out
            .iter()
            .flat_map(|group| &group.members)
            .filter(|m| m.apart)
            .count();
        let weak = cx.entity().downgrade();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(div().flex_1().child(Input::new(&self.query_input).small()))
            .when(!self.left_out.is_empty(), |d| {
                d.child(
                    Button::new("dup-left-out")
                        .label(rox_i18n::t!("duplicates-left-out", count = left_out as u64))
                        .tooltip(rox_i18n::t!("duplicates-left-out-tooltip"))
                        .small()
                        .outline()
                        .selected(self.show_left_out)
                        .disabled(self.trashing)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_left_out = !this.show_left_out;
                            this.rebuild_rows();
                            cx.notify();
                        })),
                )
            })
            .child(
                Button::new("dup-policy")
                    .label(policy.label())
                    .small()
                    .outline()
                    .dropdown_menu(move |mut menu, _, _| {
                        for pick in [KeepPolicy::Quality, KeepPolicy::Oldest, KeepPolicy::Newest] {
                            let this = weak.clone();
                            menu = menu.item(
                                PopupMenuItem::new(pick.label())
                                    .checked(policy == pick)
                                    .on_click(move |_, _, cx| {
                                        if let Some(this) = this.upgrade() {
                                            this.update(cx, |this, cx| this.set_policy(pick, cx));
                                        }
                                    }),
                            );
                        }
                        menu
                    }),
            )
    }

    fn results(&self, cx: &mut Context<Self>) -> Div {
        let region = div().flex_1().min_h_0().flex().flex_col();
        if self.scanning {
            return region;
        }
        if self.shown().is_empty() {
            let message = if !self.scanned {
                rox_i18n::t!("duplicates-scan-hint")
            } else {
                rox_i18n::t!("duplicates-no-duplicates")
            };
            return region.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(palette::text_muted())
                    .child(message),
            );
        }
        let count = self.checked_count();
        let groups = self.groups.len();
        let extras: usize = self.groups.iter().map(|g| g.members.len() - 1).sum();
        let this = cx.entity().downgrade();
        region
            .gap(tokens::SPACE_SM)
            .map(|d| match self.show_left_out {
                true => d.child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("duplicates-left-out-hint")),
                ),
                false => d.child(block_header(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!(
                            "duplicates-groups-summary",
                            groups = groups as u64,
                            extras = extras as u64
                        )),
                    small_button(
                        if count > 0 {
                            rox_i18n::t!("duplicates-select-none")
                        } else {
                            rox_i18n::t!("duplicates-auto-select")
                        },
                        icons::CHECK,
                        self.trashing,
                        cx.listener(move |this, _, _, cx| {
                            if this.checked_count() > 0 {
                                this.select_none();
                            } else {
                                this.auto_select();
                            }
                            cx.notify();
                        }),
                    ),
                )),
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .map(|d| {
                        if self.rows.is_empty() {
                            d.child(
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("duplicates-no-filter-matches")),
                            )
                        } else {
                            d.child(
                                uniform_list(
                                    "duplicate-rows",
                                    self.rows.len(),
                                    move |range, _, cx| {
                                        this.upgrade()
                                            .map(|this| {
                                                this.update(cx, |this, cx| {
                                                    this.list_rows(range, cx)
                                                })
                                            })
                                            .unwrap_or_default()
                                    },
                                )
                                .track_scroll(self.scroll.clone())
                                .size_full(),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .child(Scrollbar::vertical(&self.scroll)),
                            )
                        }
                    })
                    .when(self.trashing, |d| {
                        d.child(div().absolute().inset_0().occlude())
                    }),
            )
    }

    fn list_rows(
        &self,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        range
            .filter_map(|i| {
                let kind = *self.rows.get(i)?;
                Some(match kind {
                    RowKind::Header(g) => self.header_row(i, g, self.shown().get(g)?, cx),
                    RowKind::Member(g, m) => {
                        let group = self.shown().get(g)?;
                        self.member_row(i, g, m, group.members.get(m)?, cx)
                    }
                })
            })
            .collect()
    }

    fn header_row(
        &self,
        i: usize,
        g: usize,
        group: &DupGroup,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let n = group.members.len();
        div()
            .id(("dup-row", i))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .h(palette::scaled_px(ROW_H))
            .px(tokens::SPACE_XS)
            .when(i > 0, |d| d.border_t_1().border_color(palette::border()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().truncate().child(group.title.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .truncate()
                            .child(if group.artist.is_empty() {
                                fmt_ms(group.duration_ms)
                            } else {
                                format!("{} - {}", group.artist, fmt_ms(group.duration_ms))
                            }),
                    ),
            )
            .when(!group.same_album && !self.show_left_out, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("duplicates-different-albums")),
                )
                .child(
                    Button::new(("dup-link", i))
                        .label(rox_i18n::t!("duplicates-link"))
                        .tooltip(rox_i18n::t!("duplicates-link-tooltip"))
                        .xsmall()
                        .outline()
                        .disabled(self.trashing)
                        .on_click(cx.listener(move |this, _, _, cx| this.link_group(g, cx))),
                )
            })
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("duplicates-copy-count", count = n as u64)),
            )
    }

    fn member_row(
        &self,
        i: usize,
        g: usize,
        m: usize,
        member: &DupMember,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = member.id;
        let checked = self
            .checked
            .get(g)
            .and_then(|marks| marks.get(m))
            .copied()
            .unwrap_or(false);
        let thumb = self
            .thumbs
            .update(cx, |thumbs, cx| thumbs.get(&member.path, cx));
        let quality = {
            let codec = member.codec.to_uppercase();
            if member.bitrate_kbps > 0 {
                format!(
                    "{codec} {}",
                    rox_i18n::format::format_unit(member.bitrate_kbps as f64, 0, "kbps")
                )
            } else {
                codec
            }
        };
        div()
            .id(("dup-row", i))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .h(palette::scaled_px(ROW_H))
            .pl(px(24.))
            .pr(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .when(!self.show_left_out, |d| {
                d.cursor_pointer()
                    .hover(|d| d.bg(palette::bg_control_hover()))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle(g, m, cx)))
                    .child(checkbox(checked))
            })
            .child(cover_tile(thumb))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().truncate().child(member.name.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .truncate()
                            .child(member.folder.clone()),
                    ),
            )
            .when(self.show_left_out && member.apart, |d| {
                d.child(
                    Button::new(("dup-put-back", i))
                        .label(rox_i18n::t!("duplicates-put-back"))
                        .xsmall()
                        .outline()
                        .on_click(cx.listener(move |this, _, _, cx| this.set_apart(id, false, cx))),
                )
            })
            .child(
                div()
                    .flex_none()
                    .w(px(110.))
                    .flex()
                    .justify_end()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(quality),
            )
            .when(!self.show_left_out, |d| {
                d.child(
                    Button::new(("dup-apart", i))
                        .icon(
                            Icon::default()
                                .path(icons::EYE_OFF)
                                .text_color(palette::text_muted()),
                        )
                        .tooltip(rox_i18n::t!("duplicates-leave-out"))
                        .xsmall()
                        .ghost()
                        .disabled(self.trashing)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            // The row under the button checks the copy.
                            cx.stop_propagation();
                            this.set_apart(id, true, cx);
                        })),
                )
            })
    }
}

/// None once fewer than two of the group's files are still in the library.
fn resolve_group(spec: GroupSpec, library: &Library, apart: &HashSet<i64>) -> Option<DupGroup> {
    let members: Vec<DupMember> = spec
        .members
        .into_iter()
        .filter_map(|m| {
            let path = library.paths_for(&[m.id]).ok().and_then(|mut p| p.pop())?;
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            let folder = path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default();

            Some(DupMember {
                id: m.id,
                path,
                name: name.into(),
                folder: folder.into(),
                codec: m.codec.into(),
                bitrate_kbps: m.bitrate_kbps,
                added: m.added,
                apart: apart.contains(&m.id),
            })
        })
        .collect();

    (members.len() >= 2).then(|| DupGroup {
        title: spec.title.into(),
        artist: spec.artist.into(),
        duration_ms: spec.duration_ms,
        same_album: spec.same_album,
        members,
    })
}

pub(crate) fn to_trash(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| trash_failure(path, &e))
}

pub(crate) fn trash_failure(path: &Path, error: &trash::Error) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());

    let reason = match error {
        trash::Error::Unknown { description } | trash::Error::Os { description, .. } => {
            description.clone()
        }

        #[cfg(all(
            unix,
            not(target_os = "macos"),
            not(target_os = "ios"),
            not(target_os = "android")
        ))]
        trash::Error::FileSystem { source, .. } => source.to_string(),

        other => other.to_string(),
    };

    rox_i18n::t!("duplicates-trash-error", name = name, error = reason).to_string()
}

fn group_matches(group: &DupGroup, query: &str) -> bool {
    group.title.to_lowercase().contains(query)
        || group.artist.to_lowercase().contains(query)
        || group.members.iter().any(|m| {
            m.name.to_lowercase().contains(query) || m.folder.to_lowercase().contains(query)
        })
}

fn cover_tile(thumb: Thumb) -> Div {
    let side = px(COVER);
    div().flex_none().flex().items_center().child(match thumb {
        Thumb::Ready(image) => div()
            .size(side)
            .overflow_hidden()
            .child(
                img(image)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(3.)),
            )
            .into_any_element(),
        _ => div()
            .size(side)
            .rounded(px(3.))
            .bg(palette::bg_control())
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(icons::MUSIC)
                    .size(px(14.))
                    .text_color(palette::text_faint()),
            )
            .into_any_element(),
    })
}

impl Render for Duplicates {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(self.toolbar(cx))
            .child(self.results(cx));
        let page = div()
            .id("duplicates-page")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .p(tokens::SPACE_MD)
            .bg(palette::bg_elevated())
            .child(
                section(
                    rox_i18n::t!("duplicates-section"),
                    Some(self.scan_controls(cx).into_any_element()),
                    body,
                )
                .flex_1()
                .min_h_0(),
            );

        div()
            .size_full()
            .flex()
            .flex_row()
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .children(self.backdrop.layer(&self.now_art, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(page)
                    .child(self.footer(cx)),
            )
            .children(self.trash_confirm(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trash_failure_names_the_file_and_the_systems_reason() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let path = Path::new("/music/Album/01.flac");

        let refused = trash::Error::Os {
            code: 5,
            description: "Access is denied.".to_string(),
        };
        assert_eq!(trash_failure(path, &refused), "01.flac: Access is denied.");

        #[cfg(target_os = "linux")]
        {
            let gone = trash::Error::FileSystem {
                path: path.to_path_buf(),
                source: std::io::Error::from_raw_os_error(2),
            };
            assert_eq!(
                trash_failure(path, &gone),
                "01.flac: No such file or directory (os error 2)"
            );
        }
    }
}
