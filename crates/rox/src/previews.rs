//! Previews on screen: the screenshots a plugin, a renderer, a workspace, an
//! object or a catalog entry carries of itself, as a thumbnail on a list
//! row, a strip on a card, and a viewer window that shows them larger. The
//! rules every picture is held to live in [`rox_package::preview`].
//!
//! A preview is the package's claim about itself and can show anything,
//! a fake of rox's own consent card included. So a picture is only ever
//! drawn at a fixed small size inside a frame of its own, under a label
//! that names whose picture it is, and the one thing a click on it does is
//! open the viewer. The viewer is a window of rox's: its header, its
//! buttons and the count are rox's words around the package's picture,
//! never over it. A renderer's previews are read by rox, never by the
//! renderer.
//!
//! Every read and decode runs on the background executor. A picture that
//! fails a rule is skipped with a line in the log, once, and its slot shows
//! nothing. Thumbnails are kept in one cache across windows and evicted
//! least recently used, and the viewer holds only the picture in front of
//! it, so neither grows with use.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Context, FocusHandle, Global, KeyDownEvent, ObjectFit, RenderImage,
    SharedString, Window, canvas, div, img, prelude::*, px, size, svg,
};
use gpui_component::spinner::Spinner;
use gpui_component::tooltip::Tooltip;

use rox_core::settings::{roxo, roxw};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_package::Limits;
use rox_package::preview::{self, Preview, Theme};
use rox_package::text::NAME_MAX;
use rox_panel_api::panel;
use rox_panel_kit::ui as settings_ui;
use rox_plugins::{Loaded, Origin, package};

/// The longer side a thumbnail is decoded to: twice the largest one drawn,
/// for a HiDPI screen.
const THUMB_SIDE: u32 = 320;

/// Thumbnails kept decoded across every window. Each is at most 400 KB.
const THUMB_CACHE: usize = 48;

/// Reads and decodes at once, so a page of rows doesn't start dozens.
const JOBS: usize = 3;

/// Row thumbnail and strip thumbnail sizes. Small on purpose: nothing a
/// package draws can grow past these on rox's own surfaces.
const ROW_W: f32 = 56.;
const ROW_H: f32 = 35.;
const STRIP_W: f32 = 112.;
const STRIP_H: f32 = 70.;

/// Where a set's pictures are read from.
#[derive(Clone, Debug)]
enum Source {
    /// A plugin's folder or the unpacked copy rox runs it from.
    Folder(PathBuf),
    /// A package that never unpacked, a saved workspace or an installed
    /// object, read under that format's limits.
    Archive(PathBuf, Limits),
    /// A shipped look's own pictures, compiled in. Each entry's `file` is
    /// its asset path.
    Shipped,
    /// The catalog's origin, through its capped and cached fetch. Only ever
    /// built from the Catalog window.
    Catalog,
}

/// One package's pictures and where they come from. Cheap to clone, since
/// every thumbnail and card holds one.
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
    /// The package's name, cleaned, for the labels around its pictures.
    name: SharedString,
    source: Source,
    list: Vec<Preview>,
    /// Changes whenever the package does, so a changed picture is read anew.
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

    /// A plugin's or a renderer's, from the folder the scan read. Keyed on
    /// its hash, which covers every picture.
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

    /// A saved workspace's own pictures, or a shipped one's light and dark.
    pub(crate) fn of_workspace(name: &str) -> Option<Set> {
        match crate::workspaces::resolve_with_origin(name)? {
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

    /// An installed object's pictures.
    pub(crate) fn of_object(name: &str, archive: &Path, list: &[Preview]) -> Option<Set> {
        Set::new(
            name,
            Source::Archive(archive.to_path_buf(), roxo::LIMITS),
            usable(name, list),
            format!("object:{}", stamp(archive)),
        )
    }

    /// A catalog entry's, as its record lists them.
    pub(crate) fn of_catalog(name: &str, list: &[Preview]) -> Option<Set> {
        Set::new(
            name,
            Source::Catalog,
            list.iter().take(preview::MAX_COUNT).cloned().collect(),
            "catalog".into(),
        )
    }
}

impl SetData {
    /// The one to show where there's room for one, in the current theme.
    pub(crate) fn first(&self) -> usize {
        preview::pick(&self.list, current_theme()).unwrap_or(0)
    }

    pub(crate) fn len(&self) -> usize {
        self.list.len()
    }

    /// The picture's bytes, undecoded. Blocking.
    fn read(&self, index: usize) -> Result<Vec<u8>, String> {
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
            Source::Catalog => crate::catalog::preview(&picture.file),
        }
    }

    fn caption(&self, index: usize) -> Option<SharedString> {
        let caption = plain(&self.list.get(index)?.caption, preview::CAPTION_MAX);
        (!caption.is_empty()).then(|| caption.into())
    }
}

