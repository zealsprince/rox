use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Asset as _, Context, Div, Entity, EntityId, EventEmitter, ImageAssetLoader,
    ImageCache, ImageCacheError, MouseButton, MouseDownEvent, ObjectFit, PathPromptOptions, Pixels,
    RenderImage, Resource, ScrollStrategy, SharedString, Stateful, Subscription,
    UniformListScrollHandle, WeakEntity, Window, canvas, div, hash, image_cache, img, prelude::*,
    px, svg, uniform_list,
};
use gpui_component::input::{Enter, Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::tooltip::Tooltip;
use gpui_component::{Icon, Sizable as _};

use rox_core::settings as core_settings;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::folders::{Node, build_roots, sum_counts};
use rox_library::sort::natural_cmp;
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::ui as settings_ui;

#[cfg(test)]
const PRESET_ROWS: usize = 200;

/// Matches the folder tree panel's indent.
const PRESET_INDENT: f32 = 14.;

/// The folder tree panel's row height.
const ROW_H: Pixels = px(26.);

const CELL_MIN_W: Pixels = px(136.);
const CELL_GAP: Pixels = px(8.);

const CELL_PAD: Pixels = px(4.);
const CELL_LABEL_H: Pixels = px(18.);

#[derive(Clone, Copy, Debug, PartialEq)]
struct CellSize {
    columns: usize,
    w: Pixels,
    h: Pixels,
    thumb_h: Pixels,
}

impl CellSize {
    fn fit(width: Pixels) -> CellSize {
        let gap = f32::from(CELL_GAP);
        let width = f32::from(width).max(f32::from(CELL_MIN_W));
        let columns = ((width + gap) / (f32::from(CELL_MIN_W) + gap))
            .floor()
            .max(1.0) as usize;
        let w = (width - gap * (columns as f32 - 1.0)) / columns as f32;
        let thumb_w = w - f32::from(CELL_PAD) * 2.0;
        let thumb_h = (thumb_w * 9.0 / 16.0).round();
        let h = thumb_h + f32::from(CELL_PAD) * 3.0 + f32::from(CELL_LABEL_H);
        CellSize {
            columns,
            w: px(w.floor()),
            h: px(h),
            thumb_h: px(thumb_h),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Tree,
    Grid,
}

const FAILED_TOOLTIP_W: Pixels = px(300.);

const NOTE_DETAIL_CHARS: usize = 240;

const THUMB_POLL: Duration = Duration::from_millis(300);

const SHIPPED_LOGO: Pixels = px(36.);

/// A window's own image cache keeps everything it loaded: a 100k-preset pack runs it out of texture
/// memory.
const THUMB_CACHE: usize = 240;

struct ThumbCache {
    me: WeakEntity<ThumbCache>,
    room: usize,
    loaded: HashMap<u64, Arc<RenderImage>>,
    used: HashMap<u64, u64>,
    tick: u64,
    pending: HashSet<u64>,
}

impl ThumbCache {
    fn new(cx: &mut Context<Self>) -> Self {
        ThumbCache {
            me: cx.entity().downgrade(),
            room: THUMB_CACHE,
            loaded: HashMap::new(),
            used: HashMap::new(),
            tick: 0,
            pending: HashSet::new(),
        }
    }

    /// A cache smaller than one screen of cells evicts thumbnails it is still drawing. Each one
    /// reloads and evicts the next, and the window never stops repainting. A 2586x1456 window
    /// shows 18 columns by 13 rows, which is past the floor.
    fn fit(&mut self, shown: usize) {
        self.room = THUMB_CACHE.max(shown * 2);
    }

    fn evict(&mut self, cx: &mut App) {
        while self.loaded.len() > self.room {
            let Some(oldest) = self
                .used
                .iter()
                .min_by_key(|(_, at)| **at)
                .map(|(key, _)| *key)
            else {
                break;
            };
            self.used.remove(&oldest);
            if let Some(image) = self.loaded.remove(&oldest) {
                cx.drop_image(image, None);
            }
        }
    }
}

impl ImageCache for ThumbCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let key = hash(resource);
        self.tick += 1;
        if let Some(image) = self.loaded.get(&key) {
            self.used.insert(key, self.tick);
            return Some(Ok(image.clone()));
        }
        if self.pending.contains(&key) {
            return None;
        }
        self.pending.insert(key);
        let view = window.current_view();
        let me = self.me.clone();
        let load = ImageAssetLoader::load(resource.clone(), cx);
        cx.spawn(async move |cx| {
            let result = load.await;
            me.update(cx, |cache, cx| {
                if let Ok(image) = result {
                    cache.pending.remove(&key);
                    cache.tick += 1;
                    cache.used.insert(key, cache.tick);
                    cache.loaded.insert(key, image);
                    cache.evict(cx);
                }

                App::notify(cx, view);
            })
            .ok();
        })
        .detach();
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Thumb {
    Ready(PathBuf),
    Pending,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresetNote {
    WarpShader(String),
    CompositeShader(String),
    Texture(String),
}

pub trait Thumbnails: 'static {
    fn thumb(&self, preset: &Path) -> Thumb;

    fn notes(&self, preset: &Path) -> Vec<PresetNote>;

    fn want(&self, presets: Vec<PathBuf>);

    fn generation(&self) -> u64;

    fn loaded(&self, preset: &Path);
}

pub fn preset_label(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

pub fn folder_label(folder: &Path, roots: &[PathBuf]) -> String {
    roots
        .iter()
        .filter_map(|root| folder.strip_prefix(root).ok())
        .map(|relative| relative.to_string_lossy().into_owned())
        .filter(|relative| !relative.is_empty())
        .min_by_key(String::len)
        .unwrap_or_else(|| folder.to_string_lossy().into_owned())
}

/// Forward slashes on every platform, so the value matches on whichever machine it lands on.
pub fn relative_to_roots(path: &Path, roots: &[PathBuf]) -> Option<String> {
    roots
        .iter()
        .filter_map(|root| path.strip_prefix(root).ok())
        .map(|relative| {
            relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/")
        })
        .filter(|relative| !relative.is_empty())
        .min_by_key(String::len)
}

pub fn find_folder_by_relative(
    folders: &[PathBuf],
    roots: &[PathBuf],
    relative: &str,
) -> Option<PathBuf> {
    if let Some(exact) = folders
        .iter()
        .find(|folder| relative_to_roots(folder, roots).as_deref() == Some(relative))
    {
        return Some(exact.clone());
    }
    let name = relative.rsplit('/').next()?;
    folders
        .iter()
        .find(|folder| {
            folder
                .file_name()
                .is_some_and(|file| file.to_string_lossy() == name)
        })
        .cloned()
}

pub fn open_presets_folder(cx: &mut App) {
    let folder = core_settings::milkdrop_dir().join("presets");
    std::fs::create_dir_all(&folder).ok();
    rox_core::desktop::open_with_system(cx, "milkdrop: open presets folder", &folder);
}

pub fn open_textures_folder(cx: &mut App) {
    let folder = core_settings::milkdrop_dir().join("textures");
    std::fs::create_dir_all(&folder).ok();
    rox_core::desktop::open_with_system(cx, "milkdrop: open textures folder", &folder);
}

pub fn add_preset_folder<V: 'static>(window: &mut Window, cx: &mut Context<V>) {
    let rx = rox_core::desktop::prompt_for_paths(
        cx,
        "milkdrop: add preset folder",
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
        let Some(path) = paths.pop() else {
            return;
        };

        this.update(cx, |_, cx| {
            let mut roots = core_settings::milkdrop_roots();
            if !roots.contains(&path) {
                roots.push(path);
                core_settings::set_milkdrop_roots(roots);
                cx.notify();
            }
        })
        .ok();
    })
    .detach();
}

pub fn failure_text(preset: &Path, message: &str) -> String {
    if !preset.is_file() {
        return rox_i18n::t!("milkdrop-preset-missing").to_string();
    }

    clean_reason(preset, message)
}

fn clean_reason(preset: &Path, message: &str) -> String {
    let reason = match message.split_once("] ") {
        Some((tag, rest)) if tag.starts_with('[') => rest,
        _ => message,
    };
    let whole = preset.to_string_lossy();
    let name = preset
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_default();

    reason.replace(whole.as_ref(), name.as_ref())
}

fn missing_textures(notes: &[PresetNote]) -> Vec<&str> {
    let mut names: Vec<&str> = Vec::new();
    for note in notes {
        if let PresetNote::Texture(name) = note
            && !names.contains(&name.as_str())
        {
            names.push(name);
        }
    }
    names
}

pub fn misses_texture(notes: &[PresetNote]) -> bool {
    !missing_textures(notes).is_empty()
}

pub fn note_lines(notes: &[PresetNote]) -> Vec<SharedString> {
    let mut lines = Vec::new();
    if notes
        .iter()
        .any(|note| matches!(note, PresetNote::WarpShader(_)))
    {
        lines.push(rox_i18n::t!("milkdrop-note-warp"));
    }
    if notes
        .iter()
        .any(|note| matches!(note, PresetNote::CompositeShader(_)))
    {
        lines.push(rox_i18n::t!("milkdrop-note-composite"));
    }

    let textures = missing_textures(notes);
    if !textures.is_empty() {
        let names = textures
            .iter()
            .map(|name| format!("\"{name}\""))
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(rox_i18n::t!(
            "milkdrop-note-texture",
            count = textures.len() as i64,
            names = names
        ));
    }
    lines
}

pub fn note_details(preset: &Path, notes: &[PresetNote]) -> Vec<SharedString> {
    let mut details: Vec<SharedString> = notes
        .iter()
        .filter_map(|note| match note {
            PresetNote::WarpShader(detail) | PresetNote::CompositeShader(detail) => Some(detail),
            PresetNote::Texture(_) => None,
        })
        .filter(|detail| !detail.trim().is_empty())
        .map(|detail| SharedString::from(clip(&clean_reason(preset, detail), NOTE_DETAIL_CHARS)))
        .collect();

    if misses_texture(notes) {
        let folder = core_settings::milkdrop_dir().join("textures");
        details.push(rox_i18n::t!(
            "milkdrop-note-texture-where",
            folder = folder.to_string_lossy().into_owned()
        ));
    }
    details
}

fn clip(text: &str, max: usize) -> String {
    let folded = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if folded.chars().count() <= max {
        return folded;
    }

    let mut cut: String = folded.chars().take(max).collect();
    cut.push_str("...");
    cut
}

pub fn skipped_line(skipped: &[(String, usize)]) -> Option<SharedString> {
    if skipped.is_empty() {
        return None;
    }

    let count: usize = skipped.iter().map(|(_, count)| count).sum();
    let kinds = skipped
        .iter()
        .map(|(kind, count)| format!("{count} .{kind}"))
        .collect::<Vec<_>>()
        .join(", ");

    Some(rox_i18n::t!(
        "milkdrop-skipped",
        count = count as i64,
        kinds = kinds
    ))
}

pub fn skipped_archive(skipped: &[(String, usize)]) -> bool {
    const ARCHIVES: &[&str] = &["7z", "bz2", "gz", "rar", "tar", "tgz", "xz", "zip"];

    skipped
        .iter()
        .any(|(kind, _)| ARCHIVES.contains(&kind.as_str()))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub generation: u64,
    pub pending: bool,
    pub skipped: Vec<(String, usize)>,
    pub folders: Vec<(PathBuf, Option<usize>)>,
}

fn remove_preset_folder(path: &Path) {
    let mut roots = core_settings::milkdrop_roots();
    roots.retain(|root| root != path);
    core_settings::set_milkdrop_roots(roots);
}

/// Room for a row's Open and Remove buttons, kept on rox's own row too so the columns line up.
const ROOT_ACTIONS_W: Pixels = px(52.);

const ROOT_COUNT_W: Pixels = px(72.);

/// Add Folder and Rescan, for the head of the section that lists the folders.
pub fn preset_folder_actions<V: 'static>(
    rescan: impl Fn(&mut V, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(settings_ui::small_button(
            rox_i18n::t!("milkdrop-add-root"),
            icons::FOLDER_PLUS,
            false,
            cx.listener(|_, _, window, cx| add_preset_folder(window, cx)),
        ))
        .child(settings_ui::small_button(
            rox_i18n::t!("milkdrop-rescan"),
            icons::REFRESH_CW,
            false,
            cx.listener(move |this, _, _, cx| rescan(this, cx)),
        ))
}

/// The preset folders as a table, one row per folder, with what the last scan skipped
/// under it.
pub fn preset_folders<V: 'static>(scan: &Scan, cx: &mut Context<V>) -> Div {
    let intro = div()
        .text_xs()
        .text_color(palette::text_muted())
        .child(rox_i18n::t!("milkdrop-roots-note"));

    let head = div()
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
                .child(rox_i18n::t!("milkdrop-roots-col-folder")),
        )
        .child(
            div()
                .w(ROOT_COUNT_W)
                .flex_none()
                .text_right()
                .child(rox_i18n::t!("milkdrop-presets")),
        )
        .child(div().w(ROOT_ACTIONS_W).flex_none());

    let rows = core_settings::milkdrop_scan_roots()
        .into_iter()
        .enumerate()
        .map(|(index, root)| folder_row(scan, index == 0, root, cx))
        .collect::<Vec<_>>();

    let mut notes: Vec<AnyElement> = Vec::new();
    if scan.pending {
        notes.push(crate::spin::working(rox_i18n::t!("milkdrop-scanning")).into_any_element());
    }
    notes.extend(skipped_line(&scan.skipped).map(IntoElement::into_any_element));
    if skipped_archive(&scan.skipped) {
        notes.push(rox_i18n::t!("milkdrop-skipped-archive").into_any_element());
    }

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(intro)
        .child(div().flex().flex_col().child(head).children(rows))
        .when(!notes.is_empty(), |list| {
            list.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .text_xs()
                    .text_color(palette::text_muted())
                    .children(notes),
            )
        })
}

