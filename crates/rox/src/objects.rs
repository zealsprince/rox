//! Objects: one canvas item lifted out of a canvas with everything it uses,
//! saved as a `.roxo`, and placed into another canvas. A multi-part object
//! is a Group item. The archive's format and its read rules live in
//! [`rox_core::settings::roxo`]; this is the app's half: the installed list,
//! export, place and the place confirm.
//!
//! An object from outside is a stranger's file. Installing only copies it
//! into the objects folder. Placing merges it into the live stores, never
//! replacing anything there, and the shaders it brings arrive unapproved
//! behind the same gate a workspace's do. Nothing it carries switches its
//! own code on. Script associations wait on spike S4.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    App, AppContext as _, Context, Entity, EntityId, FocusHandle, Focusable as _, SharedString,
    Window,
};
use gpui_component::input::InputState;
use rox_canvas::{Anchor, CanvasItem, CanvasState, Content};
use rox_core::settings::roxo::{self, ObjectBundle};
use rox_core::settings::{
    self, Asset, NamedLayout, NamedShader, WorkspaceBundle, WorkspaceMeta, assets,
};
use rox_dock::{PanelView, StackPanel, TabPanel};
use rox_panel_api::panel::shader;
use rox_panel_api::signal_ui::{self, SignalHost as _};
use rox_viz::signal::{Route, Signal, Source};

use crate::canvas::edit;
use crate::panels::canvas::CanvasPanel;
use crate::workspace::Workspace;
use crate::workspaces::{self, PendingShader};
use rox_panel_kit::PlaceholderKey as _;

thread_local! {
    /// The canvas that last held focus, for a document opened from outside.
    static LAST_FOCUSED: Cell<Option<EntityId>> = const { Cell::new(None) };
}

// ── Installed objects ──

/// Copy into `objects/`, name deduped. Places nothing and unpacks nothing.
/// Returns the stored name.
pub fn install(archive: &Path) -> Result<String, String> {
    install_in(&roxo::objects_dir(), archive)
}

fn install_in(dir: &Path, archive: &Path) -> Result<String, String> {
    // Read through rox-package's rules before anything is copied, so a file
    // that fails them never lands in the folder.
    let bundle = roxo::read_bundle(archive)?;

    let base = if bundle.name.trim().is_empty() {
        archive
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default()
    } else {
        bundle.name.clone()
    };
    let base = settings::safe_file_stem(
        &rox_package::text::plain(&base, rox_package::text::TITLE_MAX, false),
        "object",
    );
    let name = workspaces::unique_name(&base, |candidate| dir.join(file_name(candidate)).exists());

    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    copy_in(archive, &dir.join(file_name(&name)))?;

    Ok(name)
}

/// A catalog update's Replace: the downloaded `.roxo` copied over `into`, the
/// file an earlier install stored, which keeps its name. The download is
/// read under the archive rules first and the copy lands by rename, so a
/// failure leaves `into` as it was. The caller checks `into` is an
/// installed object. Returns the kept name.
pub(crate) fn replace(archive: &Path, into: &Path) -> Result<String, String> {
    roxo::read_bundle(archive)?;

    let name = into
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{} has no name", into.display()))?;
    copy_in(archive, into)?;

    Ok(name)
}

/// Through a dot-named file beside `to`, which the list skips, then renamed.
fn copy_in(archive: &Path, to: &Path) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", to.display());
    let (Some(dir), Some(name)) = (to.parent(), to.file_name()) else {
        return Err(format!("{} isn't a file in a folder", to.display()));
    };
    let tmp = dir.join(format!(".{}.incoming", name.to_string_lossy()));

    let copied = rox_package::fresh::copy(archive, &tmp)
        .and_then(|_| std::fs::rename(&tmp, to))
        .map_err(fail);
    if copied.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }

    copied
}

/// Installed objects by name, sorted. Named after the file, so the list is
/// one directory read.
pub fn all() -> Vec<(String, PathBuf)> {
    all_in(&roxo::objects_dir())
}

fn all_in(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut found: Vec<(String, PathBuf)> = entries
        .flatten()
        // A symlink isn't followed: only files rox copied in count.
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| is_object(path))
        .filter_map(|path| {
            let stem = path.file_stem()?.to_str()?.to_string();
            // A name rox stores is already plain; one copied in by hand that
            // isn't can't be placed, so it isn't listed either.
            (!stem.starts_with('.') && assets::flat_name(&stem)).then_some((stem, path))
        })
        .collect();
    found.sort_by_key(|a| a.0.to_lowercase());

    found
}

/// A missing file is a success: the list can be one external delete stale.
pub fn remove(name: &str) -> Result<(), String> {
    let path = path_in(&roxo::objects_dir(), name)?;

    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// The file an installed name keeps. A name is only ever joined onto the
/// folder as one plain component.
fn path_in(dir: &Path, name: &str) -> Result<PathBuf, String> {
    if !assets::flat_name(name) || name.starts_with('.') {
        return Err(format!("{name:?} isn't an object name"));
    }

    Ok(dir.join(file_name(name)))
}

fn file_name(name: &str) -> String {
    format!("{name}.{}", roxo::EXT)
}

fn is_object(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(roxo::EXT))
}

// ── Export ──

/// What [`export`] writes: the bundle, and each table entry's file.
pub(crate) struct Lifted {
    pub bundle: ObjectBundle,
    pub files: Vec<(Asset, PathBuf)>,
}

/// The card filled in before an export.
pub(crate) struct Card {
    pub name: String,
    pub meta: WorkspaceMeta,
}

/// Lift an item out of a live canvas: its tree, the assets it names, the
/// pool shaders and signals it uses, the routes aimed at it.
pub(crate) fn export(
    canvas: &CanvasPanel,
    item: &str,
    card: Card,
    out: &Path,
    cx: &App,
) -> Result<(), String> {
    // Each grid's dock as it stands now, not as it was loaded.
    let config = canvas.saved(cx);

    let mut lifted = lift(
        &config.canvas,
        &config.routes,
        item,
        &settings::shader_pool(),
        &canvas.hub().pool(),
        &assets::all(),
        &assets::dir(),
    )?;
    if !card.name.trim().is_empty() {
        lifted.bundle.name = card.name.trim().to_string();
    }
    lifted.bundle.meta = card.meta;
    lifted
        .bundle
        .meta
        .stamp(&chrono::Utc::now().format("%Y-%m-%d").to_string());

    roxo::write(out, &lifted.bundle, &lifted.files)
}

