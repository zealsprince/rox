//! A preview can show anything, a fake of rox's consent card included, so it's only drawn in a
//! frame of its own, no larger than a bounded tile, under a label naming whose it is.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, FocusHandle, Global, KeyDownEvent, ObjectFit, RenderImage,
    SharedString, Window, canvas, div, img, prelude::*, px, size, svg,
};
use gpui_component::tooltip::Tooltip;
use rox_panel_api::spin::Spinner;

use rox_core::settings::{declared, roxo, roxw};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_package::Limits;
use rox_package::preview::{self, Preview, Theme};
use rox_package::text::NAME_MAX;
use rox_panel_api::panel;
use rox_panel_kit::ui as settings_ui;
use rox_plugins::{Loaded, Origin, package};

const THUMB_SIDE: u32 = 320;

const THUMB_CACHE: usize = 48;

const JOBS: usize = 3;

const ROW_W: f32 = 56.;
const ROW_H: f32 = 35.;
pub(crate) const STRIP_W: f32 = 112.;
const STRIP_H: f32 = 70.;

const TILE_MIN: f32 = 88.;
const TILE_MAX: f32 = 256.;

#[derive(Clone, Debug)]
enum Source {
    Folder(PathBuf),
    Archive(PathBuf, Limits),
    Shipped,
    /// The key of the listing the pictures come from.
    Addons(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Set(Arc<SetData>);

impl std::ops::Deref for Set {
    type Target = SetData;

    fn deref(&self) -> &SetData {
        &self.0
    }
}

#[derive(Debug)]
pub(crate) struct SetData {
    name: SharedString,
    source: Source,
    list: Vec<Preview>,
    key: SharedString,
}

impl Set {
    fn new(name: &str, source: Source, list: Vec<Preview>, key: String) -> Option<Set> {
        (!list.is_empty()).then(|| {
            Set(Arc::new(SetData {
                name: plain(name, NAME_MAX).into(),
                source,
                list,
                key: key.into(),
            }))
        })
    }

    pub(crate) fn of_plugin(folder: &Loaded) -> Option<Set> {
        let manifest = folder.manifest.as_ref()?;
        let list = usable(&manifest.name, &manifest.meta.previews);

        let source = match &folder.origin {
            Origin::Package(archive) if folder.dir == *archive => {
                Source::Archive(archive.clone(), package::LIMITS)
            }
            _ => Source::Folder(folder.dir.clone()),
        };

        Set::new(
            &manifest.name,
            source,
            list,
            format!("plugin:{}:{}", folder.id, folder.hash),
        )
    }

    pub(crate) fn of_workspace(dir: &Path, name: &str) -> Option<Set> {
        match crate::workspaces::resolve_in(dir, name)? {
            (bundle, crate::workspaces::Origin::Saved(archive)) => {
                let key = format!("workspace:{}", stamp(&archive));
                Set::new(
                    &bundle.name,
                    Source::Archive(archive, roxw::LIMITS),
                    usable(&bundle.name, &bundle.meta.previews),
                    key,
                )
            }

            (bundle, crate::workspaces::Origin::Shipped(stem)) => {
                let side = |mode, theme| {
                    rox_design::assets::workspace_preview(&stem, mode).map(|path| Preview {
                        file: path.to_string(),
                        caption: String::new(),
                        theme: Some(theme),
                    })
                };
                let mut list: Vec<Preview> = [
                    side(palette::Mode::Light, Theme::Light),
                    side(palette::Mode::Dark, Theme::Dark),
                ]
                .into_iter()
                .flatten()
                .collect();
                list.dedup_by(|a, b| a.file == b.file);

                let title = crate::workspaces::display_title(&bundle.name);
                Set::new(&title, Source::Shipped, list, format!("shipped:{stem}"))
            }
        }
    }

    pub(crate) fn of_object(name: &str, archive: &Path, list: &[Preview]) -> Option<Set> {
        Set::new(
            name,
            Source::Archive(archive.to_path_buf(), roxo::LIMITS),
            usable(name, list),
            format!("object:{}", stamp(archive)),
        )
    }

    pub(crate) fn of_addons(name: &str, from: &str, list: &[Preview]) -> Option<Set> {
        Set::new(
            name,
            Source::Addons(from.to_string()),
            list.iter().take(preview::MAX_COUNT).cloned().collect(),
            format!("addons:{from}"),
        )
    }
}

impl SetData {
    pub(crate) fn first(&self) -> usize {
        preview::pick(&self.list, current_theme()).unwrap_or(0)
    }

    pub(crate) fn len(&self) -> usize {
        self.list.len()
    }

    /// Names the set and the state of its source, so a cache keyed on it reads a changed
    /// archive again.
    pub(crate) fn key(&self) -> &SharedString {
        &self.key
    }

    pub(crate) fn list(&self) -> &[Preview] {
        &self.list
    }

    pub(crate) fn read(&self, index: usize) -> Result<Vec<u8>, String> {
        let picture = self
            .list
            .get(index)
            .ok_or_else(|| "no such preview".to_string())?;

        match &self.source {
            Source::Folder(dir) => preview::read_file(dir, picture),
            Source::Archive(archive, limits) => preview::read_archive(archive, limits, picture),
            Source::Shipped => rox_design::assets::workspace_preview_bytes(&picture.file)
                .map(|bytes| bytes.into_owned())
                .ok_or_else(|| format!("{} isn't shipped", picture.file)),
            Source::Addons(from) => crate::addons::preview(from, &picture.file),
        }
    }

    fn caption(&self, index: usize) -> Option<SharedString> {
        let caption = plain(&self.list.get(index)?.caption, preview::CAPTION_MAX);
        (!caption.is_empty()).then(|| caption.into())
    }
}

fn usable(owner: &str, list: &[Preview]) -> Vec<Preview> {
    static LOGGED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    let (kept, skipped) = preview::sorted(list);
    if !skipped.is_empty() {
        let mut logged = LOGGED.lock().unwrap_or_else(|e| e.into_inner());
        for reason in skipped {
            let line = format!("{}: {reason}", plain(owner, NAME_MAX));
            if !logged.contains(&line) {
                log::warn!("preview: {line}");
                logged.push(line);
            }
        }
    }

    kept
}

fn stamp(path: &Path) -> String {
    let meta = std::fs::metadata(path).ok();
    let len = meta.as_ref().map(|meta| meta.len()).unwrap_or_default();
    let modified = meta
        .and_then(|meta| meta.modified().ok())
        .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|at| at.as_nanos())
        .unwrap_or_default();

    format!("{}:{len}:{modified}", path.display())
}

pub(crate) fn current_theme() -> Theme {
    match palette::mode() {
        palette::Mode::Dark => Theme::Dark,
        palette::Mode::Light => Theme::Light,
    }
}

fn plain(text: &str, max: usize) -> String {
    rox_package::text::plain(text, max, false)
}

pub(crate) fn render_image(bytes: &[u8], fit: Option<u32>) -> Result<Arc<RenderImage>, String> {
    Ok(uploadable(preview::decode(bytes, fit)?))
}

/// The picture resampled to the pixels `size` gives for its own, and the aspect it came with.
pub(crate) fn render_image_at(
    bytes: &[u8],
    size: impl FnOnce((u32, u32)) -> (u32, u32),
) -> Result<(Arc<RenderImage>, f32), String> {
    let mut pixels = preview::decode(bytes, None)?;
    let source = pixels.dimensions();

    let (width, height) = size(source);
    if (width, height) != source {
        let filter = image::imageops::FilterType::CatmullRom;
        pixels = image::imageops::resize(&pixels, width, height, filter);
    }

    Ok((uploadable(pixels), source.0 as f32 / source.1 as f32))
}

/// gpui takes its pixels as BGRA.
fn uploadable(mut pixels: image::RgbaImage) -> Arc<RenderImage> {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }

    Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
}