fn folder_row<V: 'static>(scan: &Scan, own: bool, root: PathBuf, cx: &mut Context<V>) -> Div {
    let walked = scan
        .folders
        .iter()
        .find(|(folder, _)| *folder == root)
        .map(|(_, count)| *count);
    let count = match walked {
        Some(count) if own => Some(count.unwrap_or(0)),
        Some(count) => count,
        None => None,
    };
    let missing = walked == Some(None) && !own;
    let path: SharedString = root.to_string_lossy().into_owned().into();
    let key = |what: &str| SharedString::from(format!("{what}:{path}"));

    let missing_mark = missing.then(|| {
        div()
            .id(key("milkdrop-root-missing"))
            .flex_none()
            .child(
                svg()
                    .path(icons::ALERT)
                    .size(px(14.))
                    .text_color(palette::tone_bad()),
            )
            .tooltip(|window, cx| {
                Tooltip::new(rox_i18n::t!("milkdrop-root-missing")).build(window, cx)
            })
    });

    // A path that doesn't fit loses its start, so the folder's own name stays in view.
    let tip = path.clone();
    let shown = div()
        .id(key("milkdrop-root-path"))
        .flex_shrink()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .flex_row()
        .justify_end()
        .child(div().flex_none().whitespace_nowrap().child(path.clone()))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx));

    let name = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .children(missing_mark)
        .child(shown)
        .when(own, |name| {
            name.child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("milkdrop-root-builtin")),
            )
        });

    let presets = div()
        .w(ROOT_COUNT_W)
        .flex_none()
        .text_right()
        .text_color(palette::text_muted())
        .when_some(count, |cell, count| {
            cell.child(rox_i18n::format::format_int(count as i64))
        });

    let open = root.clone();
    let open = tipped(
        key("milkdrop-open-tip"),
        rox_i18n::t!("milkdrop-open-root"),
        settings_ui::icon_button(icons::FOLDER, missing, move |_, _, cx| {
            if own {
                open_presets_folder(cx);
            } else {
                rox_core::desktop::open_with_system(cx, "milkdrop: open preset folder", &open);
            }
        })
        .keyed(key("milkdrop-open-root")),
    );

    let remove = (!own).then(|| {
        tipped(
            key("milkdrop-remove-tip"),
            rox_i18n::t!("milkdrop-remove-root-tip"),
            settings_ui::icon_button(
                icons::CLOSE,
                false,
                cx.listener(move |_, _, _, cx| {
                    remove_preset_folder(&root);
                    cx.notify();
                }),
            )
            .keyed(key("milkdrop-remove-root")),
        )
    });

    let actions = div()
        .w(ROOT_ACTIONS_W)
        .flex_none()
        .flex()
        .flex_row()
        .gap(tokens::SPACE_XS)
        .child(open)
        .children(remove);

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .border_b_1()
        .border_color(palette::border())
        .child(name)
        .child(presets)
        .child(actions)
}

fn tipped(id: SharedString, tip: SharedString, button: impl IntoElement) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .child(button)
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
}

pub trait PresetHost: 'static {
    fn title(&self, cx: &App) -> SharedString;

    fn presets(&self, cx: &mut App) -> Vec<PathBuf>;

    fn rescan(&self, cx: &mut App);

    fn scan(&self, cx: &App) -> Scan;
    fn current(&self, cx: &App) -> Option<PathBuf>;

    fn pick(&self, path: PathBuf, cx: &mut App);
    fn random(&self, cx: &mut App);

    /// The entity this host reads from, when there is one. gpui redraws a window for every
    /// change in an entity its frame read, so a window drawing from a host forgets the read and
    /// redraws from `watch`.
    fn entity(&self) -> Option<EntityId> {
        None
    }

    fn watch(
        &self,
        wake: Rc<dyn Fn(&mut App)>,
        gone: Rc<dyn Fn(&mut App)>,
        cx: &mut App,
    ) -> Vec<Subscription> {
        let _ = (wake, gone, cx);
        Vec::new()
    }
}