/// The pure half of [`export`], against the pools and the store as given.
pub(crate) fn lift(
    canvas: &CanvasState,
    routes: &[Route],
    id: &str,
    pool: &[NamedShader],
    signals: &[Signal],
    store: &[Asset],
    store_dir: &Path,
) -> Result<Lifted, String> {
    let item = canvas
        .find(id)
        .cloned()
        .ok_or_else(|| format!("the canvas has no item {id}"))?;

    let mut ids = HashSet::new();
    let mut used = BTreeSet::new();
    walk(&item, &mut |node| {
        ids.insert(node.id.clone());
        used.extend(node.assets().map(str::to_string));
    });

    let routes: Vec<Route> = routes
        .iter()
        .filter(|route| {
            route
                .target
                .rsplit_once('.')
                .is_some_and(|(id, _)| ids.contains(id))
        })
        .cloned()
        .collect();

    // Exports leak nothing: the shader file bookmarks go.
    let mut json = serde_json::to_value(&item).map_err(|e| format!("{id}: {e}"))?;
    roxo::scrub(&mut json);

    let names = roxo::shader_names(&json);
    let shaders: Vec<NamedShader> = pool
        .iter()
        .filter(|shader| names.contains(&shader.name))
        .map(|shader| NamedShader {
            path: None,
            ..shader.clone()
        })
        .collect();
    used.extend(
        shaders
            .iter()
            .flat_map(|shader| &shader.assets)
            .map(|carried| carried.asset.clone())
            .filter(|asset| !asset.is_empty()),
    );

    // The canvas's routes and the item's own, then the signals any of those
    // total, so an aggregate keeps the signal it follows.
    let mut wanted: BTreeSet<u64> = routes
        .iter()
        .filter(|route| route.time.is_none())
        .map(|route| route.signal)
        .collect();
    wanted.extend(roxo::route_signals(&json));
    loop {
        let followed: Vec<u64> = signals
            .iter()
            .filter(|signal| wanted.contains(&signal.id))
            .filter_map(|signal| match signal.source {
                Source::Aggregate { of, .. } => Some(of),
                _ => None,
            })
            .filter(|of| !wanted.contains(of))
            .collect();
        if followed.is_empty() {
            break;
        }

        wanted.extend(followed);
    }
    let signals: Vec<Signal> = signals
        .iter()
        .filter(|signal| wanted.contains(&signal.id))
        .cloned()
        .collect();

    let mut table = Vec::new();
    let mut files = Vec::new();
    for asset_id in &used {
        let Some(asset) = store.iter().find(|asset| &asset.id == asset_id) else {
            log::warn!("objects: {id} names asset {asset_id}, which the store doesn't hold");
            continue;
        };
        if !assets::flat_name(&asset.file) {
            continue;
        }

        files.push((asset.clone(), store_dir.join(&asset.file)));
        table.push(asset.clone());
    }

    let bundle = ObjectBundle {
        name: if item.name.trim().is_empty() {
            item.id.clone()
        } else {
            item.name.clone()
        },
        requires: roxo::requires(&json),
        item: json,
        routes,
        signals,
        shaders,
        assets: table,
        ..ObjectBundle::default()
    };

    Ok(Lifted { bundle, files })
}

/// The item and every item inside it, parents first.
fn walk(item: &CanvasItem, f: &mut impl FnMut(&CanvasItem)) {
    f(item);
    if let Content::Group { items } = &item.content {
        for child in items {
            walk(child, f);
        }
    }
}

// ── Place ──

/// For each object asset whose bytes the store already holds, the store's
/// id. The rest need importing.
pub(crate) fn reused(incoming: &[Asset], store: &[Asset]) -> HashMap<String, String> {
    incoming
        .iter()
        .filter_map(|asset| {
            store
                .iter()
                .find(|held| held.sha256 == asset.sha256 && held.bytes == asset.bytes)
                .map(|held| (asset.id.clone(), held.id.clone()))
        })
        .collect()
}

/// Adds the object's shaders to the pool, merging rather than replacing. A
/// name already held with the same source is reused, one held with other
/// source gets a numbered name. Returns the renames.
pub(crate) fn merge_shaders(
    pool: &mut Vec<NamedShader>,
    incoming: Vec<NamedShader>,
) -> HashMap<String, String> {
    let mut renamed = HashMap::new();

    for shader in incoming {
        if shader.name.trim().is_empty() {
            continue;
        }

        let print = shader::fingerprint(&shader.source);
        let same = |held: &NamedShader| shader::fingerprint(&held.source) == print;

        // The same code placed before under a numbered name is that copy.
        let numbered = format!("{} (", shader.name);
        if let Some(held) = pool.iter().find(|held| {
            (held.name == shader.name || held.name.starts_with(&numbered)) && same(held)
        }) {
            if held.name != shader.name {
                renamed.insert(shader.name.clone(), held.name.clone());
            }
            continue;
        }

        let name = workspaces::unique_name(&shader.name, |candidate| {
            pool.iter().any(|held| held.name == candidate)
        });
        if name != shader.name {
            renamed.insert(shader.name.clone(), name.clone());
        }

        pool.push(NamedShader {
            name,
            path: None,
            ..shader
        });
    }

    renamed
}

/// Adds the object's signals to the pool under fresh ids. A signal id in an
/// object is local, so every one gets the pool's next. A name already taken
/// gets a number. Returns the object's ids mapped to the pool's.
pub(crate) fn merge_signals(pool: &mut Vec<Signal>, incoming: &[Signal]) -> HashMap<u64, u64> {
    let mut next = pool.iter().map(|signal| signal.id).max().unwrap_or(0) + 1;
    let mut ids = HashMap::new();
    for signal in incoming {
        if let std::collections::hash_map::Entry::Vacant(slot) = ids.entry(signal.id) {
            slot.insert(next);
            next += 1;
        }
    }

    let mut added = HashSet::new();
    for signal in incoming {
        if !added.insert(signal.id) {
            continue;
        }

        let mut signal = signal.clone();
        signal.id = ids[&signal.id];
        if let Source::Aggregate { of, .. } = &mut signal.source
            && let Some(&to) = ids.get(of)
        {
            *of = to;
        }
        if !signal.name.is_empty() {
            signal.name = workspaces::unique_name(&signal.name, |candidate| {
                pool.iter().any(|held| held.name == candidate)
            });
        }

        pool.push(signal);
    }

    ids
}