// ── The thumbnail cache ──

enum Slot {
    Loading,
    Ready(Arc<RenderImage>, u64),
    Failed,
}

#[derive(Default)]
struct Cache {
    slots: HashMap<(SharedString, usize), Slot>,
    queue: VecDeque<(Set, usize)>,
    running: usize,
    tick: u64,
}

impl Global for Cache {}

fn thumb(set: &Set, index: usize, cx: &mut App) -> Option<Arc<RenderImage>> {
    let cache = cx.default_global::<Cache>();
    cache.tick += 1;
    let tick = cache.tick;
    let key = (set.key.clone(), index);

    match cache.slots.get_mut(&key) {
        Some(Slot::Ready(image, used)) => {
            *used = tick;
            return Some(image.clone());
        }
        Some(_) => return None,
        None => {}
    }

    cache.slots.insert(key, Slot::Loading);
    cache.queue.push_back((set.clone(), index));
    pump(cx);

    None
}

fn pump(cx: &mut App) {
    loop {
        let cache = cx.default_global::<Cache>();
        if cache.running >= JOBS {
            return;
        }
        let Some((set, index)) = cache.queue.pop_front() else {
            return;
        };
        cache.running += 1;

        let decoding = cx.background_executor().spawn({
            let set = set.clone();
            async move {
                set.read(index)
                    .and_then(|bytes| render_image(&bytes, Some(THUMB_SIDE)))
            }
        });

        cx.spawn(async move |cx| {
            let decoded = decoding.await;
            cx.update(|cx| landed(set, index, decoded, cx)).ok();
        })
        .detach();
    }
}