pub struct PresetEntry {
    pub path: PathBuf,
    pub label: SharedString,
    folded: String,
}

#[derive(Default)]
pub struct PresetTree {
    pub entries: Vec<PresetEntry>,
    pub roots: Vec<Node>,
    by_folder: HashMap<String, Vec<usize>>,
    /// The user's own presets folder, when what it holds is the top level.
    opened: Option<String>,
    /// The folder of presets rox ships, when it is at the top level.
    shipped: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PresetRow {
    Folder {
        path: String,
        label: SharedString,
        matched: u32,
        depth: usize,
        open: bool,
        has_children: bool,
    },
    Preset {
        entry: usize,
        depth: usize,
    },
}

#[derive(Debug, PartialEq)]
pub struct PresetRows {
    pub rows: Vec<PresetRow>,
    pub matched: usize,
    pub shown: usize,
}

impl PresetTree {
    pub fn build(presets: &[PathBuf]) -> PresetTree {
        Self::build_in(presets, &[], None)
    }

    /// `roots` are the folders the scan read, the user's own first. Each gets its own branch, so
    /// two of them under one home folder don't meet in a `home` folder at the top. The user's own
    /// folder is opened: what it holds is the top level, the folder rox ships first.
    pub fn build_in(presets: &[PathBuf], roots: &[PathBuf], shipped: Option<&Path>) -> PresetTree {
        let mut entries = Vec::with_capacity(presets.len());
        let mut by_folder: HashMap<String, Vec<usize>> = HashMap::new();
        let mut folders: Vec<String> = Vec::new();
        for path in presets {
            let label = preset_label(path);
            let folder = path
                .parent()
                .map(|parent| parent.to_string_lossy().into_owned())
                .unwrap_or_default();
            let index = entries.len();
            let list = by_folder.entry(folder.clone()).or_insert_with(|| {
                folders.push(folder.clone());
                Vec::new()
            });
            list.push(index);
            entries.push(PresetEntry {
                path: path.clone(),
                folded: label.to_lowercase(),
                label: SharedString::from(label),
            });
        }

        // Each folder goes to the deepest root that holds it.
        let mut under: Vec<Vec<String>> = vec![Vec::new(); roots.len()];
        let mut outside: Vec<String> = Vec::new();
        for folder in folders {
            let held = roots
                .iter()
                .enumerate()
                .filter(|(_, root)| Path::new(&folder).starts_with(root))
                .max_by_key(|(_, root)| root.as_os_str().len())
                .map(|(index, _)| index);
            match held {
                Some(index) => under[index].push(folder),
                None => outside.push(folder),
            }
        }

        let mut opened = None;
        let mut tops: Vec<Node> = Vec::new();
        for (index, folders) in under.iter().enumerate() {
            let mut branch = build_roots(folders);
            let own = roots[index].to_string_lossy();
            if index == 0 && branch.len() == 1 && branch[0].path == own {
                opened = Some(own.into_owned());
                tops.append(&mut branch[0].children);
            } else {
                tops.append(&mut branch);
            }
        }
        tops.append(&mut build_roots(&outside));

        let shipped = shipped
            .map(|path| path.to_string_lossy().into_owned())
            .filter(|path| tops.iter().any(|node| node.path == *path));
        tops.sort_by(|a, b| {
            let first = |node: &Node| shipped.as_deref() != Some(node.path.as_str());
            first(a)
                .cmp(&first(b))
                .then_with(|| natural_cmp(&a.label.to_lowercase(), &b.label.to_lowercase()))
                .then_with(|| a.label.cmp(&b.label))
        });

        // Two branches can end in folders of one name. Their paths tell them apart.
        let lower: Vec<String> = tops.iter().map(|node| node.label.to_lowercase()).collect();
        for index in 0..tops.len() {
            let clash = (0..tops.len()).any(|other| other != index && lower[other] == lower[index]);
            if clash {
                tops[index].label = tops[index].path.clone();
            }
        }

        PresetTree {
            roots: tops,
            entries,
            by_folder,
            opened,
            shipped,
        }
    }

    pub fn is_shipped(&self, folder: &str) -> bool {
        self.shipped.as_deref() == Some(folder)
    }

    /// The presets loose at the top level, which only the opened folder can have.
    fn loose(&self) -> Option<&str> {
        self.opened.as_deref()
    }

    pub fn rows(
        &mut self,
        query: &str,
        expanded: &HashSet<String>,
        only: Option<&HashSet<PathBuf>>,
        cap: usize,
    ) -> PresetRows {
        let searching = !query.is_empty() || only.is_some();
        let (matched_total, hits) = self.count(query, only);
        let roots = &self.roots;

        struct Walk<'a> {
            hits: &'a HashMap<String, Vec<usize>>,
            expanded: &'a HashSet<String>,
            searching: bool,
            cap: usize,
            shown: usize,
            rows: Vec<PresetRow>,
        }
        impl Walk<'_> {
            fn folder(&mut self, node: &Node, depth: usize) {
                if node.matched == 0 || self.shown >= self.cap {
                    return;
                }
                let own = self.hits.get(node.path.as_str());
                let open = self.searching || self.expanded.contains(&node.path);
                self.rows.push(PresetRow::Folder {
                    path: node.path.clone(),
                    label: SharedString::from(node.label.clone()),
                    matched: node.matched,
                    depth,
                    open,
                    has_children: !node.children.is_empty()
                        || own.is_some_and(|list| !list.is_empty()),
                });
                if !open {
                    return;
                }
                for child in &node.children {
                    self.folder(child, depth + 1);
                }
                for &entry in own.into_iter().flatten() {
                    if self.shown >= self.cap {
                        return;
                    }
                    self.shown += 1;
                    self.rows.push(PresetRow::Preset {
                        entry,
                        depth: depth + 1,
                    });
                }
            }
        }

        let mut walk = Walk {
            hits: &hits,
            expanded,
            searching,
            cap,
            shown: 0,
            rows: Vec::new(),
        };
        for root in roots.iter() {
            walk.folder(root, 0);
        }

        let loose = self.opened.as_deref().and_then(|path| hits.get(path));
        for &entry in loose.into_iter().flatten() {
            if walk.shown >= walk.cap {
                break;
            }
            walk.shown += 1;
            walk.rows.push(PresetRow::Preset { entry, depth: 0 });
        }

        PresetRows {
            rows: walk.rows,
            matched: matched_total,
            shown: walk.shown,
        }
    }

    pub fn flat(
        &self,
        query: &str,
        only: Option<&HashSet<PathBuf>>,
        cap: usize,
    ) -> (Vec<usize>, usize) {
        let mut hits = Vec::new();
        let mut matched = 0usize;
        for (index, entry) in self.entries.iter().enumerate() {
            let keep = (query.is_empty() || entry.folded.contains(query))
                && only.is_none_or(|only| only.contains(&entry.path));
            if !keep {
                continue;
            }
            matched += 1;
            if hits.len() < cap {
                hits.push(index);
            }
        }
        (hits, matched)
    }

    fn count(
        &mut self,
        query: &str,
        only: Option<&HashSet<PathBuf>>,
    ) -> (usize, HashMap<String, Vec<usize>>) {
        let PresetTree {
            entries,
            roots,
            by_folder,
            ..
        } = self;
        let mut matched_total = 0usize;
        let mut counts: HashMap<&str, (u32, u32)> = HashMap::with_capacity(by_folder.len());

        let mut hits: HashMap<String, Vec<usize>> = HashMap::with_capacity(by_folder.len());
        for (folder, list) in by_folder.iter() {
            let matching: Vec<usize> = list
                .iter()
                .copied()
                .filter(|&index| query.is_empty() || entries[index].folded.contains(query))
                .filter(|&index| only.is_none_or(|only| only.contains(&entries[index].path)))
                .collect();
            matched_total += matching.len();
            counts.insert(folder.as_str(), (list.len() as u32, matching.len() as u32));
            hits.insert(folder.clone(), matching);
        }
        for root in roots.iter_mut() {
            sum_counts(root, &counts);
        }
        (matched_total, hits)
    }

    fn node(&self, path: &str) -> Option<&Node> {
        fn find<'a>(node: &'a Node, path: &str) -> Option<&'a Node> {
            if node.path == path {
                return Some(node);
            }
            let under = path
                .strip_prefix(node.path.as_str())
                .is_some_and(|rest| rest.starts_with(['/', '\\']));
            if !under {
                return None;
            }
            node.children.iter().find_map(|child| find(child, path))
        }
        self.roots.iter().find_map(|root| find(root, path))
    }

    fn contents(&self, folder: Option<&str>) -> (Vec<&Node>, Vec<usize>) {
        match folder {
            None => (
                self.roots.iter().collect(),
                self.loose()
                    .and_then(|path| self.by_folder.get(path))
                    .cloned()
                    .unwrap_or_default(),
            ),
            Some(path) => match self.node(path) {
                Some(node) => (
                    node.children.iter().collect(),
                    self.by_folder.get(path).cloned().unwrap_or_default(),
                ),
                None => (Vec::new(), Vec::new()),
            },
        }
    }

    fn ancestors(&self, folder: &str) -> Vec<String> {
        fn walk(node: &Node, folder: &str, out: &mut Vec<String>) {
            let under = folder == node.path
                || folder
                    .strip_prefix(node.path.as_str())
                    .is_some_and(|rest| rest.starts_with(['/', '\\']));
            if !under {
                return;
            }
            out.push(node.path.clone());
            for child in &node.children {
                walk(child, folder, out);
            }
        }
        let mut out = Vec::new();
        for root in &self.roots {
            walk(root, folder, &mut out);
        }
        out
    }
}