/// The object's item made to fit `canvas`: every id fresh, every asset the
/// store's, and its routes re-aimed at the new ids and the pool's signals.
/// A route whose item or signal didn't come along is dropped.
pub(crate) fn rebase(
    mut item: CanvasItem,
    routes: &[Route],
    canvas: &CanvasState,
    assets: &HashMap<String, String>,
    signals: &HashMap<u64, u64>,
) -> (CanvasItem, Vec<Route>) {
    let mut taken = HashSet::new();
    canvas.walk(&mut |held, _| {
        taken.insert(held.id.clone());
    });

    let mut ids = HashMap::new();
    renumber(&mut item, &mut taken, &mut ids, assets);

    let routes = routes
        .iter()
        .filter_map(|route| {
            let (id, property) = route.target.rsplit_once('.')?;
            let id = ids.get(id)?;
            // A time route reads no signal, so none has to come along, and
            // the id it kept from an earlier pick means nothing in this pool.
            let signal = match route.time {
                Some(_) => 0,
                None => *signals.get(&route.signal)?,
            };

            Some(Route {
                target: format!("{id}.{property}"),
                signal,
                ..route.clone()
            })
        })
        .collect();

    (item, routes)
}

/// `CanvasState::fresh_id`'s naming, counted against the ids handed out so
/// far in this placement too, since they aren't in the canvas yet.
fn renumber(
    item: &mut CanvasItem,
    taken: &mut HashSet<String>,
    ids: &mut HashMap<String, String>,
    assets: &HashMap<String, String>,
) {
    let stem = if item.id.is_empty() {
        "item".to_string()
    } else {
        item.id.clone()
    };
    let fresh = if taken.contains(&stem) {
        (2..)
            .map(|n| format!("{stem}-{n}"))
            .find(|id| !taken.contains(id))
            .expect("an unbounded range finds a free id")
    } else {
        stem
    };
    taken.insert(fresh.clone());
    ids.entry(std::mem::replace(&mut item.id, fresh.clone()))
        .or_insert(fresh);

    item.assets_mut(&mut |asset| {
        if let Some(to) = assets.get(asset.as_str()) {
            *asset = to.clone();
        }
    });

    if let Content::Group { items } = &mut item.content {
        for child in items {
            renumber(child, taken, ids, assets);
        }
    }
}

/// Add an installed object to a canvas: assets into the live store, shaders
/// and signals into the pools, ids made fresh, routes re-aimed. One undo
/// step takes the items and their routes back out. What it added to the
/// store and the pools stays, as an image added and deleted again does.
pub(crate) fn place(
    canvas: &mut CanvasPanel,
    name: &str,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) -> Result<String, String> {
    let archive = path_in(&roxo::objects_dir(), name)?;
    let bundle = roxo::read_bundle(&archive)?;

    // Parsed once up front so a broken item stops here, before anything is
    // added to the stores.
    let item: CanvasItem =
        serde_json::from_value(bundle.item.clone()).map_err(|e| format!("{name}: {e}"))?;
    let alone = CanvasState {
        items: vec![item],
        ..CanvasState::default()
    };
    if !edit::fits(&alone, canvas.levels_left()) {
        return Err(format!("{name} nests deeper than this canvas has room for"));
    }

    // Every file is read and checked against its hash before any goes into
    // the store, so a bad one leaves the store as it was.
    let mut asset_ids = reused(&bundle.assets, &assets::all());
    let mut incoming = Vec::new();
    for asset in &bundle.assets {
        if !asset_ids.contains_key(&asset.id) {
            incoming.push((asset, roxo::read_asset(&archive, asset)?));
        }
    }
    for (asset, bytes) in incoming {
        let stored = assets::import_bytes(&asset.file, &bytes)?;
        asset_ids.insert(asset.id.clone(), stored.id);
    }

    // A shader in the pool runs nowhere until a surface names it, and a
    // stranger's source isn't approved, so it paints as off behind the
    // shared gate until someone approves it there or in the confirm.
    let mut shaders = bundle.shaders.clone();
    for carried in shaders.iter_mut().flat_map(|shader| &mut shader.assets) {
        carried.asset = asset_ids.get(&carried.asset).cloned().unwrap_or_default();
    }
    let mut pool = settings::shader_pool();
    let held = pool.len();
    let renamed = merge_shaders(&mut pool, shaders);
    if pool.len() != held {
        settings::set_shader_pool(pool);
    }

    let hub: Arc<_> = canvas.hub().clone();
    let mut signal_ids = HashMap::new();
    if !bundle.signals.is_empty() {
        hub.edit(|pool| signal_ids = merge_signals(pool, &bundle.signals));
        signal_ui::persist_pool_soon(&hub, cx);
    }

    let mut json = bundle.item;
    roxo::rename_shaders(&mut json, &renamed);
    roxo::remap_route_signals(&mut json, &signal_ids);
    let item: CanvasItem = serde_json::from_value(json).map_err(|e| format!("{name}: {e}"))?;

    // An item's `action` is a command id and travels as plain data. It only
    // ever reaches `keymap::dispatch`, which runs nothing outside its list.
    let (mut item, routes) = rebase(
        item,
        &bundle.routes,
        &canvas.config.canvas,
        &asset_ids,
        &signal_ids,
    );
    item.place.anchor = Anchor::Center;
    for axis in &mut item.place.position.xy {
        *axis = axis.zeroed();
    }

    let id = item.id.clone();
    let stage = rox_canvas::Frame::stage(&canvas.config.canvas.stage, canvas.viewport()).size;
    canvas.change_routed(
        move |canvas, all| {
            item.place.position = edit::cascaded(&canvas.items, &item.place, stage);
            canvas.items.push(item);
            all.extend(routes);
        },
        window,
        cx,
    );
    canvas.select(Some(id.clone()), window, cx);

    Ok(id)
}

// ── The confirm ──

/// What the place confirm reads out, built once when it opens.
pub(crate) struct PlaceCard {
    /// The installed name, what [`place`] takes.
    pub name: String,
    pub title: String,
    pub byline: Option<SharedString>,
    pub description: Option<SharedString>,
    /// What it uses that won't run here: plugins, then renderers.
    pub requires: Vec<SharedString>,
    /// The unpacked size, said only past [`roxo::WARN_BYTES`].
    pub heavy: Option<SharedString>,
    pub weight: Vec<SharedString>,
    pub shaders: Vec<PendingShader>,
    /// The object's own screenshots, read from its installed file.
    pub previews: Option<crate::previews::Set>,
}

