use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, Global, Image, ImageFormat, KeyBinding,
    MouseButton, ObjectFit, PathPromptOptions, SharedString, Stateful, Subscription, Window,
    WindowHandle, actions, div, img, prelude::*, px, size,
};
use gpui_component::Root;

use rox_core::fmt::fmt_ms;
use rox_library::cue::{TrackKey, local};
use rox_library::writer::{self, Edit, PicChange, PicKind};

use crate::matching::{WindowRegistry, open_or_focus};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_net::providers;
use rox_panel_api::panel::AppState;
use rox_panel_kit::ui::{self as settings_ui, SECTION_GAP, Seg, kbd_line, section};
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::catalog::Library;

const SLOTS: &[PicKind] = &[
    PicKind::Front,
    PicKind::Back,
    PicKind::Media,
    PicKind::Artist,
];

fn slot_label(kind: PicKind) -> SharedString {
    match kind {
        PicKind::Front => rox_i18n::t!("cover-editor-slot-front"),
        PicKind::Back => rox_i18n::t!("cover-editor-slot-back"),
        PicKind::Media => rox_i18n::t!("cover-editor-slot-media"),
        PicKind::Artist => rox_i18n::t!("cover-editor-slot-artist"),
    }
}

const DEFAULT_SIZE: (f32, f32) = (560., 680.);

const SLOT_GROUP: &str = "cover-slot";

actions!(cover_editor, [Save]);

const CONTEXT: &str = "CoverEditor";

pub fn bindings() -> Vec<KeyBinding> {
    vec![KeyBinding::new("enter", Save, Some(CONTEXT))]
}

#[derive(Default)]
struct OpenCoverEditors(Vec<(Vec<i64>, WindowHandle<Root>)>);

impl Global for OpenCoverEditors {}

impl WindowRegistry for OpenCoverEditors {
    type Key = Vec<i64>;
    fn entries(&mut self) -> &mut Vec<(Vec<i64>, WindowHandle<Root>)> {
        &mut self.0
    }
}

pub fn open(state: AppState, ids: Vec<i64>, cx: &mut App) {
    if ids.is_empty() {
        return;
    }
    let mut key = ids.clone();
    key.sort_unstable();
    open_or_focus::<OpenCoverEditors>(
        key,
        move |cx| {
            let bounds = Bounds::centered(None, size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1)), cx);
            rox_panel_api::panel::open_child_window(
                cx,
                || rox_i18n::t!("cover-editor-window-title"),
                bounds,
                Some(settings_ui::MIN_SIZE),
                move |window, cx| cx.new(|cx| CoverEditor::new(state, ids, window, cx)),
            )
        },
        cx,
    );
}

type FilePictures = Vec<(PicKind, Vec<u8>, String)>;

struct CoverTrack {
    path: PathBuf,
    sub: u16,
    line: SharedString,
    duration_ms: u32,
}

enum Current {
    None,
    Mixed,
    Image(Arc<Image>),
}

enum Action {
    Keep,
    Remove,
    Set {
        bytes: Arc<Vec<u8>>,
        mime: String,
        image: Arc<Image>,
    },
}

struct Slot {
    current: Current,
    action: Action,
    /// Every file in the selection takes this kind. The writer says which, so a slot it would
    /// refuse is never offered.
    taken: bool,
}

pub struct CoverEditor {
    library: Entity<Library>,
    tracks: Vec<CoverTrack>,
    baselines: Option<Vec<FilePictures>>,
    slots: Vec<Slot>,
    error: Option<SharedString>,
    saving: bool,
    save_done: usize,
    save_total: usize,
    focus: FocusHandle,
    now_art: Entity<NowPlayingArt>,
    backdrop: WindowBackdrop,
    _backdrop_changed: Subscription,
}