/// The entries a reader shows. Each reason one was left out is logged
/// once a session, since a set is built on every draw of its row.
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

/// A file's length and modified time, so a replaced archive reads anew.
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

/// Text from the package as a label shows it, one line.
fn plain(text: &str, max: usize) -> String {
    rox_package::text::plain(text, max, false)
}

/// Decoded under the preview caps, shrunk to `fit`, in the BGRA gpui
/// draws, the same swizzle the canvas's own decode does.
pub(crate) fn render_image(bytes: &[u8], fit: Option<u32>) -> Result<Arc<RenderImage>, String> {
    let mut pixels = preview::decode(bytes, fit)?;
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }

    Ok(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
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

/// The thumbnail for picture `index`, or None while it decodes or when it
/// failed. Asking starts the decode.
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

    // Outside any window's draw, so every window's atlas lets go.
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

/// The picture that suits the theme, or the next after it that didn't fail.
fn shown_first(set: &Set, cx: &mut App) -> usize {
    let first = set.first();

    (0..set.len())
        .map(|step| (first + step) % set.len())
        .find(|index| !failed(set, *index, cx))
        .unwrap_or(first)
}

/// A picture in its frame at a fixed size, or the frame alone while it
/// loads or when it failed.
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

/// A list row's thumbnail: the picture that suits the theme, which opens
/// the viewer on a click. When the package carries more, a count follows it
/// that opens the viewer on the next one. None for a package that carries
/// none.
pub(crate) fn row_thumb(set: Option<Set>, id: &str, cx: &mut App) -> Option<AnyElement> {
    let set = set?;
    let index = shown_first(&set, cx);
    let tip = rox_i18n::t!("previews-thumb-tip", name = set.name.to_string());

    // The others that load, counted from the one on show, as the viewer's
    // Next steps through them.
    let others: Vec<usize> = (1..set.len())
        .map(|step| (index + step) % set.len())
        .filter(|other| !failed(&set, *other, cx))
        .collect();

    let thumb = framed(&set, index, ROW_W, ROW_H, cx);
    let open_set = set.clone();
    let shown = div()
        .id(SharedString::from(format!("preview-thumb-{id}")))
        .flex_none()
        .cursor_pointer()
        .child(thumb)
        .tooltip({
            let tip = tip.clone();
            move |window, cx| Tooltip::new(tip.clone()).build(window, cx)
        })
        .on_click(move |_, _, cx| open(open_set.clone(), index, cx));

    let more = others.first().map(|&next| {
        div()
            .id(SharedString::from(format!("preview-more-{id}")))
            .flex_none()
            .cursor_pointer()
            .text_xs()
            .text_color(palette::text_muted())
            .hover(|d| d.text_color(palette::text()))
            .child(format!("+{}", others.len()))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(move |_, _, cx| open(set.clone(), next, cx))
    });

    Some(
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(shown)
            .children(more)
            .into_any_element(),
    )
}

/// How a strip `room` pixels wide shows `count` pictures: how many as
/// thumbnails, and how many more the tile after them stands for. With the
/// room not measured yet, all of them, clipped at the edge for a frame.
fn strip_layout(count: usize, room: Option<f32>) -> (usize, usize) {
    let Some(room) = room else {
        return (count, 0);
    };

    let gap = f32::from(tokens::SPACE_XS);
    let fits = (((room + gap) / (STRIP_W + gap)).floor() as usize).max(2);
    match count <= fits {
        true => (count, 0),
        false => (fits - 1, count - (fits - 1)),
    }
}

/// The strip on a card: every picture small, in an area set apart under a
/// label that names whose pictures they are. What doesn't fit the card's
/// width ends in a tile that counts the rest and opens the viewer on the
/// first of them, where Next reaches each. A click on a picture opens the
/// viewer on that picture.
#[derive(IntoElement)]
pub(crate) struct Strip {
    set: Set,
}

impl Strip {
    /// None for a package that carries no pictures.
    pub(crate) fn new(set: Option<Set>) -> Option<Strip> {
        set.map(|set| Strip { set })
    }
}

impl RenderOnce for Strip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let set = self.set;
        // A picture that failed its rules leaves the strip; the log says why.
        let shown: Vec<usize> = (0..set.len())
            .filter(|index| !failed(&set, *index, cx))
            .collect();

        // The row's width as the frame before laid it out.
        let room = window.use_keyed_state(
            SharedString::from(format!("preview-strip-room-{}", set.key)),
            cx,
            |_, _| None::<f32>,
        );
        let (count, more) = strip_layout(shown.len(), *room.read(cx));

        let mut thumbs: Vec<AnyElement> = shown
            .iter()
            .take(count)
            .map(|&index| {
                let picture = framed(&set, index, STRIP_W, STRIP_H, cx);
                let open_set = set.clone();
                div()
                    .id(("preview-strip", index))
                    .flex_none()
                    .cursor_pointer()
                    .child(picture)
                    .on_click(move |_, _, cx| open(open_set.clone(), index, cx))
                    .into_any_element()
            })
            .collect();

        if let Some(&next) = shown.get(count).filter(|_| more > 0) {
            let tip = rox_i18n::t!("previews-thumb-tip", name = set.name.to_string());
            let open_set = set.clone();
            thumbs.push(
                div()
                    .id("preview-strip-more")
                    .flex_none()
                    .w(px(STRIP_W))
                    .h(px(STRIP_H))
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

        // Measures the room once laid out. A change lands after the frame,
        // since a notify made while the window draws is dropped.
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
        .left(tokens::SPACE_SM)
        .right_0()
        .h(px(0.));

        div()
            .relative()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_start()
            .gap(tokens::SPACE_XS)
            .pl(tokens::SPACE_SM)
            .border_l(px(2.))
            .border_color(palette::border_light())
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(rox_i18n::t!("previews-from", name = set.name.to_string())),
            )
            .child(probe)
            .child(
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

/// The viewer on picture `index`, in a window of its own. One viewer at a
/// time: a second open closes the first.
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
    /// Drops a decode that lands after the viewer moved on.
    generation: u64,
    focus: FocusHandle,
}

impl Viewer {
    fn new(set: Set, index: usize, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);

        // The OS close button skips Escape's path, so the picture is let go
        // here too.
        let me = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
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

/// The pack toast: where it went, and what the pictures came to.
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

/// The longer side a captured screenshot is kept at. A 4K window still
/// fits the preview caps whole, and this keeps a look's file small.
const CAPTURE_SIDE: u32 = 1920;

/// How long a capture waits for its frame before it gives up.
const CAPTURE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// How long the other theme gets to paint before it's captured.
const THEME_SETTLE: std::time::Duration = std::time::Duration::from_millis(300);

/// Pictures taken for a card, each with the entry that names it.
pub(crate) type Pictures = Vec<(Preview, Vec<u8>)>;

/// Whether this build can read a window back. Only the renderer rox uses on
/// Linux and FreeBSD can, so elsewhere an export never offers it.
pub(crate) fn can_capture() -> bool {
    cfg!(any(target_os = "linux", target_os = "freebsd"))
}

/// Screenshots of the front workspace window for a workspace's card: one in
/// the theme showing now, and with `both` one in the other, put back after,
/// each with design mode's chrome out of the picture.
/// The other theme is shown without an ease and without touching the saved
/// theme. Encoded as PNG, or JPEG where a PNG would be over the cap.
pub(crate) fn capture_look(both: bool, cx: &mut App) -> gpui::Task<Result<Pictures, String>> {
    let Some((window, _)) = rox_panel_api::windows::front_workspace(cx) else {
        return gpui::Task::ready(Err("no workspace window is open".into()));
    };

    cx.spawn(async move |cx| {
        // The look as its users see it: design mode's headers and outlines
        // are hidden for the capture and put back after, whatever it answers.
        let design = rox_core::settings::design_mode();
        if design {
            cx.update(|cx| rox_core::settings::set_design_mode(false, cx))
                .map_err(|e| e.to_string())?;
            cx.background_executor().timer(THEME_SETTLE).await;
        }

        let frames = grab_themes(window, both, cx).await;
        if design {
            cx.update(|cx| rox_core::settings::set_design_mode(true, cx))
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

/// A frame in the theme showing, and with `both` one in the other, which
/// is put back after either way.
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
        // The palette cuts, and a canvas item that follows the theme still
        // fades over the look's own ease.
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

/// The window's next frame, read back.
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

    // Held to the rules any reader holds it to.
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

    #[test]
    fn a_strip_counts_what_doesnt_fit_in_a_tile_after_the_rest() {
        // 344 pixels hold three 112-pixel pictures with their gaps.
        assert_eq!(strip_layout(3, Some(344.)), (3, 0));
        assert_eq!(strip_layout(5, Some(344.)), (2, 3), "two, then +3");
        assert_eq!(strip_layout(6, Some(344.)), (2, 4));

        // A wider card shows more before the tile, and all six at 700.
        assert_eq!(strip_layout(6, Some(600.)), (4, 2));
        assert_eq!(strip_layout(6, Some(700.)), (6, 0));

        // The narrowest card still shows one picture beside the tile.
        assert_eq!(strip_layout(5, Some(200.)), (1, 4));

        // Before the first layout it shows them all.
        assert_eq!(strip_layout(5, None), (5, 0));
    }
}