impl PlaceCard {
    pub(crate) fn of(name: &str, bundle: &ObjectBundle) -> PlaceCard {
        // The workspace review's own walk, over a bundle holding just the
        // object, so an object's code is listed exactly as a look's is.
        let look = WorkspaceBundle {
            shaders: bundle.shaders.clone(),
            layouts: vec![NamedLayout {
                name: String::new(),
                dump: bundle.item.clone(),
                size: None,
            }],
            ..WorkspaceBundle::default()
        };

        let meta = &bundle.meta;
        let mut byline = Vec::new();
        if !meta.author.trim().is_empty() {
            byline.push(
                rox_i18n::t!("workspace-byline-author", author = meta.author.trim()).to_string(),
            );
        }
        if !meta.version.trim().is_empty() {
            byline.push(
                rox_i18n::t!("workspace-byline-version", version = meta.version.trim()).to_string(),
            );
        }

        let mut renderers = BTreeSet::new();
        crate::canvas::target::named_renderers(&bundle.item, &mut renderers);

        let unpacked = bundle.unpacked();

        PlaceCard {
            name: name.to_string(),
            title: if bundle.name.trim().is_empty() {
                name.to_string()
            } else {
                bundle.name.clone()
            },
            byline: (!byline.is_empty()).then(|| byline.join(", ").into()),
            description: (!meta.description.trim().is_empty())
                .then(|| meta.description.trim().to_string().into()),
            requires: workspaces::requires_lines(
                &bundle.requires,
                &renderers,
                &|id| rox_services::plugins::is_running(id),
                &workspaces::renderer_ready,
            ),
            heavy: (unpacked > roxo::WARN_BYTES).then(|| {
                // Decimal, since the string says MB.
                let mb = unpacked as f64 / 1_000_000.0;
                rox_i18n::t!("canvas-object-heavy", size = format!("{mb:.0}"))
            }),
            weight: crate::canvas::cost::warnings(&crate::canvas::cost::weigh_object(bundle)),
            shaders: workspaces::unapproved_shaders(&look),
            previews: crate::previews::Set::of_object(
                if bundle.name.trim().is_empty() {
                    name
                } else {
                    &bundle.name
                },
                &roxo::objects_dir().join(file_name(name)),
                &meta.previews,
            ),
        }
    }

    /// Whether the confirm has anything to say: code to approve, a plugin
    /// that isn't running, or a size or weight warning. The card's byline
    /// and description are only the author's words, so they don't count.
    pub(crate) fn needs_review(&self) -> bool {
        !self.shaders.is_empty()
            || !self.requires.is_empty()
            || self.heavy.is_some()
            || !self.weight.is_empty()
    }

    pub(crate) fn shader_line(&self) -> Option<SharedString> {
        if self.shaders.is_empty() {
            return None;
        }

        let names: Vec<&str> = self
            .shaders
            .iter()
            .map(|shader| shader.label.as_str())
            .collect();
        Some(rox_i18n::t!(
            "workspace-apply-shader-count",
            count = self.shaders.len() as u64,
            names = names.join(", ")
        ))
    }

    /// The same approval the workspace review grants. Only ever called from
    /// the confirm's Approve and Place.
    pub(crate) fn approve_shaders(&self) {
        for pending in &self.shaders {
            shader::approve(&pending.source);
        }
    }
}

/// The dialog a canvas shows over itself.
pub(crate) enum Dialog {
    /// The card filled in before an export, then the save prompt.
    Export {
        item: String,
        fields: Vec<Entity<InputState>>,
    },
    /// The one confirm before an object goes in. It holds focus, so Escape
    /// reaches it.
    Place { card: PlaceCard, focus: FocusHandle },
    /// Removing an installed object from the Objects menu.
    Remove {
        name: String,
        file: PathBuf,
        focus: FocusHandle,
    },
    /// Adding the signals a newly placed render target's renderer asks for
    /// and the pool lacks. It holds focus, so Escape reaches it.
    Signals {
        /// The renderer's name.
        name: String,
        /// The target's owner, read again on the yes.
        owner: String,
        /// What would be added, worded when it opened.
        words: Vec<String>,
        focus: FocusHandle,
    },
    /// The enable card for a renderer that isn't switched on or approved,
    /// raised where it was picked. Its Switch On is the approving act.
    Enable {
        card: Box<crate::enable_card::EnableCard>,
        /// The owner placed with it, offered its wanted signals once it's
        /// switched on: None when nothing new was placed.
        then_offer: Option<String>,
        focus: FocusHandle,
    },
}

impl Dialog {
    /// Whether the yes deletes something, or switches on a renderer that
    /// reaches past a calm sandbox. Such a confirm defaults to Cancel: Enter
    /// backs out, Cancel wears the accent, and the yes takes a click.
    pub(crate) fn destructive(&self) -> bool {
        match self {
            Dialog::Remove { .. } => true,
            Dialog::Enable { card, .. } => card.cautious(),
            Dialog::Export { .. } | Dialog::Place { .. } | Dialog::Signals { .. } => false,
        }
    }

    pub(crate) fn focus(&self) -> Option<&FocusHandle> {
        match self {
            Dialog::Place { focus, .. }
            | Dialog::Remove { focus, .. }
            | Dialog::Signals { focus, .. }
            | Dialog::Enable { focus, .. } => Some(focus),
            Dialog::Export { .. } => None,
        }
    }
}

/// Asks before the Objects menu's Remove deletes an installed object.
pub(crate) fn ask_remove(
    canvas: &mut CanvasPanel,
    name: String,
    file: PathBuf,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) {
    let focus = cx.focus_handle();
    focus.focus(window);
    canvas.object_dialog = Some(Dialog::Remove { name, file, focus });
    cx.notify();
}

/// The remove confirm's yes.
pub(crate) fn confirm_remove(
    canvas: &mut CanvasPanel,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) {
    let Some(Dialog::Remove { name, file, .. }) = canvas.object_dialog.take() else {
        return;
    };
    canvas.close_object_dialog(window, cx);

    match remove(&name) {
        Ok(()) => crate::catalog::forget(&file, cx),
        Err(e) => log::warn!("objects: removing {name}: {e}"),
    }
}