pub enum BrowserEvent {
    Pick(PathBuf),
    Switched { favorites_only: bool, nested: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Cell {
    Folder {
        path: String,
        label: SharedString,
        count: u32,
    },
    Preset(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum MenuTarget {
    Preset(PathBuf),
    Folder(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct WalkKey {
    query: String,
    expanded_gen: u64,
    favorites_only: bool,
    lists_gen: u64,
    nested: bool,
    view: View,
    folder: Option<String>,
    presets_gen: u64,
}

pub struct PresetBrowser {
    height: Option<Pixels>,
    view: View,
    nested: bool,
    folder: Option<String>,
    width: Option<Pixels>,
    cell: CellSize,
    presets: Vec<PathBuf>,
    presets_gen: u64,
    tree: PresetTree,
    expanded: HashSet<String>,
    expanded_gen: u64,
    seeded: bool,
    favorites_only: bool,
    current: Option<PathBuf>,
    reveal: bool,
    shown_once: bool,
    filter: Entity<InputState>,
    _filter_events: Subscription,
    walk: Option<WalkKey>,
    favorites: HashSet<PathBuf>,
    matched: usize,
    listed: Vec<PresetRow>,
    cells: Vec<Cell>,
    cursor: Option<usize>,
    menu_target: Option<MenuTarget>,
    thumbs: Option<Arc<dyn Thumbnails>>,
    thumbs_gen: u64,
    cache: Entity<ThumbCache>,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<BrowserEvent> for PresetBrowser {}

impl PresetBrowser {
    pub fn new(height: Option<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key("milkdrop-filter-presets", window, cx)
        });
        let _filter_events = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        PresetBrowser {
            height,
            view: View::Grid,
            nested: true,
            folder: None,
            width: None,
            cell: CellSize::fit(CELL_MIN_W),
            presets: Vec::new(),
            presets_gen: 0,
            tree: PresetTree::default(),
            expanded: HashSet::new(),
            expanded_gen: 0,
            seeded: false,
            favorites_only: false,
            current: None,
            reveal: false,
            shown_once: false,
            filter,
            _filter_events,
            walk: None,
            favorites: HashSet::new(),
            matched: 0,
            listed: Vec::new(),
            cells: Vec::new(),
            cursor: None,
            menu_target: None,
            thumbs: None,
            thumbs_gen: 0,
            cache: cx.new(ThumbCache::new),
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub fn set_thumbs(&mut self, thumbs: Arc<dyn Thumbnails>, cx: &mut Context<Self>) {
        self.thumbs_gen = thumbs.generation();
        self.thumbs = Some(thumbs);
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(THUMB_POLL).await;
                let alive = view.update(cx, |this, cx| {
                    if let Some(thumbs) = this.thumbs.as_ref() {
                        let generation = thumbs.generation();
                        if generation != this.thumbs_gen {
                            this.thumbs_gen = generation;
                            cx.notify();
                        }
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub fn set_presets(&mut self, presets: &[PathBuf], cx: &mut Context<Self>) {
        if self.presets.as_slice() == presets {
            return;
        }

        let first = self.presets.is_empty();
        self.presets = presets.to_vec();
        self.presets_gen += 1;
        self.tree = PresetTree::build_in(
            presets,
            &core_settings::milkdrop_scan_roots(),
            Some(&core_settings::milkdrop_shipped_dir()),
        );
        if !self.seeded && !self.tree.roots.is_empty() {
            self.seeded = true;

            // An opened folder already shows what one open root would.
            if self.tree.loose().is_none() {
                self.expanded
                    .extend(self.tree.roots.iter().map(|root| root.path.clone()));
                self.expanded_gen += 1;
            }
        }
        if self
            .folder
            .as_deref()
            .is_some_and(|path| self.tree.node(path).is_none())
        {
            self.folder = None;
        }
        if first {
            self.reveal = true;
        }
        cx.notify();
    }

    pub fn set_current(&mut self, current: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.current == current {
            return;
        }
        self.current = current;
        if !self.shown_once && self.current.is_some() {
            self.shown_once = true;
            self.reveal = true;
        }
        cx.notify();
    }

    pub fn favorites_only(&self) -> bool {
        self.favorites_only
    }

    pub fn set_favorites_only(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.favorites_only != on {
            self.favorites_only = on;
            self.switched(cx);
            cx.notify();
        }
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        if self.view == view {
            return;
        }
        self.view = view;
        if view == View::Tree
            && let Some(thumbs) = self.thumbs.as_ref()
        {
            thumbs.want(Vec::new());
        }
        self.reveal = true;
        cx.notify();
    }

    pub fn nested(&self) -> bool {
        self.nested
    }

    pub fn set_nested(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.nested != on {
            self.nested = on;
            self.reveal = true;
            self.switched(cx);
            cx.notify();
        }
    }

    fn switched(&self, cx: &mut Context<Self>) {
        cx.emit(BrowserEvent::Switched {
            favorites_only: self.favorites_only,
            nested: self.nested,
        });
    }

    pub fn total(&self) -> usize {
        self.tree.entries.len()
    }

    fn enter_folder(&mut self, folder: Option<String>, cx: &mut Context<Self>) {
        if self.folder != folder {
            self.folder = folder;
            self.cursor = None;
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
        }
    }

    fn toggle_folder(&mut self, path: String, cx: &mut Context<Self>) {
        if !self.expanded.remove(&path) {
            self.expanded.insert(path);
        }
        self.expanded_gen += 1;
        cx.notify();
    }

    fn toggle_favorite(&mut self, path: &Path, cx: &mut Context<Self>) {
        let on = !core_settings::is_milkdrop_favorite(path);
        core_settings::set_milkdrop_favorite(path, on);
        cx.notify();
    }

    fn len(&self) -> usize {
        match self.view {
            View::Tree => self.listed.len(),
            View::Grid => self.cells.len(),
        }
    }

    fn item_of(&self, index: usize) -> usize {
        match self.view {
            View::Tree => index,
            View::Grid => index / self.cell.columns.max(1),
        }
    }

    fn preset_at(&self, index: usize) -> Option<&PathBuf> {
        let entry = match self.view {
            View::Tree => match self.listed.get(index)? {
                PresetRow::Preset { entry, .. } => *entry,
                PresetRow::Folder { .. } => return None,
            },
            View::Grid => match self.cells.get(index)? {
                Cell::Preset(entry) => *entry,
                Cell::Folder { .. } => return None,
            },
        };
        Some(&self.tree.entries[entry].path)
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.len();
        if len == 0 {
            return;
        }
        let delta = match self.view {
            View::Tree => delta,
            View::Grid => delta * self.cell.columns.max(1) as isize,
        };
        let from = match self.cursor {
            Some(at) => at as isize,
            None => self.current_index().map(|at| at as isize).unwrap_or(-1),
        };
        let next = (from + delta).clamp(0, len as isize - 1) as usize;
        if self.cursor == Some(next) {
            return;
        }
        self.cursor = Some(next);
        self.scroll
            .scroll_to_item(self.item_of(next), ScrollStrategy::Top);
        if let Some(path) = self.preset_at(next).cloned() {
            cx.emit(BrowserEvent::Pick(path));
        }
        cx.notify();
    }

    fn enter(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.cursor else {
            return;
        };
        if let Some(path) = self.preset_at(at).cloned() {
            cx.emit(BrowserEvent::Pick(path));
            return;
        }
        match self.view {
            View::Tree => {
                if let Some(PresetRow::Folder { path, .. }) = self.listed.get(at) {
                    let path = path.clone();
                    self.toggle_folder(path, cx);
                }
            }
            View::Grid => {
                if let Some(Cell::Folder { path, .. }) = self.cells.get(at) {
                    let path = path.clone();
                    self.enter_folder(Some(path), cx);
                }
            }
        }
    }

    fn current_index(&self) -> Option<usize> {
        let current = self.current.as_ref()?;
        (0..self.len()).find(|&index| self.preset_at(index) == Some(current))
    }

    fn open_to_current(&mut self) {
        let Some(folder) = self
            .current
            .as_deref()
            .and_then(Path::parent)
            .map(|parent| parent.to_string_lossy().into_owned())
        else {
            return;
        };
        match self.view {
            View::Tree => {
                let before = self.expanded.len();
                self.expanded.extend(self.tree.ancestors(&folder));
                if self.expanded.len() != before {
                    self.expanded_gen += 1;
                }
            }
            View::Grid => {
                if self.tree.node(&folder).is_some() {
                    self.folder = Some(folder);
                } else if self.tree.loose() == Some(folder.as_str()) {
                    self.folder = None;
                }
            }
        }
    }

    fn locate(&mut self, cx: &mut Context<Self>) {
        self.reveal = true;
        cx.notify();
    }

    fn measured(&mut self, width: Pixels, cx: &mut Context<Self>) {
        let moved = self
            .width
            .is_none_or(|had| (f32::from(had) - f32::from(width)).abs() > 0.5);
        if moved {
            self.width = Some(width);
            cx.notify();
        }
    }

    fn ruler(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();
        canvas(
            move |bounds, _, cx| {
                let width = bounds.size.width;
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| this.measured(width, cx)).ok();
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    fn rewalk(&mut self, query: &str) {
        let key = WalkKey {
            query: query.to_string(),
            expanded_gen: self.expanded_gen,
            favorites_only: self.favorites_only,
            lists_gen: core_settings::milkdrop_gen(),
            nested: self.nested,
            view: self.view,
            folder: self.folder.clone(),
            presets_gen: self.presets_gen,
        };
        if self.walk.as_ref() == Some(&key) {
            return;
        }
        self.favorites = core_settings::milkdrop_favorites().into_iter().collect();
        let only = self.favorites_only.then_some(&self.favorites);

        match self.view {
            View::Tree => {
                let listed = if self.nested {
                    self.tree.rows(query, &self.expanded, only, usize::MAX)
                } else {
                    let (hits, matched) = self.tree.flat(query, only, usize::MAX);
                    PresetRows {
                        shown: hits.len(),
                        rows: hits
                            .into_iter()
                            .map(|entry| PresetRow::Preset { entry, depth: 0 })
                            .collect(),
                        matched,
                    }
                };
                self.matched = listed.matched;
                self.listed = listed.rows;
                self.cells.clear();
            }
            View::Grid => {
                if self.nested && query.is_empty() {
                    let (matched, hits) = self.tree.count(query, only);
                    self.matched = matched;
                    let (folders, _) = self.tree.contents(self.folder.as_deref());
                    let own: Vec<usize> = self
                        .folder
                        .as_deref()
                        .or(self.tree.loose())
                        .and_then(|path| hits.get(path).cloned())
                        .unwrap_or_default();
                    self.cells = folders
                        .into_iter()
                        .filter(|node| node.matched > 0)
                        .map(|node| Cell::Folder {
                            path: node.path.clone(),
                            label: SharedString::from(node.label.clone()),
                            count: node.matched,
                        })
                        .chain(own.into_iter().map(Cell::Preset))
                        .collect();
                } else {
                    let (hits, matched) = self.tree.flat(query, only, usize::MAX);
                    self.cells = hits.into_iter().map(Cell::Preset).collect();
                    self.matched = matched;
                }
                self.listed.clear();
            }
        }
        self.walk = Some(key);
        if self.cursor.is_some_and(|at| at >= self.len()) {
            self.cursor = None;
        }
    }

    fn row_base(
        id: SharedString,
        depth: usize,
        target: MenuTarget,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, _| this.menu_target = Some(target.clone())),
            )
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .h(ROW_H)
            .pl(tokens::SPACE_SM + px(depth as f32 * PRESET_INDENT))
            .pr(tokens::SPACE_SM)
            .rounded(tokens::RADIUS)
            .text_xs()
            .hover(|row| row.bg(palette::bg_control()))
    }

    fn star(&self, path: &Path, cx: &mut Context<Self>) -> Div {
        let starred = self.favorites.contains(path);
        let star = path.to_path_buf();
        div()
            .flex_none()
            .cursor_pointer()
            .child(
                Icon::default()
                    .path(if starred {
                        icons::STAR_FILLED
                    } else {
                        icons::STAR
                    })
                    .xsmall()
                    .text_color(if starred {
                        palette::accent()
                    } else {
                        palette::text_muted()
                    }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle_favorite(&star, cx);
                }),
            )
    }

    fn note_mark(&self, index: usize, preset: &Path) -> Option<Stateful<Div>> {
        let notes = self.thumbs.as_ref()?.notes(preset);
        let lines = note_lines(&notes);
        if lines.is_empty() {
            return None;
        }
        let details = note_details(preset, &notes);

        Some(
            div()
                .id(("milkdrop-note", index))
                .flex_none()
                .child(
                    Icon::default()
                        .path(icons::INFO)
                        .xsmall()
                        .text_color(palette::text_faint()),
                )
                .tooltip(move |window, cx| {
                    let (lines, details) = (lines.clone(), details.clone());
                    // A set width and a block per line: text wrapping inside a flex column measures
                    // a line tall.
                    Tooltip::element(move |_, _| {
                        div()
                            .w(FAILED_TOOLTIP_W)
                            .children(lines.iter().cloned().map(|line| div().child(line)))
                            .children(
                                details
                                    .iter()
                                    .cloned()
                                    .map(|detail| div().opacity(0.7).child(detail)),
                            )
                    })
                    .build(window, cx)
                }),
        )
    }

    fn row(&self, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let selected = self.cursor == Some(index);
        match self.listed.get(index) {
            Some(PresetRow::Folder {
                path,
                label,
                matched,
                depth,
                open,
                has_children,
            }) => {
                let toggle = path.clone();
                Self::row_base(
                    SharedString::from(format!("milkdrop-folder:{path}")),
                    *depth,
                    MenuTarget::Folder(path.clone()),
                    cx,
                )
                .when(selected, |row| row.bg(palette::bg_menu_hover()))
                .child(
                    Icon::default()
                        .path(if *open && *has_children {
                            icons::CHEVRON_DOWN
                        } else {
                            icons::CHEVRON_RIGHT
                        })
                        .xsmall()
                        .text_color(palette::text_muted()),
                )
                .when(self.tree.is_shipped(path), |row| {
                    row.child(
                        Icon::default()
                            .path(icons::LOGO)
                            .xsmall()
                            .text_color(palette::accent()),
                    )
                })
                .child(div().min_w_0().child(self.folder_label(path, label)))
                .child(
                    div()
                        .text_color(palette::text_muted())
                        .child(matched.to_string()),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_folder(toggle.clone(), cx)))
            }
            Some(PresetRow::Preset { entry, depth }) => {
                let entry = &self.tree.entries[*entry];
                let picked = self.current.as_ref() == Some(&entry.path);
                let target = entry.path.clone();
                Self::row_base(
                    SharedString::from(format!("milkdrop-preset:{}", entry.path.display())),
                    *depth,
                    MenuTarget::Preset(entry.path.clone()),
                    cx,
                )
                .when(picked, |row| {
                    row.bg(palette::bg_control()).text_color(palette::text())
                })
                .when(selected, |row| row.bg(palette::bg_menu_hover()))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(entry.label.clone()),
                )
                .children(self.note_mark(index, &entry.path))
                .child(self.star(&entry.path, cx))
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(BrowserEvent::Pick(target.clone()));
                }))
            }
            None => div().id(("milkdrop-row-gone", index)).h(ROW_H),
        }
    }

    fn thumb(&self, index: usize, preset: &Path) -> Stateful<Div> {
        let slot = div()
            .id(("milkdrop-thumb", index))
            .flex_none()
            .w_full()
            .h(self.cell.thumb_h)
            .rounded(tokens::RADIUS)
            .overflow_hidden()
            .bg(palette::bg_control());
        match self.thumbs.as_ref().map(|thumbs| thumbs.thumb(preset)) {
            Some(Thumb::Ready(path)) => slot.child(
                img(path)
                    .w_full()
                    .h(self.cell.thumb_h)
                    .object_fit(ObjectFit::Cover),
            ),
            Some(Thumb::Failed(message)) => {
                let message = SharedString::from(failure_text(preset, &message));
                slot.flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::default()
                            .path(icons::ALERT)
                            .small()
                            .text_color(palette::text_faint()),
                    )
                    .tooltip(move |window, cx| {
                        let message = message.clone();
                        Tooltip::element(move |_, _| {
                            div().max_w(FAILED_TOOLTIP_W).child(message.clone())
                        })
                        .build(window, cx)
                    })
            }
            Some(Thumb::Pending) | None => slot,
        }
    }

    fn cell_base(
        &self,
        id: SharedString,
        selected: bool,
        target: MenuTarget,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, _| this.menu_target = Some(target.clone())),
            )
            .flex()
            .flex_col()
            .flex_none()
            .w(self.cell.w)
            .h(self.cell.h)
            .p(CELL_PAD)
            .gap(CELL_PAD)
            .rounded(tokens::RADIUS)
            .text_xs()
            .when(selected, |cell| cell.bg(palette::bg_menu_hover()))
            .hover(|cell| cell.bg(palette::bg_menu_hover()))
    }

    fn grid_cell(&self, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let selected = self.cursor == Some(index);
        match self.cells.get(index) {
            Some(Cell::Folder { path, label, count }) => {
                let target = path.clone();
                self.cell_base(
                    SharedString::from(format!("milkdrop-cell-folder:{path}")),
                    selected,
                    MenuTarget::Folder(path.clone()),
                    cx,
                )
                .cursor_pointer()
                .child(
                    div()
                        .flex_none()
                        .w_full()
                        .h(self.cell.thumb_h)
                        .rounded(tokens::RADIUS)
                        .bg(palette::bg_control())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(if self.tree.is_shipped(path) {
                            svg()
                                .path(icons::LOGO)
                                .flex_none()
                                .size(SHIPPED_LOGO)
                                .text_color(palette::accent())
                                .into_any_element()
                        } else {
                            Icon::default()
                                .path(icons::FOLDER)
                                .text_color(palette::text_muted())
                                .into_any_element()
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_XS)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(self.folder_label(path, label)),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::format::format_int(*count as i64)),
                        ),
                )
                .on_click(
                    cx.listener(move |this, _, _, cx| this.enter_folder(Some(target.clone()), cx)),
                )
            }
            Some(Cell::Preset(entry)) => {
                let entry = &self.tree.entries[*entry];
                let picked = self.current.as_ref() == Some(&entry.path);
                let target = entry.path.clone();
                self.cell_base(
                    SharedString::from(format!("milkdrop-cell:{}", entry.path.display())),
                    selected,
                    MenuTarget::Preset(entry.path.clone()),
                    cx,
                )
                .when(picked, |cell| cell.bg(palette::bg_control()))
                .child(
                    div()
                        .rounded(tokens::RADIUS)
                        .when(picked, |slot| {
                            slot.border_1().border_color(palette::accent())
                        })
                        .child(self.thumb(index, &entry.path)),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_XS)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(if picked {
                                    palette::text()
                                } else {
                                    palette::text_muted()
                                })
                                .child(entry.label.clone()),
                        )
                        .children(self.note_mark(index, &entry.path))
                        .child(self.star(&entry.path, cx)),
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(BrowserEvent::Pick(target.clone()));
                }))
            }
            None => div()
                .id(("milkdrop-cell-gone", index))
                .w(self.cell.w)
                .h(self.cell.h),
        }
    }

    fn grid_row(&self, row: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let columns = self.cell.columns.max(1);
        let first = row * columns;
        let last = (first + columns).min(self.cells.len());
        let mut line = div()
            .id(("milkdrop-grid-row", row))
            .flex()
            .flex_row()
            .items_start()
            .gap(CELL_GAP)
            .pb(CELL_GAP)
            .h(self.cell.h + CELL_GAP);
        for index in first..last {
            line = line.child(self.grid_cell(index, cx));
        }
        line
    }

    /// The folder rox ships its presets in is named as rox's, whatever it is called on disk.
    fn folder_label(&self, path: &str, label: &SharedString) -> SharedString {
        if self.tree.is_shipped(path) {
            rox_i18n::t!("milkdrop-built-in")
        } else {
            label.clone()
        }
    }

    fn want_thumbs(&self, range: std::ops::Range<usize>) {
        let Some(thumbs) = self.thumbs.as_ref() else {
            return;
        };
        let columns = self.cell.columns.max(1);
        let cells = range.start * columns..(range.end * columns).min(self.cells.len());
        let wanted: Vec<PathBuf> = cells
            .filter_map(|index| match self.cells.get(index) {
                Some(Cell::Preset(entry)) => Some(&self.tree.entries[*entry].path),
                _ => None,
            })
            .filter(|path| thumbs.thumb(path) == Thumb::Pending)
            .cloned()
            .collect();
        thumbs.want(wanted);
    }

    fn crumbs(&self, cx: &mut Context<Self>) -> Div {
        let mut chain: Vec<(Option<String>, SharedString)> =
            vec![(None, rox_i18n::t!("milkdrop-presets"))];
        if let Some(folder) = self.folder.as_deref() {
            let mut ancestors = self.tree.ancestors(folder);
            ancestors.sort_by_key(String::len);
            chain.extend(ancestors.into_iter().filter_map(|path| {
                let label = SharedString::from(self.tree.node(&path)?.label.clone());
                let label = self.folder_label(&path, &label);
                Some((Some(path), label))
            }));
        }
        let last = chain.len() - 1;
        let mut row = div()
            .flex()
            .flex_row()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(tokens::SPACE_XS)
            .text_xs();
        for (index, (target, label)) in chain.into_iter().enumerate() {
            let here = index == last;
            row = row.child(
                div()
                    .id(("milkdrop-crumb", index))
                    .px(tokens::SPACE_XS)
                    .rounded(tokens::RADIUS)
                    .text_color(if here {
                        palette::text()
                    } else {
                        palette::text_muted()
                    })
                    .when(!here, |crumb| {
                        crumb
                            .cursor_pointer()
                            .hover(|crumb| crumb.bg(palette::bg_control()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.enter_folder(target.clone(), cx)
                            }))
                    })
                    .child(label),
            );
            if !here {
                row = row.child(
                    Icon::default()
                        .path(icons::CHEVRON_RIGHT)
                        .xsmall()
                        .text_color(palette::text_faint()),
                );
            }
        }
        row
    }

    fn switch(
        &self,
        id: &'static str,
        label: SharedString,
        on: bool,
        set: fn(&mut Self, bool, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(tokens::SPACE_XS)
            .text_xs()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| set(this, !on, cx)),
            )
            .child(settings_ui::checkbox(on))
            .child(div().text_color(palette::text_muted()).child(label))
    }
}