fn landed(set: Set, index: usize, decoded: Result<Arc<RenderImage>, String>, cx: &mut App) {
    let cache = cx.default_global::<Cache>();
    cache.running -= 1;
    cache.tick += 1;

    let slot = match decoded {
        Ok(image) => Slot::Ready(image, cache.tick),
        Err(e) => {
            let file = set.list.get(index).map(|p| p.file.as_str()).unwrap_or("?");
            log::warn!("preview: {}: skipping {file}: {e}", set.name);
            Slot::Failed
        }
    };
    cache.slots.insert((set.key.clone(), index), slot);

    let evicted = evict(cache);
    for image in evicted {
        cx.drop_image(image, None);
    }

    pump(cx);
    cx.refresh_windows();
}

fn evict(cache: &mut Cache) -> Vec<Arc<RenderImage>> {
    let mut out = Vec::new();

    loop {
        let ready = cache.slots.iter().filter_map(|(key, slot)| match slot {
            Slot::Ready(_, used) => Some((key.clone(), *used)),
            _ => None,
        });
        let count = ready.clone().count();
        if count <= THUMB_CACHE {
            return out;
        }

        let Some((oldest, _)) = ready.min_by_key(|(_, used)| *used) else {
            return out;
        };
        if let Some(Slot::Ready(image, _)) = cache.slots.remove(&oldest) {
            out.push(image);
        }
    }
}

// ── On a row and on a card ──

fn failed(set: &Set, index: usize, cx: &mut App) -> bool {
    matches!(
        cx.default_global::<Cache>()
            .slots
            .get(&(set.key.clone(), index)),
        Some(Slot::Failed)
    )
}

fn shown_first(set: &Set, cx: &mut App) -> usize {
    let first = set.first();

    (0..set.len())
        .map(|step| (first + step) % set.len())
        .find(|index| !failed(set, *index, cx))
        .unwrap_or(first)
}

fn framed(set: &Set, index: usize, w: f32, h: f32, cx: &mut App) -> gpui::Div {
    let frame = div()
        .flex_none()
        .w(px(w))
        .h(px(h))
        .rounded(tokens::RADIUS)
        .overflow_hidden()
        .border_1()
        .border_color(palette::border_light())
        .bg(palette::bg_control())
        .flex()
        .items_center()
        .justify_center();

    match thumb(set, index, cx) {
        Some(image) => frame.child(img(image).size_full().object_fit(ObjectFit::Cover)),
        None => frame.child(
            svg()
                .path(icons::IMAGE)
                .size(px(14.))
                .text_color(palette::text_faint()),
        ),
    }
}