/// The export card's fields in order: the name, then the workspace card's
/// author, description and license. Label and placeholder are i18n keys.
pub(crate) const EXPORT_FIELDS: [(&str, &str); 4] = [
    ("canvas-object-name", "canvas-object-name-placeholder"),
    (
        "settings-workspace-card-author",
        "settings-workspace-card-author-placeholder",
    ),
    (
        "settings-workspace-card-description",
        "canvas-object-description-placeholder",
    ),
    (
        "settings-workspace-card-license",
        "settings-workspace-card-license-placeholder",
    ),
];

/// Opens the export card for `item`, its name filled in.
pub(crate) fn open_export(
    canvas: &mut CanvasPanel,
    item: &str,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) {
    let Some(found) = canvas.config.canvas.find(item) else {
        return;
    };
    let name = if found.name.trim().is_empty() {
        found.id.clone()
    } else {
        found.name.clone()
    };

    let fields: Vec<Entity<InputState>> = EXPORT_FIELDS
        .iter()
        .enumerate()
        .map(|(ix, (_, placeholder))| {
            let seed = if ix == 0 { name.clone() } else { String::new() };
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder_key(placeholder, window, cx)
                    .default_value(seed)
            })
        })
        .collect();
    // Next turn: the button that opened the card takes focus on the same
    // press, after this runs.
    if let Some(first) = fields.first().cloned() {
        cx.defer_in(window, move |_, window, cx| {
            first.update(cx, |input, cx| input.focus(window, cx));
        });
    }

    canvas.object_dialog = Some(Dialog::Export {
        item: item.to_string(),
        fields,
    });
    cx.notify();
}

/// The export card's yes: the save prompt, then the write.
pub(crate) fn confirm_export(
    canvas: &mut CanvasPanel,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) {
    let Some(Dialog::Export { item, fields }) = canvas.object_dialog.take() else {
        return;
    };
    canvas.close_object_dialog(window, cx);

    let typed: Vec<String> = fields
        .iter()
        .map(|input| input.read(cx).value().trim().to_string())
        .collect();
    let card = Card {
        name: typed[0].clone(),
        meta: WorkspaceMeta {
            author: typed[1].clone(),
            description: typed[2].clone(),
            license: typed[3].clone(),
            ..WorkspaceMeta::default()
        },
    };

    let home = dirs::home_dir().unwrap_or_default();
    let file = file_name(&settings::safe_file_stem(&card.name, "object"));
    let rx = rox_core::desktop::prompt_for_new_path(
        cx,
        "canvas: export object",
        &home,
        Some(file.as_str()),
    );

    cx.spawn_in(window, async move |this, cx| {
        let Ok(Ok(Some(path))) = rx.await else {
            return;
        };

        this.update_in(cx, |this, window, cx| {
            let label = card.name.clone();
            let toast = match export(this, &item, card, &path, cx) {
                Ok(()) => rox_panel_api::toast::Toast::new(
                    rox_panel_api::panel::Tone::Good,
                    rox_i18n::t!("canvas-object-exported", name = label),
                ),
                Err(e) => {
                    log::warn!("objects: exporting {item} to {}: {e}", path.display());
                    rox_panel_api::toast::Toast::new(rox_panel_api::panel::Tone::Bad, e)
                        .title(rox_i18n::t!("canvas-object-export-failed", name = label))
                }
            };
            toast.show(window, cx);
        })
        .ok();
    })
    .detach();
}

/// Places an installed object, through the place confirm when its card has
/// something to review and straight away when it doesn't. A file that no
/// longer reads, a newer one included, says why in a toast instead.
pub(crate) fn offer(
    canvas: &mut CanvasPanel,
    name: &str,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) {
    let bundle = path_in(&roxo::objects_dir(), name).and_then(|path| roxo::read_bundle(&path));
    let bundle = match bundle {
        Ok(bundle) => bundle,
        Err(e) => {
            log::warn!("objects: reading {name}: {e}");
            rox_panel_api::toast::Toast::new(rox_panel_api::panel::Tone::Bad, e)
                .title(rox_i18n::t!("canvas-object-place-failed", name = name))
                .show(window, cx);
            return;
        }
    };

    let card = PlaceCard::of(name, &bundle);
    if card.needs_review() {
        let focus = cx.focus_handle();
        focus.focus(window);
        canvas.object_dialog = Some(Dialog::Place { card, focus });
        cx.notify();
        return;
    }

    place_card(canvas, &card, window, cx);

    // Next turn, for the same reason the confirm hands focus back late: the
    // menu row or the window the place came from takes focus after this
    // runs, and undo would go nowhere until a click.
    cx.defer_in(window, |this, window, cx| {
        window.focus(&this.focus_handle(cx));
        cx.notify();
    });
}

/// Install a file from outside, then offer it to `canvas`: a drop, or Add
/// File in the Objects menu.
pub(crate) fn offer_file(
    canvas: &mut CanvasPanel,
    path: &Path,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) {
    match install(path) {
        Ok(name) => offer(canvas, &name, window, cx),
        Err(e) => {
            log::warn!("objects: installing {}: {e}", path.display());
            rox_panel_api::toast::Toast::new(rox_panel_api::panel::Tone::Bad, e)
                .title(rox_i18n::t!(
                    "canvas-object-add-failed",
                    file = display_name(path)
                ))
                .show(window, cx);
        }
    }
}

/// The confirm's yes. `approve` is Approve and Place, the one click on this
/// path that may write the approved list.
pub(crate) fn confirm_place(
    canvas: &mut CanvasPanel,
    approve: bool,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) {
    let Some(Dialog::Place { card, .. }) = canvas.object_dialog.take() else {
        return;
    };
    canvas.close_object_dialog(window, cx);

    if approve {
        card.approve_shaders();
    }

    place_card(canvas, &card, window, cx);
}

/// [`place`], with a failure said in a toast.
fn place_card(
    canvas: &mut CanvasPanel,
    card: &PlaceCard,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) {
    if let Err(e) = place(canvas, &card.name, window, cx) {
        log::warn!("objects: placing {}: {e}", card.name);
        rox_panel_api::toast::Toast::new(rox_panel_api::panel::Tone::Bad, e)
            .title(rox_i18n::t!(
                "canvas-object-place-failed",
                name = card.title.as_str()
            ))
            .show(window, cx);
    }
}