impl Render for PresetBrowser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.filter.read(cx).value().trim().to_lowercase();

        let width = self.width.unwrap_or_else(|| {
            let inset = match self.height {
                None => tokens::SPACE_MD * 2.,
                Some(_) => settings_ui::SIDEBAR_W + tokens::SPACE_MD * 4.,
            };
            window.viewport_size().width - inset
        });
        self.cell = CellSize::fit(width);

        let reveal = std::mem::take(&mut self.reveal);
        if reveal && self.nested {
            self.open_to_current();
        }
        self.rewalk(&query);

        if reveal && let Some(index) = self.current_index() {
            self.cursor = Some(index);
            self.scroll
                .scroll_to_item(self.item_of(index), ScrollStrategy::Center);
        }

        let count = rox_i18n::t!(
            "milkdrop-preset-count",
            count = self.matched.to_string(),
            total = self.tree.entries.len().to_string()
        );
        let crumbs =
            (self.view == View::Grid && self.nested && query.is_empty()).then(|| self.crumbs(cx));

        let head = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(tokens::SPACE_XS)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.filter).small()),
                    )
                    .child(self.switch(
                        "milkdrop-browser-favorites",
                        rox_i18n::t!("milkdrop-favorites-only"),
                        self.favorites_only,
                        Self::set_favorites_only,
                        cx,
                    ))
                    .child(self.switch(
                        "milkdrop-browser-nested",
                        rox_i18n::t!("milkdrop-nested"),
                        self.nested,
                        Self::set_nested,
                        cx,
                    ))
                    .child(settings_ui::small_button(
                        rox_i18n::t!("milkdrop-locate-current"),
                        icons::LOCATE,
                        self.current.is_none(),
                        cx.listener(|this, _, _, cx| this.locate(cx)),
                    ))
                    .child(crate::panel::choices_icons(
                        &[
                            (icons::LIST_MUSIC, View::Tree),
                            (icons::LAYOUT_GRID, View::Grid),
                        ],
                        self.view,
                        |this: &mut Self, view, cx| this.set_view(view, cx),
                        cx,
                    )),
            )
            .children(crumbs)
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(count),
            );

        let view = self.view;
        let columns = self.cell.columns.max(1);
        let items = match view {
            View::Tree => self.listed.len(),
            View::Grid => self.cells.len().div_ceil(columns),
        };
        let rows = uniform_list(
            "milkdrop-browser-rows",
            items,
            cx.processor(
                move |this, range: std::ops::Range<usize>, _, cx| match view {
                    View::Tree => range.map(|index| this.row(index, cx)).collect(),
                    View::Grid => {
                        let shown = range.len() * this.cell.columns.max(1);
                        this.cache.update(cx, |cache, _| cache.fit(shown));
                        this.want_thumbs(range.clone());
                        range.map(|row| this.grid_row(row, cx)).collect()
                    }
                },
            ),
        )
        .track_scroll(self.scroll.clone())
        .size_full();

        let rows = image_cache(self.cache.clone()).size_full().child(rows);
        let list = div()
            .id("milkdrop-browser-list")
            .w_full()
            .relative()
            .child(self.ruler(cx))
            .child(rows)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.scroll)),
            );
        let list = match self.height {
            None => list.flex_1().min_h_0(),
            Some(height) => list.h(height),
        };

        let list = list
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
                if event.button == MouseButton::Right {
                    this.menu_target = None;
                }
            }))
            .context_menu({
                let weak = cx.entity().downgrade();
                move |menu, _, cx| {
                    let Some(this) = weak.upgrade() else {
                        return menu;
                    };
                    let Some(target) = this.read(cx).menu_target.clone() else {
                        return menu;
                    };
                    match target {
                        MenuTarget::Preset(path) => {
                            let starred = core_settings::is_milkdrop_favorite(&path);
                            let load = weak.clone();
                            let load_path = path.clone();
                            let star = weak.clone();
                            let star_path = path.clone();
                            menu.item(
                                PopupMenuItem::new(rox_i18n::t!("milkdrop-load-preset"))
                                    .icon(Icon::default().path(icons::PLAY))
                                    .on_click(move |_, _, cx| {
                                        load.update(cx, |_, cx| {
                                            cx.emit(BrowserEvent::Pick(load_path.clone()));
                                        })
                                        .ok();
                                    }),
                            )
                            .item(
                                PopupMenuItem::new(rox_i18n::t!(if starred {
                                    "milkdrop-unfavorite"
                                } else {
                                    "milkdrop-favorite"
                                }))
                                .icon(Icon::default().path(if starred {
                                    icons::STAR_FILLED
                                } else {
                                    icons::STAR
                                }))
                                .on_click(move |_, _, cx| {
                                    star.update(cx, |this, cx| {
                                        this.toggle_favorite(&star_path, cx);
                                    })
                                    .ok();
                                }),
                            )
                            .separator()
                            .item(
                                PopupMenuItem::new(rox_i18n::t!("milkdrop-reveal"))
                                    .icon(Icon::default().path(icons::EXTERNAL_LINK))
                                    .on_click(move |_, _, cx| {
                                        rox_core::desktop::reveal_path(
                                            cx,
                                            "preset browser: reveal preset",
                                            &path,
                                        )
                                    }),
                            )
                        }
                        MenuTarget::Folder(path) => menu.item(
                            PopupMenuItem::new(rox_i18n::t!("milkdrop-reveal-folder"))
                                .icon(Icon::default().path(icons::FOLDER))
                                .on_click(move |_, _, cx| {
                                    rox_core::desktop::reveal_path(
                                        cx,
                                        "preset browser: reveal preset",
                                        Path::new(&path),
                                    )
                                }),
                        ),
                    }
                }
            });

        // The input only wires arrow handlers on a multi-line box, so take them on the way down.
        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .when(self.height.is_none(), |body| body.size_full())
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.step(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.step(1, cx)))
            .capture_action(cx.listener(|this, _: &Enter, _, cx| this.enter(cx)))
            .child(head)
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test path written with `/`, on this platform's separator.
    fn native(path: &str) -> String {
        path.replace('/', std::path::MAIN_SEPARATOR_STR)
    }

    fn preset_paths(paths: &[&str]) -> Vec<PathBuf> {
        paths
            .iter()
            .map(|path| PathBuf::from(native(path)))
            .collect()
    }

    fn folder_rows(rows: &[PresetRow]) -> Vec<(String, u32, usize, bool)> {
        rows.iter()
            .filter_map(|row| match row {
                PresetRow::Folder {
                    label,
                    matched,
                    depth,
                    open,
                    ..
                } => Some((label.to_string(), *matched, *depth, *open)),
                PresetRow::Preset { .. } => None,
            })
            .collect()
    }

    fn preset_labels(tree: &PresetTree, rows: &[PresetRow]) -> Vec<String> {
        rows.iter()
            .filter_map(|row| match row {
                PresetRow::Preset { entry, .. } => Some(tree.entries[*entry].label.to_string()),
                PresetRow::Folder { .. } => None,
            })
            .collect()
    }

    #[test]
    fn the_tree_groups_presets_under_their_folders() {
        let mut tree = PresetTree::build(&preset_paths(&[
            "/packs/cream/Fractal/Aderrasi.milk",
            "/packs/cream/Fractal/Geiss.milk",
            "/packs/cream/Waveform/Rovastar.milk",
        ]));

        let listed = tree.rows("", &HashSet::new(), None, PRESET_ROWS);

        assert_eq!(
            folder_rows(&listed.rows),
            vec![("cream".into(), 3, 0, false)]
        );
        assert!(
            preset_labels(&tree, &listed.rows).is_empty(),
            "nothing open"
        );
        assert_eq!(listed.matched, 3);
        assert_eq!(listed.shown, 0);

        let open: HashSet<String> = [native("/packs/cream")].into_iter().collect();
        let listed = tree.rows("", &open, None, PRESET_ROWS);
        assert_eq!(
            folder_rows(&listed.rows),
            vec![
                ("cream".into(), 3, 0, true),
                ("Fractal".into(), 2, 1, false),
                ("Waveform".into(), 1, 1, false),
            ]
        );
    }

    #[test]
    fn a_query_reaches_presets_inside_closed_folders() {
        let mut tree = PresetTree::build(&preset_paths(&[
            "/packs/cream/Fractal/Aderrasi - Spiral.milk",
            "/packs/cream/Fractal/Geiss - Bloom.milk",
            "/packs/cream/Waveform/Rovastar - Spiral Cage.milk",
        ]));

        let listed = tree.rows("spiral", &HashSet::new(), None, PRESET_ROWS);
        assert_eq!(listed.matched, 2);
        assert_eq!(listed.shown, 2);
        assert_eq!(
            preset_labels(&tree, &listed.rows),
            vec!["Aderrasi - Spiral", "Rovastar - Spiral Cage"]
        );
        assert_eq!(
            folder_rows(&listed.rows),
            vec![
                ("cream".into(), 2, 0, true),
                ("Fractal".into(), 1, 1, true),
                ("Waveform".into(), 1, 1, true),
            ],
            "the counts read the matches, and a search opens what it left"
        );

        let listed = tree.rows("bloom", &HashSet::new(), None, PRESET_ROWS);
        assert_eq!(
            folder_rows(&listed.rows),
            vec![("cream".into(), 1, 0, true), ("Fractal".into(), 1, 1, true)]
        );

        assert_eq!(
            tree.rows("bloom", &HashSet::new(), None, PRESET_ROWS)
                .matched,
            1,
            "Bloom was indexed with a capital"
        );

        let listed = tree.rows("nothing here", &HashSet::new(), None, PRESET_ROWS);
        assert_eq!(listed.matched, 0);
        assert!(listed.rows.is_empty());
    }

    #[test]
    fn the_favorites_switch_keeps_only_the_starred_and_opens_to_them() {
        let mut tree = PresetTree::build(&preset_paths(&[
            "/packs/cream/Fractal/Aderrasi - Spiral.milk",
            "/packs/cream/Fractal/Geiss - Bloom.milk",
            "/packs/cream/Waveform/Rovastar - Spiral Cage.milk",
        ]));
        let starred: HashSet<PathBuf> =
            preset_paths(&["/packs/cream/Waveform/Rovastar - Spiral Cage.milk"])
                .into_iter()
                .collect();

        let listed = tree.rows("", &HashSet::new(), Some(&starred), PRESET_ROWS);
        assert_eq!(listed.matched, 1);
        assert_eq!(
            preset_labels(&tree, &listed.rows),
            vec!["Rovastar - Spiral Cage"]
        );
        assert_eq!(
            folder_rows(&listed.rows),
            vec![
                ("cream".into(), 1, 0, true),
                ("Waveform".into(), 1, 1, true)
            ]
        );

        let listed = tree.rows("bloom", &HashSet::new(), Some(&starred), PRESET_ROWS);
        assert_eq!(listed.matched, 0);
    }

    #[test]
    fn the_row_cap_limits_the_drawing_and_not_the_search() {
        let paths: Vec<String> = (0..50)
            .map(|n| format!("/packs/cream/Fractal/preset {n:02}.milk"))
            .collect();
        let mut tree = PresetTree::build(&paths.iter().map(PathBuf::from).collect::<Vec<_>>());

        let listed = tree.rows("preset", &HashSet::new(), None, 10);
        assert_eq!(listed.matched, 50, "every preset was tested");
        assert_eq!(listed.shown, 10, "ten of them got a row");
        assert_eq!(preset_labels(&tree, &listed.rows).len(), 10);

        let listed = tree.rows("preset 0", &HashSet::new(), None, 10);
        assert_eq!(listed.matched, 10);
        assert_eq!(listed.shown, 10);
    }

    #[test]
    fn separate_roots_each_get_a_top_row() {
        let mut tree = PresetTree::build(&preset_paths(&[
            "/packs/cream/Fractal/one.milk",
            "/other/drive/pack/two.milk",
        ]));
        let listed = tree.rows("", &HashSet::new(), None, PRESET_ROWS);
        assert_eq!(
            folder_rows(&listed.rows),
            vec![
                ("Fractal".into(), 1, 0, false),
                ("pack".into(), 1, 0, false)
            ]
        );
        assert_eq!(listed.matched, 2);
    }

    #[test]
    fn the_way_down_to_a_preset_is_its_folder_chain() {
        let tree = PresetTree::build(&preset_paths(&[
            "/packs/cream/Fractal/Deep/Aderrasi.milk",
            "/packs/cream/Waveform/Rovastar.milk",
        ]));
        let mut chain = tree.ancestors(&native("/packs/cream/Fractal/Deep"));
        chain.sort();
        assert_eq!(
            chain,
            vec![
                native("/packs/cream"),
                native("/packs/cream/Fractal"),
                native("/packs/cream/Fractal/Deep"),
            ]
        );

        assert!(tree.ancestors(&native("/packs/creamy")).is_empty());
    }

    #[test]
    fn a_folder_hands_the_grid_its_children_and_its_own_presets() {
        let tree = PresetTree::build(&preset_paths(&[
            "/packs/cream/Fractal/Deep/Aderrasi.milk",
            "/packs/cream/Fractal/Geiss.milk",
            "/packs/cream/Waveform/Rovastar.milk",
        ]));
        let (folders, presets) = tree.contents(None);
        assert_eq!(
            folders
                .iter()
                .map(|node| node.label.as_str())
                .collect::<Vec<_>>(),
            vec!["cream"]
        );
        assert!(presets.is_empty());

        let (folders, presets) = tree.contents(Some(&native("/packs/cream/Fractal")));
        assert_eq!(
            folders
                .iter()
                .map(|node| node.label.as_str())
                .collect::<Vec<_>>(),
            vec!["Deep"]
        );
        assert_eq!(
            presets
                .iter()
                .map(|&entry| tree.entries[entry].label.to_string())
                .collect::<Vec<_>>(),
            vec!["Geiss"]
        );

        let (folders, presets) = tree.contents(Some(&native("/packs/nowhere")));
        assert!(folders.is_empty() && presets.is_empty());
    }

    fn top_labels(tree: &PresetTree) -> Vec<&str> {
        let (folders, _) = tree.contents(None);
        folders.iter().map(|node| node.label.as_str()).collect()
    }

    #[test]
    fn the_users_own_folder_opens_into_the_top_level() {
        let own = PathBuf::from(native("/data/rox/milkdrop/presets"));
        let added = PathBuf::from(native("/data/packs/cream"));
        let tree = PresetTree::build_in(
            &preset_paths(&[
                "/data/rox/milkdrop/presets/Zeal/One.milk",
                "/data/rox/milkdrop/presets/rox/rox - Tidewater.milk",
                "/data/rox/milkdrop/presets/Loose.milk",
                "/data/packs/cream/Fractal/Geiss.milk",
                "/data/packs/cream/Waveform/Rovastar.milk",
            ]),
            &[own.clone(), added],
            Some(&own.join("rox")),
        );

        // The shipped folder leads, and the added folder stays a folder of its own.
        assert_eq!(top_labels(&tree), vec!["rox", "cream", "Zeal"]);
        assert!(tree.is_shipped(&native("/data/rox/milkdrop/presets/rox")));
        assert!(tree.node(&native("/data/rox/milkdrop/presets")).is_none());

        let (_, loose) = tree.contents(None);
        assert_eq!(
            loose
                .iter()
                .map(|&entry| tree.entries[entry].label.to_string())
                .collect::<Vec<_>>(),
            vec!["Loose"]
        );
    }

    #[test]
    fn loose_presets_in_the_opened_folder_are_rows_at_the_top() {
        let own = PathBuf::from(native("/data/presets"));
        let mut tree = PresetTree::build_in(
            &preset_paths(&[
                "/data/presets/Zeal/One.milk",
                "/data/presets/Zeal/Two.milk",
                "/data/presets/Loose.milk",
            ]),
            &[own],
            None,
        );

        let listed = tree.rows("", &HashSet::new(), None, usize::MAX);
        assert_eq!(listed.matched, 3);
        assert_eq!(
            listed.rows.last(),
            Some(&PresetRow::Preset { entry: 2, depth: 0 })
        );
        assert_eq!(folder_rows(&listed.rows).len(), 1);
    }

    #[test]
    fn a_folder_holding_only_what_rox_ships_is_the_top_level() {
        let shipped = PathBuf::from(native("/data/presets/rox"));
        let tree = PresetTree::build_in(
            &preset_paths(&["/data/presets/rox/rox - Tidewater.milk"]),
            &[PathBuf::from(native("/data/presets"))],
            Some(&shipped),
        );

        assert_eq!(top_labels(&tree), vec!["rox"]);
        assert!(tree.is_shipped(&native("/data/presets/rox")));
    }

    #[test]
    fn two_scanned_folders_under_one_parent_stay_apart() {
        let own = PathBuf::from(native("/home/me/.local/share/rox/milkdrop/presets"));
        let added = PathBuf::from(native("/home/me/Packs"));
        let tree = PresetTree::build_in(
            &preset_paths(&[
                "/home/me/.local/share/rox/milkdrop/presets/Zeal/One.milk",
                "/home/me/.local/share/rox/milkdrop/presets/Mine/Two.milk",
                "/home/me/Packs/Fractal/Geiss.milk",
                "/home/me/Packs/Waveform/Rovastar.milk",
            ]),
            &[own, added],
            None,
        );

        assert_eq!(top_labels(&tree), vec!["Mine", "Packs", "Zeal"]);
    }

    #[test]
    fn a_failure_reads_without_projectms_tag_or_the_whole_path() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-failure-text-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let preset = dir.join("Geiss - Bloom.milk");
        std::fs::write(&preset, b"").unwrap();

        let parse = format!(
            "[MilkdropPreset] Could not parse preset file \"{}\".",
            preset.display()
        );
        assert_eq!(
            failure_text(&preset, &parse),
            "Could not parse preset file \"Geiss - Bloom.milk\"."
        );
        assert_eq!(
            failure_text(
                &preset,
                "[PerFrameContext] Could not compile per-frame code: syntax error(L3 C18)"
            ),
            "Could not compile per-frame code: syntax error(L3 C18)"
        );

        assert_eq!(
            failure_text(&preset, "took too long [sic] to compile"),
            "took too long [sic] to compile"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_texture_two_shaders_sample_is_named_once() {
        let notes = [
            PresetNote::Texture("lava".into()),
            PresetNote::CompositeShader(String::new()),
            PresetNote::Texture("clouds".into()),
            PresetNote::Texture("lava".into()),
        ];
        assert_eq!(missing_textures(&notes), vec!["lava", "clouds"]);
        assert!(misses_texture(&notes));
        assert!(!misses_texture(&[PresetNote::WarpShader(String::new())]));
    }

    #[test]
    fn a_shaders_reason_reads_as_one_short_line() {
        assert_eq!(
            clip("0:12(3): error:\n   syntax  error", 240),
            "0:12(3): error: syntax error"
        );
        assert_eq!(clip("abcdef", 3), "abc...");

        assert_eq!(clip("\u{e4}\u{f6}\u{fc}\u{df}", 2), "\u{e4}\u{f6}...");

        let preset = Path::new("/packs/cream/Geiss - Bloom.milk");
        assert_eq!(
            clean_reason(
                preset,
                "[MilkdropShader] Preset composite shader is missing \"shader_body\" entry point."
            ),
            "Preset composite shader is missing \"shader_body\" entry point."
        );
    }

    #[test]
    fn the_archive_hint_only_follows_an_archive() {
        let skipped = |kinds: &[&str]| -> Vec<(String, usize)> {
            kinds.iter().map(|kind| (kind.to_string(), 1)).collect()
        };
        assert!(skipped_archive(&skipped(&["milk2", "zip"])));
        assert!(skipped_archive(&skipped(&["7z"])));
        assert!(!skipped_archive(&skipped(&["milk2", "fx"])));
        assert!(!skipped_archive(&[]));
    }

    #[test]
    fn a_preset_is_named_by_its_file_stem() {
        assert_eq!(
            preset_label(Path::new("/packs/cream/Geiss - Spiral Artifact.milk")),
            "Geiss - Spiral Artifact"
        );
        assert_eq!(preset_label(Path::new("/packs/cream/")), "cream");
    }
}