pub(crate) fn row_thumb(set: Option<Set>, id: &str, cx: &mut App) -> Option<AnyElement> {
    let set = set?;
    let index = shown_first(&set, cx);
    let tip = rox_i18n::t!("previews-thumb-tip", name = set.name.to_string());

    let others: Vec<usize> = (1..set.len())
        .map(|step| (index + step) % set.len())
        .filter(|other| !failed(&set, *other, cx))
        .collect();

    let more = others.first().map(|&next| {
        let base = palette::bg_root_opaque();
        let tip = tip.clone();
        let set = set.clone();
        div()
            .id(SharedString::from(format!("preview-more-{id}")))
            .absolute()
            .right(px(2.))
            .bottom(px(2.))
            .px(tokens::SPACE_XS)
            .rounded_full()
            .bg(palette::alpha(base, 0xA6))
            .hover(|d| d.bg(palette::alpha(base, 0xE6)))
            .cursor_pointer()
            .text_xs()
            .text_color(palette::text_bright())
            .child(format!("+{}", others.len()))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(move |_, _, cx| {
                // The picture under the badge opens the viewer on itself.
                cx.stop_propagation();
                open(set.clone(), next, cx);
            })
    });

    let thumb = framed(&set, index, ROW_W, ROW_H, cx);
    Some(
        div()
            .id(SharedString::from(format!("preview-thumb-{id}")))
            .relative()
            .flex_none()
            .cursor_pointer()
            .child(thumb)
            .children(more)
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(move |_, _, cx| open(set.clone(), index, cx))
            .into_any_element(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct StripRow {
    pictures: usize,
    more: usize,
    w: f32,
}

impl StripRow {
    fn h(&self) -> f32 {
        self.w * STRIP_H / STRIP_W
    }

    fn tiles(&self) -> usize {
        self.pictures + usize::from(self.more > 0)
    }
}

fn strip_layout(count: usize, room: Option<f32>) -> StripRow {
    let Some(room) = room.filter(|_| count > 1) else {
        return StripRow {
            pictures: count,
            more: 0,
            w: STRIP_W,
        };
    };

    let gap = f32::from(tokens::SPACE_XS);
    let fits = (((room + gap) / (TILE_MIN + gap)).floor() as usize).max(2);
    let (pictures, more) = match count <= fits {
        true => (count, 0),
        false => (fits - 1, count - (fits - 1)),
    };

    let mut row = StripRow {
        pictures,
        more,
        w: 0.,
    };
    let tiles = row.tiles() as f32;
    row.w = ((room - gap * (tiles - 1.)) / tiles).min(TILE_MAX);

    row
}

#[derive(IntoElement)]
pub(crate) struct Strip {
    set: Set,
}

impl Strip {
    pub(crate) fn new(set: Option<Set>) -> Option<Strip> {
        set.map(|set| Strip { set })
    }
}

impl RenderOnce for Strip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let set = self.set;

        let shown: Vec<usize> = (0..set.len())
            .filter(|index| !failed(&set, *index, cx))
            .collect();

        let room = window.use_keyed_state(
            SharedString::from(format!("preview-strip-room-{}", set.key)),
            cx,
            |_, _| None::<f32>,
        );
        let row = strip_layout(shown.len(), *room.read(cx));
        let (count, more, w, h) = (row.pictures, row.more, row.w, row.h());
        let tip = rox_i18n::t!("previews-thumb-tip", name = set.name.to_string());

        let mut thumbs: Vec<AnyElement> = shown
            .iter()
            .take(count)
            .map(|&index| {
                let picture = framed(&set, index, w, h, cx);
                let open_set = set.clone();
                let tip = tip.clone();
                div()
                    .id(("preview-strip", index))
                    .flex_none()
                    .cursor_pointer()
                    .child(picture)
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .on_click(move |_, _, cx| open(open_set.clone(), index, cx))
                    .into_any_element()
            })
            .collect();

        if let Some(&next) = shown.get(count).filter(|_| more > 0) {
            let open_set = set.clone();
            thumbs.push(
                div()
                    .id("preview-strip-more")
                    .flex_none()
                    .w(px(w))
                    .h(px(h))
                    .rounded(tokens::RADIUS)
                    .border_1()
                    .border_color(palette::border_light())
                    .bg(palette::bg_control())
                    .hover(|d| d.bg(palette::bg_control_hover()))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(palette::text())
                    .child(format!("+{more}"))
                    .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    .on_click(move |_, _, cx| open(open_set.clone(), next, cx))
                    .into_any_element(),
            );
        }

        // A notify made while the window draws is dropped, so the change lands after the frame.
        let probe = canvas(
            move |bounds, _, cx| {
                let width = f32::from(bounds.size.width);
                if *room.read(cx) != Some(width) {
                    cx.defer(move |cx| {
                        room.update(cx, |room, cx| {
                            *room = Some(width);
                            cx.notify();
                        });
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(0.));

        div().relative().w_full().flex_none().child(probe).child(
            div()
                .max_w_full()
                .overflow_hidden()
                .flex()
                .flex_row()
                .gap(tokens::SPACE_XS)
                .children(thumbs),
        )
    }
}

// ── The viewer ──

struct OpenViewer(gpui::WindowHandle<gpui_component::Root>);

impl Global for OpenViewer {}

pub(crate) fn open(set: Set, index: usize, cx: &mut App) {
    cx.defer(move |cx| open_now(set, index, cx));
}

fn open_now(set: Set, index: usize, cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenViewer>() {
        let handle = open.0;
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }

    let name = set.name.to_string();
    let bounds = Bounds::centered(None, size(px(960.), px(680.)), cx);
    let handle = panel::open_child_window(
        cx,
        move || rox_i18n::t!("previews-window-title", name = name.to_string()),
        bounds,
        Some(size(px(480.), px(360.))),
        move |window, cx| cx.new(|cx| Viewer::new(set, index, window, cx)),
    );
    cx.set_global(OpenViewer(handle));
}

enum Shown {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

struct Viewer {
    set: Set,
    index: usize,
    shown: Shown,
    generation: u64,
    focus: FocusHandle,
}

impl Viewer {
    fn new(set: Set, index: usize, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);

        let me = cx.entity().downgrade();
        rox_panel_api::windows::on_close(window, cx, move |_, cx| {
            if let Some(me) = me.upgrade() {
                me.update(cx, |this, cx| this.release(cx));
            }
            true
        });

        let set_len = set.len();
        let mut viewer = Viewer {
            set,
            index: index.min(set_len.saturating_sub(1)),
            shown: Shown::Loading,
            generation: 0,
            focus,
        };
        viewer.load(cx);
        viewer
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        if let Shown::Ready(image) = std::mem::replace(&mut self.shown, Shown::Loading) {
            cx.drop_image(image, None);
        }
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.release(cx);
        self.generation += 1;
        let generation = self.generation;

        let set = self.set.clone();
        let index = self.index;
        let decoding = cx
            .background_executor()
            .spawn(async move { set.read(index).and_then(|bytes| render_image(&bytes, None)) });

        cx.spawn(async move |this, cx| {
            let decoded = decoding.await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    if let Ok(image) = decoded {
                        cx.drop_image(image, None);
                    }
                    return;
                }

                this.shown = match decoded {
                    Ok(image) => Shown::Ready(image),
                    Err(e) => {
                        let file = this.set.list.get(index).map(|p| p.file.clone());
                        log::warn!(
                            "preview: {}: skipping {}: {e}",
                            this.set.name,
                            file.unwrap_or_default()
                        );
                        Shown::Failed
                    }
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.set.len() as isize;
        if count < 2 {
            return;
        }

        self.index = (self.index as isize + by).rem_euclid(count) as usize;
        self.load(cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.release(cx);
        window.remove_window();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let keys = &event.keystroke;
        if keys.modifiers.modified() {
            return false;
        }

        match keys.key.as_str() {
            "escape" => self.close(window, cx),
            "left" => self.step(-1, cx),
            "right" => self.step(1, cx),
            _ => return false,
        }

        true
    }
}

impl Render for Viewer {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.set.len();
        let caption = self.set.caption(self.index);

        let picture = match &self.shown {
            Shown::Ready(image) => img(image.clone())
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            Shown::Loading => Spinner::new().into_any_element(),
            Shown::Failed => div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("previews-failed"))
                .into_any_element(),
        };

        let header = div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_b_1()
            .border_color(palette::border())
            .child(
                svg()
                    .path(icons::IMAGE)
                    .size(px(14.))
                    .flex_none()
                    .text_color(palette::text_muted()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(palette::text_bright())
                    .child(rox_i18n::t!(
                        "previews-from",
                        name = self.set.name.to_string()
                    )),
            )
            .when(count > 1, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!(
                            "previews-count",
                            at = self.index as u64 + 1,
                            count = count as u64
                        )),
                )
            });

        let footer = div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_t_1()
            .border_color(palette::border())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .italic()
                    .text_color(palette::text_muted())
                    .children(caption),
            )
            .when(count > 1, |d| {
                d.child(
                    settings_ui::small_button(
                        rox_i18n::t!("previews-previous"),
                        icons::CHEVRON_LEFT,
                        false,
                        cx.listener(|this, _, _, cx| this.step(-1, cx)),
                    )
                    .keyed("preview-previous"),
                )
                .child(
                    settings_ui::small_button(
                        rox_i18n::t!("previews-next"),
                        icons::CHEVRON_RIGHT,
                        false,
                        cx.listener(|this, _, _, cx| this.step(1, cx)),
                    )
                    .keyed("preview-next"),
                )
            })
            .child(
                settings_ui::small_button(
                    rox_i18n::t!("previews-close"),
                    icons::CLOSE,
                    false,
                    cx.listener(|this, _, window, cx| this.close(window, cx)),
                )
                .keyed("preview-close"),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette::bg_root_opaque())
            .text_color(palette::text())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.key(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p(tokens::SPACE_MD)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(picture),
            )
            .child(footer)
    }
}

impl gpui::Focusable for Viewer {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

// ── The packer's report ──

pub(crate) fn packed_line(path: &Path, previews: &[preview::Packed]) -> SharedString {
    let path = path.display().to_string();
    if previews.is_empty() {
        return rox_i18n::t!("settings-plugins-packed", path = path);
    }

    let bytes: u64 = previews.iter().map(|packed| packed.bytes).sum();
    rox_i18n::t!(
        "previews-packed",
        path = path,
        count = previews.len() as u64,
        size = rox_core::fmt::fmt_bytes(bytes)
    )
}

// ── Capture ──

const CAPTURE_SIDE: u32 = 1920;

const CAPTURE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

const THEME_SETTLE: std::time::Duration = std::time::Duration::from_millis(300);

pub(crate) type Pictures = Vec<(Preview, Vec<u8>)>;

pub(crate) fn can_capture() -> bool {
    cfg!(any(target_os = "linux", target_os = "freebsd"))
}

pub(crate) fn capture_look(both: bool, cx: &mut App) -> gpui::Task<Result<Pictures, String>> {
    let Some((window, _)) = rox_panel_api::windows::front_workspace(cx) else {
        return gpui::Task::ready(Err("no workspace window is open".into()));
    };

    cx.spawn(async move |cx| {
        let design = rox_core::settings::design_mode();
        if design {
            cx.update(|cx| declared::DESIGN_MODE.apply(false, cx))
                .map_err(|e| e.to_string())?;
            cx.background_executor().timer(THEME_SETTLE).await;
        }

        let frames = grab_themes(window, both, cx).await;
        if design {
            cx.update(|cx| declared::DESIGN_MODE.apply(true, cx))
                .map_err(|e| e.to_string())?;
        }
        let frames = frames?;

        cx.background_executor()
            .spawn(async move {
                frames
                    .into_iter()
                    .map(|(theme, frame)| encode(theme, frame))
                    .collect()
            })
            .await
    })
}

async fn grab_themes(
    window: gpui::AnyWindowHandle,
    both: bool,
    cx: &mut gpui::AsyncApp,
) -> Result<Vec<(Theme, gpui::FrameCapture)>, String> {
    let now = current_theme();
    let mut frames = vec![(now, grab(window, cx).await?)];

    if both {
        let other = match now {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        };
        cx.update(|cx| palette::set_mode(mode_of(other), std::time::Duration::ZERO, cx))
            .map_err(|e| e.to_string())?;

        cx.background_executor()
            .timer(THEME_SETTLE + palette::theme_ease())
            .await;

        let shot = grab(window, cx).await;
        cx.update(|cx| palette::set_mode(mode_of(now), std::time::Duration::ZERO, cx))
            .map_err(|e| e.to_string())?;
        frames.push((other, shot?));
    }

    Ok(frames)
}

fn mode_of(theme: Theme) -> palette::Mode {
    match theme {
        Theme::Dark => palette::Mode::Dark,
        Theme::Light => palette::Mode::Light,
    }
}

async fn grab(
    window: gpui::AnyWindowHandle,
    cx: &mut gpui::AsyncApp,
) -> Result<gpui::FrameCapture, String> {
    let asked = cx
        .update_window(window, |_, window, _| window.request_frame_capture())
        .map_err(|e| e.to_string())?;
    if !asked {
        return Err("this platform can't read a window back".into());
    }

    let started = std::time::Instant::now();
    while started.elapsed() < CAPTURE_WAIT {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(16))
            .await;

        let taken = cx
            .update_window(window, |_, window, _| window.take_frame_capture())
            .map_err(|e| e.to_string())?;
        if let Some(frame) = taken {
            return Ok(frame);
        }
    }

    Err("the window drew no frame to capture".into())
}

fn encode(theme: Theme, frame: gpui::FrameCapture) -> Result<(Preview, Vec<u8>), String> {
    let image = image::RgbaImage::from_raw(frame.width, frame.height, frame.rgba)
        .ok_or_else(|| "the capture isn't the size it says".to_string())?;
    let image = image::DynamicImage::ImageRgba8(image);
    let image = match frame.width.max(frame.height) > CAPTURE_SIDE {
        true => image.resize(
            CAPTURE_SIDE,
            CAPTURE_SIDE,
            image::imageops::FilterType::Triangle,
        ),
        false => image,
    };
    let stem = match theme {
        Theme::Dark => "dark",
        Theme::Light => "light",
    };

    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;

    let (file, bytes) = match png.len() as u64 <= preview::MAX_BYTES {
        true => (format!("{}{stem}.png", preview::DIR), png),
        false => {
            let mut jpeg = Vec::new();
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85);
            image::DynamicImage::ImageRgb8(image.to_rgb8())
                .write_with_encoder(encoder)
                .map_err(|e| e.to_string())?;
            (format!("{}{stem}.jpg", preview::DIR), jpeg)
        }
    };

    preview::check(&file, &bytes)?;

    Ok((
        Preview {
            file,
            caption: String::new(),
            theme: Some(theme),
        },
        bytes,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_is_one_plain_capped_line() {
        assert_eq!(
            plain("  Night\nmode \u{202e}reversed ", 64),
            "Night mode reversed"
        );
        assert_eq!(plain("abcdefgh", 6), "abc...");
        assert_eq!(plain("\u{200f}\u{2066}", 10), "");
    }

    /// The author's panel inside each card: the card's width less its padding and the panel's.
    const ROOMS: [f32; 2] = [
        crate::package_card::WIDTH - 52.,
        crate::enable_card::WIDTH - 52.,
    ];

    #[test]
    fn a_strip_fills_the_row_with_even_tiles() {
        let gap = f32::from(tokens::SPACE_XS);

        for room in ROOMS {
            for count in 2..=preview::MAX_COUNT {
                let row = strip_layout(count, Some(room));
                let tiles = row.tiles() as f32;
                let used = row.w * tiles + gap * (tiles - 1.);

                assert_eq!(row.pictures + row.more, count, "{count} at {room}");
                assert!((used - room).abs() < 0.01, "{count} at {room}: {used}");
                assert!(row.w <= TILE_MAX, "{count} at {room}: {}", row.w);
                assert!(row.w >= TILE_MIN, "{count} at {room}: {}", row.w);
                assert!((row.h() * STRIP_W / STRIP_H - row.w).abs() < 0.01);
            }
        }
    }

    #[test]
    fn a_strip_counts_what_doesnt_fit_in_a_tile_after_the_rest() {
        let [apply, consent] = ROOMS;

        assert_eq!((strip_layout(4, Some(apply)).pictures), 4);
        assert_eq!(strip_layout(5, Some(apply)).more, 2, "three, then +2");
        assert_eq!(strip_layout(6, Some(apply)).more, 3);

        assert_eq!(strip_layout(5, Some(consent)).more, 0);
        assert_eq!(strip_layout(6, Some(consent)).pictures, 4, "four, then +2");
        assert_eq!(strip_layout(6, Some(consent)).more, 2);
    }

    #[test]
    fn a_strip_tile_stops_growing_at_the_bound() {
        assert_eq!(strip_layout(2, Some(1200.)).w, TILE_MAX);

        let lone = strip_layout(1, Some(ROOMS[1]));
        assert_eq!((lone.pictures, lone.more, lone.w), (1, 0, STRIP_W));

        assert_eq!(strip_layout(5, None).w, STRIP_W);
    }
}