pub(crate) fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

// ── Which canvas ──

/// Called as a canvas renders holding focus, itself or inside a grid.
pub(crate) fn note_focused(canvas: EntityId) {
    LAST_FOCUSED.set(Some(canvas));
}

/// Of every canvas in the workspace's window, nested ones included: the one
/// that last held focus, or else the first.
pub(crate) fn canvas_for(ws: &Workspace, cx: &App) -> Option<Entity<CanvasPanel>> {
    let found = canvases(ws, cx);

    let last = LAST_FOCUSED.get();
    found
        .iter()
        .find(|canvas| Some(canvas.entity_id()) == last)
        .or(found.first())
        .cloned()
}

/// Every canvas in the workspace's window, nested ones included.
pub(crate) fn canvases(ws: &Workspace, cx: &App) -> Vec<Entity<CanvasPanel>> {
    fn canvases(node: &Arc<dyn PanelView>, cx: &App, out: &mut Vec<Entity<CanvasPanel>>) {
        let view = node.view();
        if let Ok(stack) = view.clone().downcast::<StackPanel>() {
            for child in stack.read(cx).panels() {
                canvases(child, cx, out);
            }
            return;
        }
        if let Ok(tabs) = view.downcast::<TabPanel>() {
            for panel in tabs.read(cx).panels() {
                if let Ok(canvas) = panel.view().downcast::<CanvasPanel>() {
                    out.push(canvas);
                }
            }
        }
    }

    let mut found = Vec::new();
    for dock in ws.docks(cx) {
        canvases(&dock.read(cx).items().view(), cx, &mut found);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use rox_core::settings::{AssetKind, ShaderAsset};
    use serde_json::json;

    fn canvas(items: serde_json::Value) -> CanvasState {
        serde_json::from_value(json!({ "items": items })).expect("a canvas parses")
    }

    fn image(id: &str, asset: &str) -> serde_json::Value {
        json!({ "id": id, "content": { "kind": "image", "asset": asset } })
    }

    fn group(id: &str, items: serde_json::Value) -> serde_json::Value {
        json!({ "id": id, "content": { "kind": "group", "items": items } })
    }

    fn asset(id: &str, bytes: &[u8]) -> Asset {
        Asset {
            id: id.to_string(),
            file: format!("{id}.png"),
            kind: AssetKind::Image,
            sha256: assets::sha256_hex(bytes),
            bytes: bytes.len() as u64,
        }
    }

    fn route(target: &str, signal: u64) -> Route {
        Route {
            signal,
            target: target.to_string(),
            ..Route::default()
        }
    }

    fn signal(id: u64, name: &str) -> Signal {
        Signal {
            id,
            name: name.to_string(),
            ..Signal::default()
        }
    }

    fn shader(name: &str, source: &str) -> NamedShader {
        NamedShader {
            name: name.to_string(),
            source: source.to_string(),
            path: None,
            assets: Vec::new(),
        }
    }

    /// A group of two images and a loose image beside it.
    fn stage() -> CanvasState {
        canvas(json!([
            group("pair", json!([image("left", "a"), image("right", "b")])),
            image("loose", "c"),
        ]))
    }

    fn lifted(canvas: &CanvasState, routes: &[Route], signals: &[Signal], id: &str) -> Lifted {
        let store = [asset("a", b"a"), asset("b", b"b"), asset("c", b"c")];
        lift(
            canvas,
            routes,
            id,
            &[],
            signals,
            &store,
            Path::new("/store"),
        )
        .unwrap()
    }

    #[test]
    fn export_brings_the_assets_a_group_uses() {
        let out = lifted(&stage(), &[], &[], "pair");

        let ids: Vec<&str> = out.bundle.assets.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert_eq!(out.files[0].1, Path::new("/store/a.png"));
        assert_eq!(out.bundle.name, "pair");

        // A pool shader the item picks brings its own images along.
        let canvas = canvas(json!([{
            "id": "glow",
            "content": { "kind": "shader", "shader": { "name": "Glow", "path": "/home/me/g.wgsl" } },
        }]));
        let mut glow = shader("Glow", "fn fs_user() {}");
        glow.path = Some(PathBuf::from("/home/me/g.wgsl"));
        glow.assets = vec![ShaderAsset {
            file: "plate.png".to_string(),
            asset: "c".to_string(),
            data: String::new(),
        }];
        let store = [asset("c", b"c")];
        let out = lift(&canvas, &[], "glow", &[glow], &[], &store, Path::new("/s")).unwrap();

        assert_eq!(out.bundle.shaders.len(), 1);
        assert!(out.bundle.shaders[0].path.is_none());
        assert_eq!(out.bundle.assets[0].id, "c");
        assert!(out.bundle.item["content"]["shader"].get("path").is_none());
    }

    #[test]
    fn export_brings_the_routes_aimed_at_a_child() {
        let routes = [
            route("left.opacity", 1),
            route("pair.y", 2),
            route("loose.x", 3),
        ];
        let out = lifted(&stage(), &routes, &[], "pair");

        let targets: Vec<&str> = out
            .bundle
            .routes
            .iter()
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(targets, ["left.opacity", "pair.y"]);
    }

    #[test]
    fn export_brings_only_the_signals_those_routes_read() {
        let routes = [route("left.opacity", 1), route("loose.x", 3)];
        let total = Signal {
            id: 4,
            source: Source::Aggregate { of: 5, rate: 1. },
            ..Signal::default()
        };
        let signals = [
            signal(1, "Bass"),
            signal(2, "Kick"),
            signal(3, "Level"),
            total,
            signal(5, "Hat"),
        ];

        let out = lifted(&stage(), &routes, &signals, "pair");
        let ids: Vec<u64> = out.bundle.signals.iter().map(|s| s.id).collect();
        assert_eq!(ids, [1]);

        // A shader item's own slot route reads a total, which brings the
        // signal it follows.
        let canvas = canvas(json!([{
            "id": "glow",
            "content": { "kind": "shader", "shader": { "routes": [{ "signal": 4, "target": "0" }] } },
        }]));
        let out = lifted(&canvas, &[], &signals, "glow");
        let ids: Vec<u64> = out.bundle.signals.iter().map(|s| s.id).collect();
        assert_eq!(ids, [4, 5]);
    }

    #[test]
    fn placing_twice_gives_distinct_ids() {
        let object: CanvasItem = serde_json::from_value(group(
            "pair",
            json!([image("left", "a"), image("right", "b")]),
        ))
        .unwrap();
        let mut target = stage();

        let (first, _) = rebase(
            object.clone(),
            &[],
            &target,
            &HashMap::new(),
            &HashMap::new(),
        );
        target.items.push(first);
        let (second, _) = rebase(object, &[], &target, &HashMap::new(), &HashMap::new());
        target.items.push(second);

        let mut seen = HashSet::new();
        target.walk(&mut |item, _| {
            assert!(seen.insert(item.id.clone()), "{} twice", item.id);
        });
        assert_eq!(seen.len(), 10);
        assert!(seen.contains("pair-3") && seen.contains("left-3"));
    }

    #[test]
    fn routes_follow_their_items_new_ids() {
        let object: CanvasItem = serde_json::from_value(group(
            "pair",
            json!([image("left", "a"), image("right", "b")]),
        ))
        .unwrap();
        let routes = [
            route("pair.y", 7),
            route("left.rz", 8),
            // Its signal didn't come along, so it's dropped.
            route("right.x", 99),
            // Nor did its item.
            route("elsewhere.x", 7),
        ];
        let signals = HashMap::from([(7, 21), (8, 22)]);

        let (item, routes) = rebase(object, &routes, &stage(), &HashMap::new(), &signals);

        assert_eq!(item.id, "pair-2");
        let got: Vec<(String, u64)> = routes.into_iter().map(|r| (r.target, r.signal)).collect();
        assert_eq!(
            got,
            [("pair-2.y".to_string(), 21), ("left-2.rz".to_string(), 22)]
        );
    }

    #[test]
    fn a_time_route_travels_with_its_item_and_brings_no_signal() {
        let mut drift = route("left.y", 2);
        drift.time = Some(rox_viz::signal::Wave::default());

        // The id it kept from an earlier pick isn't exported.
        let out = lifted(&stage(), &[drift.clone()], &[signal(2, "Kick")], "pair");
        assert!(out.bundle.signals.is_empty());
        assert_eq!(out.bundle.routes.len(), 1);

        let object: CanvasItem = serde_json::from_value(group(
            "pair",
            json!([image("left", "a"), image("right", "b")]),
        ))
        .unwrap();
        let (_, routes) = rebase(object, &[drift], &stage(), &HashMap::new(), &HashMap::new());
        assert_eq!(
            routes.len(),
            1,
            "no signal came along, and it isn't dropped"
        );
        assert_eq!(routes[0].target, "left-2.y");
        assert!(routes[0].time.is_some());
    }

    #[test]
    fn an_asset_already_in_the_store_is_reused() {
        let store = [asset("frame", b"same bytes")];
        let mut carried = asset("plate", b"same bytes");
        carried.file = "plate.png".to_string();
        let other = asset("other", b"other bytes");

        let ids = reused(&[carried, other], &store);
        assert_eq!(ids.get("plate").map(String::as_str), Some("frame"));
        assert!(!ids.contains_key("other"));

        // The item's image follows the store's id.
        let object: CanvasItem = serde_json::from_value(image("pic", "plate")).unwrap();
        let (item, _) = rebase(object, &[], &stage(), &ids, &HashMap::new());
        assert_eq!(item.content.asset(), Some("frame"));
    }

    /// A play button: its own image for paused, another for playing.
    fn play_button() -> serde_json::Value {
        json!({
            "id": "play",
            "action": "toggle_playback",
            "state": "player.playback",
            "cases": [{ "when": "playing", "asset": "b" }],
            "content": { "kind": "image", "asset": "a" },
        })
    }

    #[test]
    fn export_brings_the_assets_a_case_names() {
        let canvas = canvas(json!([
            group("pair", json!([play_button()])),
            image("loose", "c")
        ]));
        let out = lifted(&canvas, &[], &[], "pair");

        let ids: Vec<&str> = out.bundle.assets.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert_eq!(out.files[1].1, Path::new("/store/b.png"));

        // The item carries its state and cases as they were.
        let play = &out.bundle.item["content"]["items"][0];
        assert_eq!(play["state"], "player.playback");
        assert_eq!(play["cases"][0]["asset"], "b");
    }

    #[test]
    fn placing_rewrites_a_cases_asset_to_the_stores() {
        let object: CanvasItem = serde_json::from_value(play_button()).unwrap();
        let ids = HashMap::from([
            ("a".to_string(), "play-2".to_string()),
            ("b".to_string(), "pause".to_string()),
        ]);

        let (item, _) = rebase(object, &[], &stage(), &ids, &HashMap::new());

        assert_eq!(item.assets().collect::<Vec<_>>(), ["play-2", "pause"]);
        assert_eq!(item.state, "player.playback");
        assert_eq!(item.cases[0].when, "playing");
    }

    #[test]
    fn a_clashing_shader_name_gets_a_suffix() {
        let mut pool = vec![shader("Glow", "mine"), shader("Plasma", "shared")];

        let renamed = merge_shaders(
            &mut pool,
            vec![shader("Glow", "theirs"), shader("Plasma", "shared")],
        );
        assert_eq!(renamed.get("Glow").map(String::as_str), Some("Glow (2)"));
        assert!(!renamed.contains_key("Plasma"));
        let names: Vec<&str> = pool.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Glow", "Plasma", "Glow (2)"]);

        // The same code placed again finds its numbered copy.
        let again = merge_shaders(&mut pool, vec![shader("Glow", "theirs")]);
        assert_eq!(again.get("Glow").map(String::as_str), Some("Glow (2)"));
        assert_eq!(pool.len(), 3);

        // The item's pick follows the rename.
        let mut item =
            json!({ "id": "s", "content": { "kind": "shader", "shader": { "name": "Glow" } } });
        roxo::rename_shaders(&mut item, &renamed);
        assert_eq!(item["content"]["shader"]["name"], "Glow (2)");
    }

    #[test]
    fn placed_signals_take_fresh_ids_and_names() {
        let mut pool = vec![signal(1, "Bass"), signal(2, "")];
        let total = Signal {
            id: 9,
            name: "Phase".to_string(),
            source: Source::Aggregate { of: 1, rate: 1. },
            ..Signal::default()
        };

        let ids = merge_signals(&mut pool, &[signal(1, "Bass"), total]);

        assert_eq!(ids, HashMap::from([(1, 3), (9, 4)]));
        assert_eq!(pool[2].name, "Bass (2)");
        assert!(matches!(pool[3].source, Source::Aggregate { of: 3, .. }));
    }

    #[test]
    fn install_copies_under_a_deduped_name_and_refuses_what_fails_to_read() {
        let root = std::env::temp_dir().join(format!("rox-objects-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let dir = root.join("objects");

        let src = root.join("pair.roxo");
        let bundle = ObjectBundle {
            name: "Pair".to_string(),
            item: group("pair", json!([])),
            ..ObjectBundle::default()
        };
        roxo::write(&src, &bundle, &[]).unwrap();

        assert_eq!(install_in(&dir, &src).unwrap(), "Pair");
        assert_eq!(install_in(&dir, &src).unwrap(), "Pair (2)");
        let names: Vec<String> = all_in(&dir).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["Pair", "Pair (2)"]);

        std::fs::write(root.join("junk.roxo"), b"not a zip").unwrap();
        assert!(install_in(&dir, &root.join("junk.roxo")).is_err());
        assert_eq!(all_in(&dir).len(), 2);

        assert!(path_in(&dir, "../escape").is_err());
        assert!(path_in(&dir, ".hidden").is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_replace_keeps_the_name_and_a_failed_read_leaves_the_old_file() {
        let root = std::env::temp_dir().join(format!("rox-objects-replace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let dir = root.join("objects");

        let lamp = |name: &str, path: &Path| {
            let bundle = ObjectBundle {
                name: name.to_string(),
                item: group("lamp", json!([])),
                ..ObjectBundle::default()
            };
            roxo::write(path, &bundle, &[]).unwrap();
        };

        lamp("Catalog Lamp", &root.join("first.roxo"));
        assert_eq!(
            install_in(&dir, &root.join("first.roxo")).unwrap(),
            "Catalog Lamp"
        );
        let stored = dir.join("Catalog Lamp.roxo");

        // The author's new name doesn't move the file.
        lamp("Brighter Lamp", &root.join("second.roxo"));
        assert_eq!(
            replace(&root.join("second.roxo"), &stored).unwrap(),
            "Catalog Lamp"
        );
        assert_eq!(roxo::read_bundle(&stored).unwrap().name, "Brighter Lamp");
        assert_eq!(all_in(&dir).len(), 1);

        let before = std::fs::read(&stored).unwrap();
        std::fs::write(root.join("junk.roxo"), b"not a zip").unwrap();
        assert!(replace(&root.join("junk.roxo"), &stored).is_err());
        assert_eq!(std::fs::read(&stored).unwrap(), before);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

        let _ = std::fs::remove_dir_all(&root);
    }

    /// A card with its author's words filled in and nothing to review.
    fn quiet_card() -> PlaceCard {
        PlaceCard {
            name: "Badge".to_string(),
            title: "Badge".to_string(),
            byline: Some("By someone".into()),
            description: Some("A badge".into()),
            requires: Vec::new(),
            heavy: None,
            weight: Vec::new(),
            shaders: Vec::new(),
            previews: None,
        }
    }

    #[test]
    fn an_object_with_nothing_to_review_places_without_the_confirm() {
        assert!(!quiet_card().needs_review());
    }

    #[test]
    fn an_unapproved_shader_brings_the_confirm() {
        let card = PlaceCard {
            shaders: vec![PendingShader {
                label: "Glow".to_string(),
                source: "fn fs_user() {}".to_string(),
            }],
            ..quiet_card()
        };
        assert!(card.needs_review());
    }

    #[test]
    fn a_plugin_that_isnt_running_brings_the_confirm() {
        let card = PlaceCard {
            requires: vec!["Needs a plugin".into()],
            ..quiet_card()
        };
        assert!(card.needs_review());
    }

    fn target(id: &str, owner: &str) -> serde_json::Value {
        json!({
            "id": id,
            "content": { "kind": "target", "owner": owner, "width": 1280, "height": 720 },
        })
    }

    /// A group holding a render target and a plugin's panel in a grid.
    fn target_stage() -> CanvasState {
        let dock = json!({ "version": 1, "center": {
            "panel_name": "plugin-panel", "children": [],
            "info": { "panel": { "owner": "plugin:tones" } },
        } });
        canvas(json!([group(
            "show",
            json!([
                target("bars", "plugin:bars"),
                { "id": "grid", "content": { "kind": "grid", "dock": dock } },
            ])
        )]))
    }

    #[test]
    fn export_names_the_renderer_a_target_needs() {
        let out = lifted(&target_stage(), &[], &[], "show");
        assert_eq!(out.bundle.requires, ["bars", "tones"]);

        let mut renderers = BTreeSet::new();
        crate::canvas::target::named_renderers(&out.bundle.item, &mut renderers);
        assert_eq!(renderers.into_iter().collect::<Vec<_>>(), ["bars"]);
    }

    #[test]
    fn a_place_missing_its_renderer_needs_review() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let bundle = lifted(&target_stage(), &[], &[], "show").bundle;
        let mut renderers = BTreeSet::new();
        crate::canvas::target::named_renderers(&bundle.item, &mut renderers);

        // The plugin runs and the renderer isn't installed.
        let lines = workspaces::requires_lines(&bundle.requires, &renderers, &|_| true, &|_| false);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].contains("renderer") && lines[0].contains("bars"),
            "{}",
            lines[0]
        );
        assert!(!lines[0].contains("plugin"), "{}", lines[0]);

        let card = PlaceCard {
            requires: lines,
            ..quiet_card()
        };
        assert!(card.needs_review());

        // A renderer never has a plugin host, so it isn't asked whether one
        // runs. Ready, it's left out even where no plugin runs at all.
        let ready = workspaces::requires_lines(&bundle.requires, &renderers, &|_| false, &|_| true);
        assert_eq!(
            ready,
            [rox_i18n::t!(
                "workspace-requires-missing",
                count = 1u64,
                plugins = "tones"
            )]
        );
    }

    #[test]
    fn a_heavy_object_brings_the_confirm() {
        let card = PlaceCard {
            heavy: Some("Unpacks to 80 MB".into()),
            ..quiet_card()
        };
        assert!(card.needs_review());
    }

    #[test]
    fn a_weight_warning_brings_the_confirm() {
        let card = PlaceCard {
            weight: vec!["Grid items: 80".into()],
            ..quiet_card()
        };
        assert!(card.needs_review());
    }
}