impl CoverEditor {
    fn new(state: AppState, ids: Vec<i64>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let tracks =
            {
                let library = state.library.read(cx);
                let projection = library.projection().cloned();
                let row_of = projection.as_ref().map(|projection| {
                    projection
                        .db_id
                        .iter()
                        .enumerate()
                        .filter(|(row, _)| !projection.is_dead(*row as u32))
                        .map(|(row, &id)| (id, row as u32))
                        .collect::<std::collections::HashMap<_, _>>()
                });
                let mut tracks = Vec::with_capacity(ids.len());
                for &id in &ids {
                    let Some(path) = library
                        .paths_for(&[id])
                        .ok()
                        .and_then(|mut paths| paths.pop())
                    else {
                        continue;
                    };
                    let resolved = projection.as_ref().zip(row_of.as_ref()).and_then(
                        |(projection, row_of)| {
                            let row = *row_of.get(&id)?;
                            let v = projection.resolve(row);
                            Some((
                                v.title.to_owned(),
                                v.artist.to_owned(),
                                v.duration_ms,
                                v.sub,
                            ))
                        },
                    );
                    let (title, artist, duration_ms, sub) = resolved.unwrap_or_else(|| {
                        let title = path
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string());
                        (title, String::new(), 0, 0)
                    });
                    let mut line = title;
                    if !artist.is_empty() {
                        line.push_str(" - ");
                        line.push_str(&artist);
                    }
                    tracks.push(CoverTrack {
                        path,
                        sub,
                        line: line.into(),
                        duration_ms,
                    });
                }
                tracks
            };
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        let focus = cx.focus_handle();
        window.focus(&focus);
        let this = CoverEditor {
            library: state.library,
            tracks,
            baselines: None,
            slots: SLOTS
                .iter()
                .map(|_| Slot {
                    current: Current::None,
                    action: Action::Keep,
                    taken: true,
                })
                .collect(),
            error: None,
            saving: false,
            save_done: 0,
            save_total: 0,
            focus,
            now_art: state.now_art,
            backdrop: WindowBackdrop::default(),
            _backdrop_changed,
        };
        this.read_baselines(window, cx);
        this
    }

    fn read_baselines(&self, window: &mut Window, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self.tracks.iter().map(|track| track.path.clone()).collect();
        cx.spawn_in(window, async move |this, cx| {
            let reads = cx
                .background_executor()
                .spawn(async move {
                    let reads = paths
                        .iter()
                        .map(|path| writer::read_pictures(path))
                        .collect::<Vec<_>>();
                    let kinds: Vec<&'static [PicKind]> = paths
                        .iter()
                        .map(|path| writer::picture_kinds(path))
                        .collect();

                    (reads, kinds)
                })
                .await;
            let (reads, kinds) = reads;
            this.update_in(cx, |this, _, cx| {
                for (slot, kind) in this.slots.iter_mut().zip(SLOTS) {
                    slot.taken = kinds.iter().all(|takes| takes.contains(kind));
                }

                let mut baselines = Vec::with_capacity(reads.len());
                for (read, track) in reads.into_iter().zip(&this.tracks) {
                    match read {
                        Ok(pictures) => baselines.push(pictures),
                        Err(e) => {
                            let name = track
                                .path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| track.path.display().to_string());
                            this.error = Some(format!("{name}: {e}").into());
                            cx.notify();
                            return;
                        }
                    }
                }
                this.fill(baselines, cx);
            })
            .ok();
        })
        .detach();
    }

    fn fill(&mut self, baselines: Vec<FilePictures>, cx: &mut Context<Self>) {
        for (i, kind) in SLOTS.iter().enumerate() {
            let mut present = baselines.iter().map(|pictures| {
                pictures
                    .iter()
                    .find(|(k, _, _)| k == kind)
                    .map(|(_, data, mime)| (data, mime))
            });
            let first = present.next().flatten();
            let agree = present.all(|other| other.map(|(d, _)| d) == first.map(|(d, _)| d));
            self.slots[i].current = match (agree, first) {
                (false, _) => Current::Mixed,
                (true, None) => Current::None,
                (true, Some((data, mime))) => match decode(data, mime) {
                    Some(image) => Current::Image(image),
                    None => Current::Mixed,
                },
            };
        }
        self.baselines = Some(baselines);
        cx.notify();
    }

    fn pick(&mut self, slot: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "cover editor: pick image",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some(rox_i18n::t!("cover-editor-choose-image")),
            },
        );
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    let bytes = std::fs::read(&path).ok()?;
                    let mime = sniff_mime(&bytes)?.to_string();
                    Some((bytes, mime))
                })
                .await;
            this.update_in(cx, |this, _, cx| {
                match loaded {
                    Some((bytes, mime)) => {
                        let image = Arc::new(Image::from_bytes(
                            ImageFormat::from_mime_type(&mime).unwrap_or(ImageFormat::Png),
                            bytes.clone(),
                        ));
                        this.slots[slot].action = Action::Set {
                            bytes: Arc::new(bytes),
                            mime,
                            image,
                        };
                        this.error = None;
                    }
                    None => {
                        this.error = Some(rox_i18n::t!("cover-editor-not-an-image"));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn search_online(&mut self, cx: &mut Context<Self>) {
        let Some(track) = self.tracks.first() else {
            return;
        };
        let key = TrackKey {
            source: local(),
            path: track.path.clone(),
            sub: track.sub,
        };
        let (artist, album) = self
            .library
            .read(cx)
            .meta_for_key(&key)
            .map(|m| (m.artist, m.album))
            .unwrap_or_default();
        crate::cover::matcher::open(
            self.now_art.clone(),
            cx.entity().downgrade(),
            artist,
            album,
            cx,
        );
    }

    pub fn set_front(&mut self, bytes: Vec<u8>, mime: String, cx: &mut Context<Self>) {
        let Some(front) = SLOTS.iter().position(|kind| *kind == PicKind::Front) else {
            return;
        };
        if !self.slots[front].taken {
            self.error = Some(rox_i18n::t!("cover-editor-no-slots"));
            cx.notify();
            return;
        }

        match decode(&bytes, &mime) {
            Some(image) => {
                self.slots[front].action = Action::Set {
                    bytes: Arc::new(bytes),
                    mime,
                    image,
                };
                self.error = None;
            }
            None => self.error = Some(rox_i18n::t!("cover-editor-not-decoded")),
        }
        cx.notify();
    }

    fn removable(&self, slot: usize) -> bool {
        matches!(self.slots[slot].action, Action::Set { .. })
            || (matches!(self.slots[slot].action, Action::Keep)
                && !matches!(self.slots[slot].current, Current::None))
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(baselines), false) = (&self.baselines, self.saving) else {
            return;
        };
        let mut edits = Vec::new();
        for (track, baseline) in self.tracks.iter().zip(baselines) {
            let mut pictures = Vec::new();
            for (i, kind) in SLOTS.iter().enumerate() {
                let current = baseline
                    .iter()
                    .find(|(k, _, _)| k == kind)
                    .map(|(_, d, _)| d);
                match &self.slots[i].action {
                    Action::Keep => {}
                    Action::Remove => {
                        if current.is_some() {
                            pictures.push(PicChange {
                                kind: *kind,
                                data: None,
                            });
                        }
                    }
                    Action::Set { bytes, mime, .. } => {
                        if current != Some(&**bytes) {
                            pictures.push(PicChange {
                                kind: *kind,
                                data: Some(((**bytes).clone(), mime.clone())),
                            });
                        }
                    }
                }
            }
            if !pictures.is_empty() {
                edits.push(Edit {
                    path: track.path.clone(),
                    changes: Vec::new(),
                    pictures,
                });
            }
        }

        // A cue track's cover is its image's, shown for every track cut from it. So the image
        // takes one write, and only when all of those tracks are selected.
        let mut seen: HashSet<PathBuf> = HashSet::new();
        let mut partial = false;
        edits.retain(|edit: &Edit| {
            if !seen.insert(edit.path.clone()) {
                return false;
            }

            let picked: Vec<u16> = self
                .tracks
                .iter()
                .filter(|track| track.path == edit.path && track.sub != 0)
                .map(|track| track.sub)
                .collect();
            if picked.is_empty() {
                return true;
            }

            let whole = writer::cue_tracks(&edit.path)
                .is_some_and(|all| all.iter().all(|n| picked.contains(n)));
            partial |= !whole;
            whole
        });
        if partial {
            self.error = Some(rox_i18n::t!("tag-cue-cover"));
            cx.notify();
            return;
        }

        if edits.is_empty() {
            window.remove_window();
            return;
        }
        self.saving = true;
        self.save_done = 0;
        self.save_total = edits.len();
        self.error = None;
        cx.notify();
        let library = self.library.clone();
        cx.spawn_in(window, async move |this, cx| {
            let mut committed: Vec<Edit> = Vec::new();
            let mut failures = 0usize;
            let mut first_error: Option<String> = None;
            for edit in edits {
                // Noted first so its watch batch is suppressed: apply_edits notes too late.
                if library
                    .update(cx, |library, _| {
                        library.note_self_write([edit.path.clone()])
                    })
                    .is_err()
                {
                    return;
                }
                let (edit, result) = cx
                    .background_executor()
                    .spawn(async move {
                        let r = writer::commit_with(&edit.path, &edit.changes, &edit.pictures);
                        (edit, r)
                    })
                    .await;
                match result {
                    Ok(()) => committed.push(edit),
                    Err(e) => {
                        failures += 1;
                        if first_error.is_none() {
                            let name = edit
                                .path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| edit.path.display().to_string());
                            let reason = rox_services::tag_errors::describe(&e);
                            first_error = Some(format!("{name}: {reason}"));
                        }
                    }
                }
                if this
                    .update(cx, |this, cx| {
                        this.save_done += 1;
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            this.update_in(cx, move |this, window, cx| {
                for edit in &committed {
                    let Some(ix) = this.tracks.iter().position(|t| t.path == edit.path) else {
                        continue;
                    };
                    let Some(baseline) = this.baselines.as_mut().and_then(|b| b.get_mut(ix)) else {
                        continue;
                    };
                    for picture in &edit.pictures {
                        match &picture.data {
                            Some((bytes, mime)) => {
                                match baseline.iter_mut().find(|(k, _, _)| *k == picture.kind) {
                                    Some(entry) => {
                                        entry.1 = bytes.clone();
                                        entry.2 = mime.clone();
                                    }
                                    None => {
                                        baseline.push((picture.kind, bytes.clone(), mime.clone()))
                                    }
                                }
                            }
                            None => baseline.retain(|(k, _, _)| *k != picture.kind),
                        }
                    }
                }
                if !committed.is_empty() {
                    library.update(cx, |library, cx| library.apply_edits(&committed, &[], cx));
                }
                match first_error {
                    None => window.remove_window(),
                    Some(e) => {
                        this.saving = false;
                        this.error = Some(if failures > 1 {
                            rox_i18n::t!(
                                "cover-editor-save-errors",
                                count = failures as u64,
                                error = e
                            )
                        } else {
                            e.into()
                        });
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn track_section(&self) -> Stateful<Div> {
        let mut body = div().flex().flex_col();
        for track in &self.tracks {
            body = body.child(
                div()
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
                            .child(track.line.clone()),
                    )
                    .when(track.duration_ms > 0, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .text_color(palette::text_muted())
                                .child(fmt_ms(track.duration_ms)),
                        )
                    }),
            );
        }
        section(rox_i18n::t!("head-piece-tracks"), None, body)
    }

    fn cover_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let search = providers::art_online().then(|| {
            settings_ui::small_button(
                rox_i18n::t!("cover-editor-search-online"),
                icons::DOWNLOAD,
                self.saving || self.baselines.is_none(),
                cx.listener(|this, _, _, cx| this.search_online(cx)),
            )
            .into_any_element()
        });
        let shown: Vec<usize> = (0..SLOTS.len()).filter(|&i| self.slots[i].taken).collect();
        let notice = match shown.len() {
            0 => Some(rox_i18n::t!("cover-editor-no-slots")),
            n if n < SLOTS.len() => Some(rox_i18n::t!("cover-editor-front-only")),
            _ => None,
        };

        let cards = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .children(shown.chunks(2).map(|pair| {
                let mut row = div()
                    .flex()
                    .flex_row()
                    .gap(tokens::SPACE_MD)
                    .child(self.slot_card(pair[0], cx).flex_1().min_w_0());
                row = match pair.get(1) {
                    Some(&next) => row.child(self.slot_card(next, cx).flex_1().min_w_0()),
                    None => row.child(div().flex_1()),
                };
                row
            }))
            .when_some(notice, |d, notice| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(notice),
                )
            });
        section(
            rox_i18n::t!("cover-editor-section"),
            search,
            div().relative().child(cards).when(self.saving, |d| {
                d.child(div().absolute().inset_0().occlude())
            }),
        )
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let reason: Option<(SharedString, gpui::Rgba)> = if let Some(error) = self.error.clone() {
            Some((error, palette::tone_warn()))
        } else if self.saving {
            let at = (self.save_done + 1).min(self.save_total);
            Some((
                rox_i18n::t!(
                    "cover-editor-saving-progress",
                    done = at as u64,
                    total = self.save_total as u64
                ),
                palette::text_muted(),
            ))
        } else if self.baselines.is_none() {
            Some((rox_i18n::t!("cover-editor-reading"), palette::text_muted()))
        } else {
            None
        };
        let hint = match reason {
            // Shrinks and wraps, so a long refusal can't push the buttons out of the window.
            Some((reason, color)) => div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(color)
                .child(reason)
                .into_any_element(),
            None => kbd_line([
                Seg::Text(rox_i18n::t!("hint-press")),
                Seg::Key(rox_i18n::t!("hint-key-enter")),
                Seg::Text(rox_i18n::t!("hint-to-save")),
            ])
            .text_xs()
            .into_any_element(),
        };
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
            .child(hint)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(settings_ui::small_button(
                        rox_i18n::t!("dialog-save"),
                        icons::CHECK,
                        self.saving || self.baselines.is_none(),
                        cx.listener(|this, _, window, cx| this.save(window, cx)),
                    ))
                    .child(settings_ui::small_button(
                        rox_i18n::t!("settings-common-cancel"),
                        icons::CLOSE,
                        false,
                        cx.listener(|_, _, window, _| window.remove_window()),
                    )),
            )
    }

    fn slot_card(&self, slot: usize, cx: &mut Context<Self>) -> Div {
        let label = slot_label(SLOTS[slot]);
        let content: gpui::AnyElement = match &self.slots[slot].action {
            Action::Set { image, .. } => art(image.clone()).into_any_element(),
            Action::Remove => placeholder(icons::TRASH, rox_i18n::t!("cover-editor-will-remove"))
                .into_any_element(),
            Action::Keep => match &self.slots[slot].current {
                Current::Image(image) => art(image.clone()).into_any_element(),
                Current::Mixed => placeholder(icons::IMAGE, rox_i18n::t!("cover-editor-multiple"))
                    .into_any_element(),
                Current::None => {
                    placeholder(icons::IMAGE, rox_i18n::t!("cover-editor-none")).into_any_element()
                }
            },
        };
        let mut preview = div()
            .group(SLOT_GROUP)
            .id(("cover-slot", slot))
            .relative()
            .w_full()
            .rounded(tokens::RADIUS)
            .border_1()
            .border_color(palette::border())
            .bg(palette::bg_root())
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(content),
            );
        preview.style().aspect_ratio = Some(1.0);
        let preview = preview.when(!self.saving, |d| {
            d.cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| this.pick(slot, window, cx)),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(tokens::SPACE_XS)
                        .bg(palette::alpha(palette::bg_root(), 0xCC))
                        .text_color(palette::text_bright())
                        .opacity(0.)
                        .group_hover(SLOT_GROUP, |s| s.opacity(1.))
                        .child(gpui::svg().path(icons::UPLOAD).size(px(24.)))
                        .child(div().text_xs().child(rox_i18n::t!("cover-editor-replace"))),
                )
        });

        let actions = div()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_XS)
            .when(self.removable(slot), |d| {
                d.child(
                    settings_ui::small_button(
                        rox_i18n::t!("cover-editor-remove"),
                        icons::TRASH,
                        self.saving,
                        cx.listener(move |this, _, window, cx| {
                            this.slots[slot].action = Action::Remove;
                            this.refocus_soon(window, cx);
                            cx.notify();
                        }),
                    )
                    .keyed(("cover-editor-remove", slot)),
                )
            })
            .when(!matches!(self.slots[slot].action, Action::Keep), |d| {
                d.child(
                    settings_ui::small_button(
                        rox_i18n::t!("cover-editor-revert"),
                        icons::CLOSE,
                        self.saving,
                        cx.listener(move |this, _, window, cx| {
                            this.slots[slot].action = Action::Keep;
                            this.refocus_soon(window, cx);
                            cx.notify();
                        }),
                    )
                    .keyed(("cover-editor-revert", slot)),
                )
            });
        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(preview)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(div().text_color(palette::text_muted()).child(label))
                    .child(actions),
            )
    }
}

fn art(image: Arc<Image>) -> Div {
    div()
        .size_full()
        .child(img(image).size_full().object_fit(ObjectFit::Contain))
}

fn placeholder(icon: &'static str, note: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(tokens::SPACE_XS)
        .text_color(palette::text_faint())
        .child(gpui::svg().path(icon).size(px(28.)))
        .child(div().text_xs().child(note.into()))
}

pub(crate) fn decode(bytes: &[u8], mime: &str) -> Option<Arc<Image>> {
    let format = ImageFormat::from_mime_type(mime)?;
    Some(Arc::new(Image::from_bytes(format, bytes.to_vec())))
}

pub(crate) fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

impl CoverEditor {
    fn refocus_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.on_next_frame(window, |this, window, cx| {
            window.focus(&this.focus);
            cx.notify();
        });
    }
}

impl Render for CoverEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .children(self.backdrop.layer(&self.now_art, window, cx))
            .child(
                div()
                    .id("cover-editor-page")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .bg(palette::bg_elevated())
                    .p(tokens::SPACE_MD)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(SECTION_GAP)
                            .child(self.cover_section(cx))
                            .child(self.track_section()),
                    ),
            )
            .child(self.footer(cx))
    }
}
