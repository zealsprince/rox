use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use gpui::{App, Context, SharedString};
use serde::{Deserialize, Serialize};

use rox_core::settings::assets as asset_store;
use rox_core::settings::backup;
use rox_core::settings::icons;
use rox_core::settings::panel_presets::{self, PresetEntry, PresetScope};
use rox_core::settings::roxw::{self, Drained};
use rox_core::settings::{
    self, Asset, FileEdit, LookState, NamedShader, Settings, WORKSPACE_VERSION, WorkspaceBundle,
    WorkspaceMeta,
};
use rox_design::assets;
use rox_design::palette::{self, Palette};
use rox_design::tokens;
use rox_package::preview::{self, Preview};
use rox_panel_api::panel::shader;
use rox_services::player::Player;

use crate::workspace_export::Details;

pub struct Entry {
    pub name: String,
    pub title: SharedString,
    pub path: Option<PathBuf>,
    pub builtin: bool,
    pub author: Option<String>,
    pub preview_dark: Option<SharedString>,
    pub preview_light: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    Saved(PathBuf),
    Shipped(String),
}

fn read_file(path: &Path) -> Option<WorkspaceBundle> {
    let mut bundle = match roxw::read_bundle(path) {
        Ok(bundle) => bundle,
        Err(e) => {
            log::debug!("workspace: skipping {}: {e}", path.display());
            return None;
        }
    };
    if bundle.name.trim().is_empty() {
        bundle.name = stem_of(path)?;
    }
    Some(bundle)
}

fn stem_of(path: &Path) -> Option<String> {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.trim().is_empty())
}

fn shipped_slug(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

pub fn display_title(name: &str) -> String {
    rox_i18n::try_translate(&format!("workspace-shipped-{}", shipped_slug(name)))
        .map(|t| t.to_string())
        .unwrap_or_else(|| name.to_string())
}

pub fn display_blurb(name: &str, own: &str) -> Option<SharedString> {
    if let Some(text) =
        rox_i18n::try_translate(&format!("workspace-shipped-{}-blurb", shipped_slug(name)))
    {
        return Some(text);
    }
    Some(own.trim())
        .filter(|d| !d.is_empty())
        .map(|d| SharedString::from(d.to_string()))
}

struct ShippedBundle {
    stem: String,
    bundle: WorkspaceBundle,
}

/// Parsed once per run. Debug builds read the embedded files from disk, so an edited shipped
/// workspace shows after a restart, the same moment `trust_shipped_shaders` picks it up.
fn shipped_bundles() -> &'static [ShippedBundle] {
    static PARSED: LazyLock<Vec<ShippedBundle>> = LazyLock::new(|| {
        assets::shipped_workspaces()
            .into_iter()
            .filter_map(|(stem, bytes)| {
                let mut bundle = serde_json::from_slice::<WorkspaceBundle>(&bytes).ok()?;
                for dropped in icons::keep_known(&mut bundle) {
                    log::warn!("shipped workspace {stem}: {dropped}");
                }
                (bundle.version <= WORKSPACE_VERSION).then_some(ShippedBundle { stem, bundle })
            })
            .collect()
    });

    &PARSED
}

fn shipped_bundle(name: &str) -> Option<(WorkspaceBundle, String)> {
    shipped_bundles().iter().find_map(|shipped| {
        let named = match shipped.bundle.name.trim() {
            "" => shipped.stem.as_str(),
            _ => shipped.bundle.name.as_str(),
        };
        if named != name {
            return None;
        }

        let mut bundle = shipped.bundle.clone();
        bundle.name = named.to_string();
        Some((bundle, shipped.stem.clone()))
    })
}

/// Built per call: the titles follow the live locale.
pub fn shipped() -> Vec<Entry> {
    let mut out: Vec<Entry> = shipped_bundles()
        .iter()
        .filter_map(|shipped| {
            let ShippedBundle { stem, bundle } = shipped;
            let preview_dark = assets::workspace_preview(stem, palette::Mode::Dark);
            let preview_light = assets::workspace_preview(stem, palette::Mode::Light);
            let author = Some(bundle.meta.author.clone()).filter(|a| !a.trim().is_empty());
            let name = match bundle.name.trim() {
                "" => stem.clone(),
                named => named.to_string(),
            };
            (!name.trim().is_empty()).then_some(Entry {
                title: display_title(&name).into(),
                name,
                path: None,
                builtin: true,
                preview_dark,
                preview_light,
                author,
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn saved_in(dir: &Path) -> Vec<Entry> {
    let Ok(dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Entry> = dir
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| is_archive(path))
        .filter_map(|path| {
            let name = stem_of(&path)?;
            Some(Entry {
                title: rox_package::text::plain(&name, rox_package::text::TITLE_MAX, false).into(),
                name,
                path: Some(path),
                builtin: false,
                preview_dark: None,
                preview_light: None,
                author: None,
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn saved_authors() -> BTreeMap<String, String> {
    saved_authors_in(&settings::workspaces_dir())
}

fn saved_authors_in(dir: &Path) -> BTreeMap<String, String> {
    saved_in(dir)
        .into_iter()
        .filter_map(|entry| {
            let bundle = read_file(entry.path.as_ref()?)?;
            let author = bundle.meta.author.trim();
            (!author.is_empty()).then(|| (entry.name, author.to_string()))
        })
        .collect()
}

pub fn presets_elsewhere(kind: &str) -> Vec<PresetEntry> {
    let live = Settings::load().look.bundle.name;
    presets_elsewhere_in(&settings::workspaces_dir(), &live, kind)
}

fn presets_elsewhere_in(dir: &Path, live: &str, kind: &str) -> Vec<PresetEntry> {
    saved_in(dir)
        .into_iter()
        .filter(|entry| entry.name != live)
        .filter_map(|entry| Some((read_file(entry.path.as_ref()?)?, entry.name)))
        .flat_map(|(bundle, name)| {
            bundle
                .panel_presets
                .iter()
                .filter(|preset| preset.panel_name() == Some(kind))
                .map(|preset| PresetEntry {
                    scope: PresetScope::Other(name.clone()),
                    preset: panel_presets::detach(preset, &bundle.shaders),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn snapshot(name: &str, s: &Settings) -> WorkspaceBundle {
    snapshot_in(&settings::workspaces_dir(), name, s)
}

fn snapshot_in(dir: &Path, name: &str, s: &Settings) -> WorkspaceBundle {
    let mut bundle = WorkspaceBundle::from_settings(name.to_string(), s);
    if let Some(prior) = read_file(&file_of_in(dir, name)) {
        bundle.meta.carry_forward(&prior.meta);
    }
    bundle
}

/// Installing rox is the agreement to run the shipped shaders.
pub fn trust_shipped_shaders() {
    let prints = shipped_bundles()
        .iter()
        .flat_map(|shipped| bundle_fingerprints(&shipped.bundle));
    settings::trust_shipped(prints);
}

fn bundle_fingerprints(bundle: &WorkspaceBundle) -> Vec<String> {
    bundle
        .shaders
        .iter()
        .map(|shader| shader.source.clone())
        .chain(bundle.post_shader.iter().map(|post| post.source.clone()))
        .chain(
            bundle
                .backdrop_shader
                .iter()
                .map(|post| post.source.clone()),
        )
        .chain(
            bundle
                .layouts
                .iter()
                .flat_map(|layout| settings::dump_shader_sources(&layout.dump)),
        )
        .filter(|source| !source.trim().is_empty())
        .map(|source| shader::fingerprint(&source))
        .collect()
}

pub struct PendingShader {
    pub label: String,
    pub source: String,
}

pub fn unapproved_shaders(bundle: &WorkspaceBundle) -> Vec<PendingShader> {
    let named = bundle
        .shaders
        .iter()
        .map(|shader| (Some(shader.name.clone()), shader.source.clone()));
    let screen = bundle
        .post_shader
        .iter()
        .filter(|post| {
            post.name
                .as_deref()
                .is_none_or(|name| !bundle.shaders.iter().any(|shader| shader.name == name))
        })
        .map(|post| (None, post.source.clone()));
    let backdrop = bundle
        .backdrop_shader
        .iter()
        .filter(|post| {
            post.name
                .as_deref()
                .is_none_or(|name| !bundle.shaders.iter().any(|shader| shader.name == name))
        })
        .map(|post| (None, post.source.clone()));
    let dumps = bundle_dumps(bundle)
        .flat_map(settings::dump_shader_sources)
        .map(|source| (None, source));

    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (name, source) in named.chain(screen).chain(backdrop).chain(dumps) {
        if shader::approved(&source) {
            continue;
        }
        let print = shader::fingerprint(&source);
        if !seen.insert(print.clone()) {
            continue;
        }
        let label = name
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| print[..8].to_string());
        out.push(PendingShader { label, source });
    }
    out
}

fn screen_shader_line(bundle: &WorkspaceBundle) -> Option<SharedString> {
    let post = bundle.post_shader.as_ref().filter(|post| post.enabled)?;

    if let Some(name) = post.name.as_deref() {
        return bundle
            .shaders
            .iter()
            .any(|entry| entry.name == name)
            .then(|| rox_i18n::t!("workspace-apply-screen-shader-named", name = name));
    }
    (!post.source.trim().is_empty()).then(|| rox_i18n::t!("workspace-apply-screen-shader-plain"))
}

pub fn wears_shaders(bundle: &WorkspaceBundle) -> bool {
    screen_shader_line(bundle).is_some()
        || backdrop_shader_runs(bundle)
        || bundle_dumps(bundle).any(settings::dump_wears_shader)
}

fn backdrop_shader_runs(bundle: &WorkspaceBundle) -> bool {
    let Some(config) = bundle.backdrop_shader.as_ref().filter(|c| c.enabled) else {
        return false;
    };
    match config.name.as_deref() {
        Some(name) => bundle.shaders.iter().any(|entry| entry.name == name),
        None => !config.source.trim().is_empty(),
    }
}

fn bundle_dumps(bundle: &WorkspaceBundle) -> impl Iterator<Item = &serde_json::Value> {
    bundle
        .layouts
        .iter()
        .map(|layout| &layout.dump)
        .chain(bundle.panel_presets.iter().map(|preset| &preset.panel))
}

pub fn without_shaders(bundle: &WorkspaceBundle) -> WorkspaceBundle {
    let mut bare = bundle.clone();
    if let Some(post) = bare.post_shader.as_mut() {
        post.enabled = false;
    }
    if let Some(backdrop) = bare.backdrop_shader.as_mut() {
        backdrop.enabled = false;
    }
    for layout in &mut bare.layouts {
        settings::strip_dump_shaders(&mut layout.dump);
    }
    for preset in &mut bare.panel_presets {
        settings::strip_dump_shaders(&mut preset.panel);
    }
    bare
}

pub struct ApplyCard {
    pub name: String,
    pub byline: Option<SharedString>,
    pub description: Option<SharedString>,
    pub shaders: Vec<PendingShader>,
    pub screen_shader: Option<SharedString>,
    pub wears_shaders: bool,
    pub requires: Vec<SharedString>,
    pub needs: Vec<crate::needs::Need>,
    pub heavy: Option<SharedString>,
    pub weight: Vec<SharedString>,
    pub previews: Option<crate::previews::Set>,
    pub icons: Vec<IconPair>,
}

/// A built-in icon and the path drawing what the workspace puts in its place.
#[derive(Clone)]
pub struct IconPair {
    pub name: SharedString,
    pub replacement: SharedString,
}

/// Read from the saved archive, or the app for a shipped look, and held to the icon rules again,
/// since the card draws them before anything is applied.
fn icon_pairs(archive: &Path, bundle: &WorkspaceBundle) -> Vec<IconPair> {
    if bundle.icons.is_empty() {
        return Vec::new();
    }

    let shipped = match archive.is_file() {
        true => None,
        false => shipped_bundle(&bundle.name).map(|(_, stem)| stem),
    };
    let read = |asset: &Asset| match &shipped {
        Some(stem) => shipped_asset(stem, asset).map(Cow::into_owned),
        None => read_archived(archive, asset),
    };

    bundle
        .icons
        .iter()
        .filter_map(|(name, id)| {
            let asset = bundle.assets.iter().find(|asset| asset.id == *id)?;
            let bytes = read(asset).ok()?;
            icons::check(name, asset, &bytes).ok()?;

            Some(IconPair {
                name: name.clone().into(),
                replacement: assets::icon_preview(&asset.sha256, &bytes),
            })
        })
        .collect()
}

fn heavy_line(bundle: &WorkspaceBundle) -> Option<SharedString> {
    let unpacked: u64 = bundle.assets.iter().map(|asset| asset.bytes).sum();
    if unpacked <= roxw::WARN_BYTES {
        return None;
    }

    let mb = unpacked as f64 / 1_000_000.0;
    Some(rox_i18n::t!(
        "settings-workspace-heavy",
        size = format!("{mb:.0}")
    ))
}

/// One installed from an add-ons listing names a missing package from that listing first.
fn needs_of(file: &Path, bundle: &WorkspaceBundle) -> Vec<crate::needs::Need> {
    let from = crate::addons::installed_from(file);

    crate::needs::needs(&required(bundle), from.as_deref())
}

/// Read from the layouts again, so a saved list naming no kind can't hide what the look uses.
pub(crate) fn required(bundle: &WorkspaceBundle) -> Vec<String> {
    let mut requires = bundle.required_plugins();
    for name in &bundle.requires {
        if rox_plugins::kind::parse_name(name).is_some() && !requires.contains(name) {
            requires.push(name.clone());
        }
    }

    requires
}

impl ApplyCard {
    pub fn for_name(name: &str) -> ApplyCard {
        match resolve(name) {
            Some(bundle) => ApplyCard::of(&bundle),
            None => ApplyCard {
                name: name.to_string(),
                byline: None,
                description: None,
                shaders: Vec::new(),
                screen_shader: None,
                wears_shaders: false,
                requires: Vec::new(),
                needs: Vec::new(),
                heavy: None,
                weight: Vec::new(),
                previews: None,
                icons: Vec::new(),
            },
        }
    }

    pub fn of(bundle: &WorkspaceBundle) -> ApplyCard {
        ApplyCard::of_in(&settings::workspaces_dir(), bundle)
    }

    /// The saved workspaces folder comes in, so the tests never read the real one.
    pub fn of_in(dir: &Path, bundle: &WorkspaceBundle) -> ApplyCard {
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
        let file = file_of_in(dir, &bundle.name);
        let needs = needs_of(&file, bundle);

        ApplyCard {
            name: bundle.name.clone(),
            byline: (!byline.is_empty()).then(|| byline.join(", ").into()),
            description: display_blurb(&bundle.name, &meta.description),
            shaders: unapproved_shaders(bundle),
            screen_shader: screen_shader_line(bundle),
            wears_shaders: wears_shaders(bundle),
            requires: needs.iter().map(|need| need.words.clone()).collect(),
            needs,
            heavy: heavy_line(bundle),
            weight: crate::canvas::cost::warnings(&crate::canvas::cost::heaviest(bundle)),
            previews: crate::previews::Set::of_workspace(dir, &bundle.name),
            icons: icon_pairs(&file, bundle),
        }
    }

    pub fn shader_line(&self) -> Option<SharedString> {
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

    pub fn splits_apply(&self) -> bool {
        self.wears_shaders || !self.shaders.is_empty()
    }

    /// Writes an approval: only ever called from the dialog's Approve button.
    pub fn approve_shaders(&self) {
        for shader in &self.shaders {
            shader::approve(&shader.source);
        }
    }
}

/// The file must still hash the same as the entry: never aim a reload at text nobody approved.
pub(crate) fn relink_ejected(workspace: &str, pool: &mut [NamedShader]) -> bool {
    relink_ejected_in(&settings::shaders_dir(), workspace, pool)
}

fn relink_ejected_in(root: &Path, workspace: &str, pool: &mut [NamedShader]) -> bool {
    let mut linked = false;
    for entry in pool.iter_mut().filter(|entry| entry.path.is_none()) {
        let path = settings::shader_eject_path_in(root, workspace, &entry.name);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if shader::fingerprint(&text) != shader::fingerprint(&entry.source) {
            continue;
        }
        entry.path = Some(path);
        linked = true;
    }
    linked
}

pub fn all() -> Vec<Entry> {
    all_in(&settings::workspaces_dir())
}

fn all_in(dir: &Path) -> Vec<Entry> {
    let mut list = shipped();
    list.extend(saved_in(dir));
    list
}

pub fn path_for(name: &str) -> PathBuf {
    settings::workspaces_dir().join(file_name(name))
}

fn file_name(name: &str) -> String {
    format!(
        "{}.{}",
        settings::safe_file_stem(name, "workspace"),
        roxw::EXT
    )
}

fn is_archive(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(roxw::EXT))
}

pub fn store(bundle: &WorkspaceBundle) -> bool {
    store_in(
        &settings::workspaces_dir(),
        bundle,
        Some(&asset_store::dir()),
    )
}

fn store_in(dir: &Path, bundle: &WorkspaceBundle, assets_from: Option<&Path>) -> bool {
    let path = dir.join(file_name(&bundle.name));
    let files = Files {
        dir: assets_from,
        archives: vec![path.clone(), file_of_in(dir, &bundle.name)],
        ..Files::default()
    };

    match pack_in(&path, bundle, files) {
        Ok(()) => true,
        Err(e) => {
            log::warn!("workspace: saving {:?}: {e}", bundle.name);
            false
        }
    }
}

/// Saves the running look as `name` and takes a picture of the front window for its tile. The
/// archive is written first, so the workspace is saved whether or not a picture can be taken.
pub(crate) fn save_live(name: &str, cx: &mut App) -> bool {
    let stored = store(&snapshot(name, &Settings::load()));
    if stored && crate::previews::can_capture() {
        picture_saved(name.to_string(), cx);
    }

    stored
}

fn picture_saved(name: String, cx: &mut App) {
    let taking = crate::previews::capture_look(false, cx);

    cx.spawn(async move |cx| {
        let pictures = match taking.await {
            Ok(pictures) => pictures,
            Err(e) => {
                log::info!("workspace {name:?}: saved without a picture: {e}");
                return;
            }
        };

        let dir = settings::workspaces_dir();
        let packing = cx.background_executor().spawn({
            let name = name.clone();
            async move { picture_in(&dir, &name, pictures) }
        });
        if let Err(e) = packing.await {
            log::warn!("workspace {name:?}: keeping its picture: {e}");
        }
    })
    .detach();
}

/// Replaces the pictures a saved workspace carries: the ones it had show the look before the
/// save.
fn picture_in(dir: &Path, name: &str, pictures: Vec<(Preview, Vec<u8>)>) -> Result<(), String> {
    if pictures.is_empty() {
        return Ok(());
    }

    let archive = file_of_in(dir, name);
    let mut bundle =
        read_file(&archive).ok_or_else(|| format!("{} can't be read", archive.display()))?;
    bundle.meta.previews = pictures.iter().map(|(held, _)| held.clone()).collect();

    pack_in(
        &archive,
        &bundle,
        Files {
            archives: vec![archive.clone()],
            previews: pictures,
            ..Files::default()
        },
    )
}

#[derive(Default)]
struct Files<'a> {
    drained: Drained,
    dir: Option<&'a Path>,
    archives: Vec<PathBuf>,
    previews: Vec<(Preview, Vec<u8>)>,
}

fn pack_in(path: &Path, bundle: &WorkspaceBundle, mut files: Files) -> Result<(), String> {
    let mut bundle = bundle.clone();
    files.drained.extend(roxw::upgrade(&mut bundle));

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    note_own_write(path);

    let pictures = suffixed(path, ".previews");
    let _ = std::fs::remove_dir_all(&pictures);
    let staged = stage_previews(&pictures, &mut bundle, &files);
    let previews_from = staged.then_some(pictures.as_path());

    let direct = files.drained.is_empty()
        && bundle
            .assets
            .iter()
            .all(|asset| files.dir.is_some_and(|from| holds(from, asset)));
    let result = match direct {
        true => roxw::write_with(path, &bundle, files.dir.unwrap_or(path), previews_from),
        false => {
            let staging = suffixed(path, ".files");
            let result = gather(&staging, &bundle, &files)
                .and_then(|()| roxw::write_with(path, &bundle, &staging, previews_from));
            let _ = std::fs::remove_dir_all(&staging);
            result
        }
    };
    let _ = std::fs::remove_dir_all(&pictures);

    result
}

fn stage_previews(staging: &Path, bundle: &mut WorkspaceBundle, files: &Files) -> bool {
    let declared = preview::usable(&bundle.meta.previews);
    if declared.is_empty() {
        bundle.meta.previews.clear();
        return false;
    }

    let folder = staging.join(preview::DIR.trim_end_matches('/'));
    if let Err(e) = rox_package::fresh::dir(staging).and_then(|()| std::fs::create_dir(&folder)) {
        log::warn!("workspace: staging previews: {e}");
        bundle.meta.previews.clear();
        return false;
    }

    let mut kept = Vec::new();
    for picture in declared {
        let taken = files
            .previews
            .iter()
            .find(|(held, _)| held.file == picture.file)
            .map(|(_, bytes)| preview::check(&picture.file, bytes).map(|_| bytes.clone()));
        let bytes = taken.unwrap_or_else(|| {
            files
                .archives
                .iter()
                .find_map(|archive| roxw::read_preview(archive, &picture).ok())
                .ok_or_else(|| format!("{} isn't in the file it came from", picture.file))
        });

        let written = bytes.and_then(|bytes| {
            std::fs::write(staging.join(&picture.file), bytes).map_err(|e| e.to_string())
        });
        match written {
            Ok(()) => kept.push(picture),
            Err(e) => log::warn!("workspace {:?}: leaving a preview out: {e}", bundle.name),
        }
    }

    bundle.meta.previews = kept;
    !bundle.meta.previews.is_empty()
}

fn gather(staging: &Path, bundle: &WorkspaceBundle, files: &Files) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", staging.display());
    rox_package::fresh::dir(staging).map_err(fail)?;

    for asset in &bundle.assets {
        // The table can come from an imported file, so its names are checked before joining a path.
        if !asset_store::flat_name(&asset.file) {
            return Err(format!("{} isn't a plain file name", asset.file));
        }
        let to = staging.join(&asset.file);

        if let Some((_, bytes)) = files
            .drained
            .iter()
            .find(|(held, _)| held.sha256 == asset.sha256)
        {
            std::fs::write(&to, bytes).map_err(fail)?;
            continue;
        }

        if let Some(from) = files.dir.filter(|from| holds(from, asset)) {
            std::fs::copy(from.join(&asset.file), &to).map_err(fail)?;
            continue;
        }

        let Some(bytes) = files
            .archives
            .iter()
            .find_map(|archive| from_archive(archive, asset))
        else {
            return Err(format!(
                "{} isn't in the asset folder or a saved workspace",
                asset.file
            ));
        };
        std::fs::write(&to, bytes).map_err(fail)?;
    }

    Ok(())
}

fn holds(dir: &Path, asset: &Asset) -> bool {
    asset_store::flat_name(&asset.file)
        && asset_store::sha256_file(&dir.join(&asset.file))
            .is_ok_and(|(bytes, sha256)| bytes == asset.bytes && sha256 == asset.sha256)
}

/// Through a one-entry table, so the read is held to this entry's stated size and hash.
fn read_archived(archive: &Path, asset: &Asset) -> Result<Vec<u8>, String> {
    let table = WorkspaceBundle {
        assets: vec![asset.clone()],
        ..WorkspaceBundle::default()
    };

    roxw::read_asset(archive, &table, &asset.id)
}

fn from_archive(archive: &Path, asset: &Asset) -> Option<Vec<u8>> {
    let saved = roxw::read_bundle(archive).ok()?;
    let held = saved
        .assets
        .iter()
        .find(|held| held.sha256 == asset.sha256)?;

    roxw::read_asset(archive, &saved, &held.id).ok()
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

const OWN_WRITE_WINDOW: std::time::Duration = std::time::Duration::from_secs(3);

static OWN_WRITES: std::sync::Mutex<Vec<(PathBuf, std::time::Instant)>> =
    std::sync::Mutex::new(Vec::new());

fn note_own_write(path: &Path) {
    let mut writes = OWN_WRITES.lock().unwrap();
    writes.retain(|(_, at)| at.elapsed() < OWN_WRITE_WINDOW);
    writes.push((path.to_path_buf(), std::time::Instant::now()));
}

fn was_own_write(path: &Path) -> bool {
    OWN_WRITES
        .lock()
        .unwrap()
        .iter()
        .any(|(p, at)| p == path && at.elapsed() < OWN_WRITE_WINDOW)
}

pub fn remove(name: &str) -> PathBuf {
    remove_in(&settings::workspaces_dir(), name)
}

fn remove_in(dir: &Path, name: &str) -> PathBuf {
    let path = file_of_in(dir, name);
    if let Err(e) = std::fs::remove_file(&path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("workspace: deleting {}: {e}", path.display());
    }

    path
}

pub(crate) fn swap_in_files(bundle: &WorkspaceBundle, origin: &Origin) -> Result<(), String> {
    let staged = suffixed(&asset_store::dir(), ".incoming");
    swap_in_files_with(&staged, bundle, origin, asset_store::swap_in)
}

fn swap_in_files_with(
    staged: &Path,
    bundle: &WorkspaceBundle,
    origin: &Origin,
    swap: impl FnOnce(&Path, Vec<Asset>) -> Result<(), String>,
) -> Result<(), String> {
    let result =
        stage_in(staged, bundle, origin).and_then(|()| swap(staged, bundle.assets.clone()));
    if result.is_err() {
        let _ = std::fs::remove_dir_all(staged);
    }

    result
}

fn stage_in(staged: &Path, bundle: &WorkspaceBundle, origin: &Origin) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(staged);

    match origin {
        Origin::Saved(archive) => roxw::extract_assets(archive, bundle, staged),
        Origin::Shipped(stem) => {
            let fail = |e: std::io::Error| format!("{}: {e}", staged.display());
            rox_package::fresh::dir(staged).map_err(fail)?;

            for asset in &bundle.assets {
                let bytes = shipped_asset(stem, asset)?;
                std::fs::write(staged.join(&asset.file), bytes).map_err(fail)?;
            }

            Ok(())
        }
    }
}

fn shipped_asset(stem: &str, asset: &Asset) -> Result<Cow<'static, [u8]>, String> {
    if !asset_store::flat_name(&asset.file) {
        return Err(format!("{} isn't a plain file name", asset.file));
    }

    let bytes = assets::shipped_workspace_asset(stem, &asset.file)
        .ok_or_else(|| format!("{stem} ships no {}", asset.file))?;
    if bytes.len() as u64 != asset.bytes || asset_store::sha256_hex(&bytes) != asset.sha256 {
        return Err(format!("{} doesn't match its hash", asset.file));
    }

    Ok(bytes)
}

/// Writes a saved or shipped workspace, under `details` when they're given.
pub(crate) fn export_to(
    name: &str,
    origin: &Origin,
    to: &Path,
    details: Option<&Details>,
    pictures: Vec<(Preview, Vec<u8>)>,
) -> Result<u64, String> {
    let fail = |e: std::io::Error| format!("{}: {e}", to.display());

    if !pictures.is_empty() || details.is_some() {
        let mut bundle = match origin {
            Origin::Saved(archive) => read_file(archive),
            Origin::Shipped(_) => shipped_bundle(name).map(|(bundle, _)| bundle),
        }
        .ok_or_else(|| format!("{name} isn't a workspace"))?;
        bundle.scrub_places();
        if let Some(details) = details {
            describe(&mut bundle, details);
        }
        if !pictures.is_empty() {
            bundle.meta.previews = pictures.iter().map(|(held, _)| held.clone()).collect();
        }

        let staging = suffixed(to, ".assets");
        let result = match origin {
            Origin::Saved(archive) => pack_in(
                to,
                &bundle,
                Files {
                    archives: vec![archive.clone()],
                    previews: pictures,
                    ..Files::default()
                },
            ),
            Origin::Shipped(_) => stage_in(&staging, &bundle, origin).and_then(|()| {
                pack_in(
                    to,
                    &bundle,
                    Files {
                        dir: Some(&staging),
                        previews: pictures,
                        ..Files::default()
                    },
                )
            }),
        };
        let _ = std::fs::remove_dir_all(&staging);
        result?;

        return std::fs::metadata(to).map(|meta| meta.len()).map_err(fail);
    }

    match origin {
        Origin::Saved(archive) => {
            // A copy onto itself truncates the source before reading it.
            let same = std::fs::canonicalize(archive)
                .ok()
                .zip(std::fs::canonicalize(to).ok())
                .is_some_and(|(from, to)| from == to);
            if !same {
                copy_out(archive, to)?;
            }
        }
        Origin::Shipped(_) => {
            let (mut bundle, _) =
                shipped_bundle(name).ok_or_else(|| format!("{name} isn't shipped"))?;
            bundle.scrub_places();
            let staging = suffixed(to, ".files");
            let result = stage_in(&staging, &bundle, origin)
                .and_then(|()| roxw::write(to, &bundle, &staging));
            let _ = std::fs::remove_dir_all(&staging);
            result?;
        }
    }

    std::fs::metadata(to).map(|meta| meta.len()).map_err(fail)
}

/// Writes the running look as `snapshot` read it, leaving the saved copy alone.
pub(crate) fn export_running(
    bundle: WorkspaceBundle,
    to: &Path,
    details: &Details,
    pictures: Vec<(Preview, Vec<u8>)>,
) -> Result<u64, String> {
    export_running_in(
        &settings::workspaces_dir(),
        &asset_store::dir(),
        bundle,
        to,
        details,
        pictures,
    )
}

fn describe(bundle: &mut WorkspaceBundle, details: &Details) {
    if details.forked {
        bundle.meta = bundle.meta.forked(&bundle.name);
        bundle.meta.stamp(&settings::local_today());
    }

    bundle.name.clone_from(&details.name);
    bundle.meta.describe(&details.meta);
}

fn save_details_in(dir: &Path, assets_from: &Path, name: &str, meta: &WorkspaceMeta) -> bool {
    let Some((mut bundle, Origin::Saved(_))) = resolve_in(dir, name) else {
        return false;
    };

    let mut described = bundle.meta.clone();
    described.describe(meta);
    if described == bundle.meta {
        return true;
    }

    bundle.meta = described;
    bundle.name = name.to_string();
    store_in(dir, &bundle, Some(assets_from))
}

/// Puts a workspace's details on its saved copy and on the look in use, which would otherwise
/// write its older ones back on the next save. A shipped one has no copy to change.
pub(crate) fn save_details(name: &str, meta: &WorkspaceMeta) -> bool {
    if !save_details_in(&settings::workspaces_dir(), &asset_store::dir(), name, meta) {
        return false;
    }

    if Settings::load().look.bundle.name == name {
        let meta = meta.clone();
        Settings::update(move |s| s.look.bundle.meta.describe(&meta));
    }
    true
}

/// Remembers the name the user puts on their workspaces, for the next one to start with.
pub(crate) fn sign_as(author: String) {
    if Settings::load().workspace_author != author {
        Settings::update(move |s| s.workspace_author = author);
    }
}

fn export_running_in(
    dir: &Path,
    assets_from: &Path,
    mut bundle: WorkspaceBundle,
    to: &Path,
    details: &Details,
    pictures: Vec<(Preview, Vec<u8>)>,
) -> Result<u64, String> {
    bundle.scrub_places();
    let saved = file_of_in(dir, &bundle.name);
    describe(&mut bundle, details);
    if !pictures.is_empty() {
        bundle.meta.previews = pictures.iter().map(|(held, _)| held.clone()).collect();
    }

    let files = Files {
        dir: Some(assets_from),
        archives: vec![saved],
        previews: pictures,
        ..Files::default()
    };
    pack_in(to, &bundle, files)?;

    std::fs::metadata(to)
        .map(|meta| meta.len())
        .map_err(|e| format!("{}: {e}", to.display()))
}

/// A saved workspace goes out as it is unless it holds places a source browser remembers,
/// which it's packed again without.
fn copy_out(archive: &Path, to: &Path) -> Result<(), String> {
    let mut bundle =
        read_file(archive).ok_or_else(|| format!("{} can't be read", archive.display()))?;
    if !bundle.scrub_places() {
        return std::fs::copy(archive, to)
            .map(|_| ())
            .map_err(|e| format!("{}: {e}", to.display()));
    }

    let files = Files {
        archives: vec![archive.to_path_buf()],
        ..Files::default()
    };
    pack_in(to, &bundle, files)
}

pub fn apply_look(bundle: &WorkspaceBundle, cx: &mut App) {
    let persist = bundle.clone();
    Settings::update(move |s| persist.apply_to(s));
    show_look(bundle, None, cx);
}

/// Shows `bundle`, or only what sets it apart from `was`: a value a hand edit left alone may be a
/// slider ahead of its save, which the file would pull back.
fn show_look(bundle: &WorkspaceBundle, was: Option<&WorkspaceBundle>, cx: &mut App) {
    let a = &bundle.appearance;
    let old = was.map(|was| &was.appearance);

    // Before the app font is set: gpui remembers a family it couldn't find for the session.
    crate::workspace_fonts::register(cx);
    crate::workspace_icons::show(&bundle.icons, cx);

    let dark = part_moved(was, bundle, |b| &b.palette_dark);
    let light = part_moved(was, bundle, |b| &b.palette_light);
    if dark || light {
        let or_running = |moved: bool, saved: Palette, mode: palette::Mode| {
            if moved {
                saved
            } else {
                palette::theme_palette(mode)
            }
        };
        palette::set_palettes(
            or_running(
                dark,
                Palette::from_map(&bundle.palette_dark),
                palette::Mode::Dark,
            ),
            or_running(
                light,
                Palette::from_map_over(Palette::light(), &bundle.palette_light),
                palette::Mode::Light,
            ),
            cx,
        );
    }

    let surface = part_moved(old, a, |a| &a.surface_opacity);
    let backdrop = part_moved(old, a, |a| &a.backdrop_strength);
    if surface || backdrop {
        palette::set_scalars(
            if surface {
                a.surface_opacity
            } else {
                palette::app_surface_opacity()
            },
            if backdrop {
                a.backdrop_strength
            } else {
                palette::app_backdrop_strength()
            },
            cx,
        );
    }

    if let Some(frame) = part_laid(old, a, |a| &a.frame, settings::app_frame) {
        settings::set_app_frame(frame, cx);
    }
    if let Some(slider) = part_laid(old, a, |a| &a.slider, tokens::app_slider_look) {
        tokens::set_slider_look(slider, cx);
    }
    let milkdrop = || settings::backdrop_visual().look();
    if let Some(look) = part_laid(old, a, |a| &a.milkdrop, milkdrop) {
        settings::set_backdrop_visual_look(&look);
    }
    match old {
        Some(old) => settings::declared::reseed_look(old, a, cx),
        None => settings::declared::seed_look(a, cx),
    }

    // Switches and picks, each saved as it's made.
    palette::set_backdrop_all_windows(a.backdrop_all_windows, cx);
    palette::set_keep_theme(a.keep_theme, cx);
    palette::set_theme_ease(a.theme_ease);
    settings::set_app_font(a.app_font.clone(), cx);
    settings::set_display_font(a.display_font.clone(), cx);
    settings::set_menubar_buttons(a.menubar_buttons, cx);
    settings::set_bare_child_windows(a.bare_child_windows);
    settings::set_child_titlebar(a.child_titlebar);
    crate::backdrop_visual::wake(cx);
    crate::workspace::apply_decorations(cx);
    crate::workspace::apply_resize_border(cx);
    crate::workspace::apply_window_background(cx);
    crate::workspace::apply_ui_scale(cx);
}

/// What to show of a part made of several values: the running one with only the edit's changes
/// laid on it, or None when the edit left the part alone.
fn part_laid<S, T: Clone + serde::Serialize + serde::de::DeserializeOwned>(
    was: Option<&S>,
    now: &S,
    part: fn(&S) -> &T,
    running: impl FnOnce() -> T,
) -> Option<T> {
    let Some(was) = was else {
        return Some(part(now).clone());
    };
    if !part_moved(Some(was), now, part) {
        return None;
    }

    let mut laid = running();
    settings::lay_changes(&mut laid, part(was), part(now));
    Some(laid)
}

/// True when the two hold different values there, or there's nothing to compare with.
pub(crate) fn part_moved<S, T: serde::Serialize>(
    was: Option<&S>,
    now: &S,
    part: fn(&S) -> &T,
) -> bool {
    was.is_none_or(|was| {
        serde_json::to_value(part(was)).ok() != serde_json::to_value(part(now)).ok()
    })
}

fn file_of_in(dir: &Path, name: &str) -> PathBuf {
    saved_in(dir)
        .into_iter()
        .find(|entry| entry.name == name)
        .and_then(|entry| entry.path)
        .unwrap_or_else(|| dir.join(file_name(name)))
}

pub fn resolve(name: &str) -> Option<WorkspaceBundle> {
    resolve_with_origin(name).map(|(bundle, _)| bundle)
}

pub fn resolve_with_origin(name: &str) -> Option<(WorkspaceBundle, Origin)> {
    resolve_in(&settings::workspaces_dir(), name)
}

pub(crate) fn resolve_in(dir: &Path, name: &str) -> Option<(WorkspaceBundle, Origin)> {
    let path = file_of_in(dir, name);
    if let Some(bundle) = read_file(&path) {
        return Some((bundle, Origin::Saved(path)));
    }

    shipped_bundle(name).map(|(bundle, stem)| (bundle, Origin::Shipped(stem)))
}

pub(crate) fn unique_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base} ({n})"))
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| base.to_string())
}

pub fn import_file(path: &Path) -> Result<WorkspaceBundle, String> {
    import_file_in(&settings::workspaces_dir(), path)
}

pub(crate) fn import_file_in(dir: &Path, path: &Path) -> Result<WorkspaceBundle, String> {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    let (mut bundle, files) = match ext.as_deref() {
        Some(roxw::EXT) => (
            roxw::read_bundle(path)?,
            Files {
                archives: vec![path.to_path_buf()],
                ..Files::default()
            },
        ),
        Some("json") => {
            let (bundle, drained) = roxw::read_v1(path)?;
            (
                bundle,
                Files {
                    drained,
                    ..Files::default()
                },
            )
        }
        _ => return Err(format!("{} isn't a workspace file", path.display())),
    };

    let read = |asset: &Asset| match files.drained.iter().find(|(held, _)| held == asset) {
        Some((_, bytes)) => Ok(bytes.clone()),
        None => read_archived(path, asset),
    };
    for dropped in icons::keep_checked(&mut bundle, read) {
        log::warn!("workspace import {}: {dropped}", path.display());
    }
    // A send key names this computer's send settings: one from elsewhere could start sending.
    bundle.scrub_send_keys();

    if bundle.name.trim().is_empty() {
        // The file's own name came from outside too.
        bundle.name = stem_of(path)
            .map(|stem| rox_package::text::plain(&stem, rox_package::text::TITLE_MAX, false))
            .filter(|stem| !stem.is_empty())
            .unwrap_or_else(|| "imported".to_string());
    }

    let taken: Vec<String> = shipped()
        .into_iter()
        .chain(saved_in(dir))
        .map(|entry| entry.name)
        .collect();
    bundle.name = unique_name(&bundle.name, |candidate| {
        taken.iter().any(|name| name == candidate) || dir.join(file_name(candidate)).exists()
    });

    pack_in(&dir.join(file_name(&bundle.name)), &bundle, files)?;

    Ok(bundle)
}

pub(crate) fn replace_file(path: &Path, into: &Path) -> Result<WorkspaceBundle, String> {
    let mut bundle = roxw::read_bundle(path)?;
    bundle.name = kept_name(into)?;
    bundle.scrub_send_keys();

    let files = Files {
        archives: vec![path.to_path_buf()],
        ..Files::default()
    };
    pack_in(into, &bundle, files)?;

    Ok(bundle)
}

fn kept_name(into: &Path) -> Result<String, String> {
    let stem = stem_of(into).ok_or_else(|| format!("{} has no name", into.display()))?;
    let file = into
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());

    let inside = roxw::read_bundle(into)
        .ok()
        .map(|saved| saved.name)
        .filter(|name| !name.trim().is_empty() && file.as_deref() == Some(&file_name(name)));

    Ok(inside.unwrap_or(stem))
}

const PREVIOUS_FILE: &str = "previous-look.roxw";

const PREVIOUS_MAX: u64 = 64 * 1024 * 1024;

fn previous_path() -> PathBuf {
    settings::data_dir().join(PREVIOUS_FILE)
}

static PREVIOUS: std::sync::RwLock<Option<Option<String>>> = std::sync::RwLock::new(None);

fn note_previous(name: Option<String>) {
    *PREVIOUS
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(name);
}

pub fn previous_name() -> Option<String> {
    if let Some(known) = PREVIOUS
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
    {
        return known;
    }

    let name = roxw::read_bundle(&previous_path())
        .ok()
        .map(|bundle| bundle.name);
    note_previous(name.clone());
    name
}

pub(crate) fn keep_previous(s: &Settings) {
    let kept = keep_previous_in(&previous_path(), s, &asset_store::dir());
    note_previous(kept);
}

fn keep_previous_in(path: &Path, s: &Settings, assets_from: &Path) -> Option<String> {
    let mut bundle = WorkspaceBundle::from_settings(s.look.bundle.name.clone(), s);

    bundle.meta = s.look.bundle.meta.clone();
    bundle.meta.previews.clear();

    let bytes: u64 = bundle.assets.iter().map(|asset| asset.bytes).sum();
    if bytes > PREVIOUS_MAX {
        log::info!(
            "workspace: {:?} carries {bytes} bytes of files, past what's kept to restore",
            bundle.name
        );
        let _ = std::fs::remove_file(path);
        return None;
    }

    let files = Files {
        dir: Some(assets_from),
        ..Files::default()
    };
    match pack_in(path, &bundle, files) {
        Ok(()) => Some(bundle.name),
        Err(e) => {
            log::warn!("workspace: keeping {:?} to restore: {e}", bundle.name);
            let _ = std::fs::remove_file(path);
            None
        }
    }
}

pub(crate) fn take_previous() -> Option<(WorkspaceBundle, PathBuf)> {
    let taken = take_previous_in(&previous_path());
    note_previous(None);
    taken
}

fn take_previous_in(path: &Path) -> Option<(WorkspaceBundle, PathBuf)> {
    let aside = suffixed(path, ".restoring");
    std::fs::rename(path, &aside).ok()?;

    match roxw::read_bundle(&aside) {
        Ok(bundle) => Some((bundle, aside)),
        Err(e) => {
            log::warn!("workspace: the look kept to restore doesn't read: {e}");
            let _ = std::fs::remove_file(&aside);
            None
        }
    }
}

pub(crate) fn migrate_v1_files() {
    migrate_v1_files_in(&settings::data_dir());
}

/// The originals move to `backup/1.36.5/workspaces`. Only files are converted, and a folder in
/// there stays where it is.
fn migrate_v1_files_in(data: &Path) {
    let dir = data.join(WORKSPACES);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .collect();

    found.sort();

    for json in found {
        match migrate_v1_file(data, &json) {
            Ok(name) => log::info!("workspace: converted {} to {name:?}", json.display()),
            Err(e) => log::warn!("workspace: converting {}: {e}", json.display()),
        }
    }
}

const WORKSPACES: &str = "workspaces";

fn migrate_v1_file(data: &Path, json: &Path) -> Result<String, String> {
    let dir = data.join(WORKSPACES);
    let stem = stem_of(json).ok_or_else(|| "the file has no usable name".to_string())?;
    let name = json
        .file_name()
        .ok_or_else(|| "the file has no usable name".to_string())?;
    let rel = Path::new(WORKSPACES).join(name);

    // Before anything is written: without a place for the original, nothing converts.
    backup::ready(data, Path::new(WORKSPACES))
        .map_err(|e| format!("backing up to {}: {e}", backup::V1))?;

    let (mut bundle, drained) = roxw::read_v1(json)?;
    if bundle.name.trim().is_empty() {
        bundle.name = stem.clone();
    }

    let target = dir.join(format!("{stem}.{}", roxw::EXT));
    let target = match read_file(&target) {
        None if !target.exists() => target,
        Some(existing) if same_bundle(&existing, &bundle) => {
            back_up(data, &rel)?;
            return Ok(existing.name);
        }

        _ => {
            let taken: Vec<String> = saved_in(&dir).into_iter().map(|entry| entry.name).collect();
            let renamed = unique_name(&stem, |candidate| {
                taken.iter().any(|name| name == candidate)
                    || dir.join(format!("{candidate}.{}", roxw::EXT)).exists()
            });
            bundle.name = renamed.clone();
            dir.join(format!("{renamed}.{}", roxw::EXT))
        }
    };

    pack_in(
        &target,
        &bundle,
        Files {
            drained,
            ..Files::default()
        },
    )?;
    back_up(data, &rel)?;

    Ok(bundle.name)
}

/// Brings a live look applied from a shipped workspace up to that workspace's version in this
/// build, once per change to it. A look from a saved or imported workspace is never touched,
/// and that includes one saved under a shipped workspace's name. Off with its setting.
pub(crate) fn refresh_shipped() {
    let data = settings::data_dir();
    let undo = data.join(UNDO_DIR);

    // Its toast went with the launch that offered it.
    if let Err(e) = std::fs::remove_dir_all(&undo)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("workspace: clearing {}: {e}", undo.display());
    }

    let mut probe = Settings::load();
    if !probe.refresh_shipped {
        return;
    }

    let before = Undo {
        workspace: probe.look.bundle.name.clone(),
        look: probe.look.clone(),
        post_shader: probe.post_shader.clone(),
        taken: None,
        version: String::new(),
        restored: Vec::new(),
        created: Vec::new(),
    };
    let Some(refreshing) = refresh_settings_in(&settings::workspaces_dir(), &mut probe) else {
        return;
    };
    let Refreshing {
        done,
        stem,
        version,
        taken,
    } = refreshing;
    let name = before.workspace.clone();

    if !done.changed() {
        Settings::update(move |s| {
            s.session.shipped_layouts.insert(name, version);
        });
        return;
    }

    let mut before = Undo {
        taken,
        version: version.clone(),
        ..before
    };
    if let Err(e) = take_in_files(&undo, &asset_store::dir(), &stem, &done, &mut before) {
        log::warn!("workspace: bringing {name:?} up to this version: {e}");
        return;
    }

    keep_look_before_refresh(&data);

    let (look, post) = (probe.look.clone(), probe.post_shader.clone());
    Settings::update(move |s| {
        s.look = look;
        s.post_shader = post;
        s.session.shipped_layouts.insert(name, version);
    });

    // Read before the refresh, and nothing has read the look since.
    let look = &probe.look;
    asset_store::note(look.bundle.assets.clone());
    settings::note_shader_pool(look.bundle.shaders.clone());
    settings::note_backdrop_shader(look.bundle.backdrop_shader.clone());
    settings::note_backdrop_renderer(look.bundle.backdrop_renderer.clone());

    log::info!(
        "workspace: brought {:?} up to this version: added {:?}, replaced {:?}, kept {:?} as changed, took {:?}",
        before.workspace,
        done.added,
        done.replaced,
        done.kept,
        done.parts,
    );
    *OFFER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((before.workspace, done));
}

pub(crate) struct Refreshing {
    pub(crate) done: refresh::Refreshed,
    pub(crate) stem: String,
    /// The fingerprint of the shipped workspace the look took in.
    pub(crate) version: String,
    /// The one the look held before, if a refresh recorded it.
    pub(crate) taken: Option<String>,
}

/// Only what's in `s` changes, and only its look, screen shader and session. Windows and
/// everything else stay as they are.
pub(crate) fn refresh_settings_in(dir: &Path, s: &mut Settings) -> Option<Refreshing> {
    let name = s.look.bundle.name.clone();
    let Some((shipped, Origin::Shipped(stem))) = resolve_in(dir, &name) else {
        return None;
    };
    let shipped = refresh::as_read(shipped);

    let version = refresh::revision_of(&shipped).print;
    let taken = s.session.shipped_layouts.get(&name).cloned();
    let declined = s.session.shipped_declined.get(&name);
    if taken.as_ref() == Some(&version) || declined == Some(&version) {
        return None;
    }

    let past = refresh::history().get(&name).map_or(&[][..], Vec::as_slice);
    let done = refresh::refresh(
        &mut s.look,
        &mut s.post_shader,
        &shipped,
        past,
        taken.as_deref(),
    );
    s.session.shipped_layouts.insert(name, version.clone());

    Some(Refreshing {
        done,
        stem,
        version,
        taken,
    })
}

/// Where a launch's refresh keeps what it changed, until the next launch.
const UNDO_DIR: &str = "shipped-refresh";

const UNDO_FILE: &str = "undo.json";

/// The look as it was before a refresh, and the files the refresh put in the store.
#[derive(Serialize, Deserialize)]
pub(crate) struct Undo {
    pub(crate) workspace: String,
    pub(crate) look: LookState,
    pub(crate) post_shader: settings::PostShaderConfig,
    pub(crate) taken: Option<String>,
    pub(crate) version: String,
    /// Files the store held before, copied beside this file.
    pub(crate) restored: Vec<String>,
    /// Files the refresh wrote where the store had none.
    pub(crate) created: Vec<String>,
}

/// Keeps the look and every file the refresh replaces under `undo`, then writes the shipped
/// files into the store. Nothing is written to the store unless the copy kept first.
pub(crate) fn take_in_files(
    undo: &Path,
    store: &Path,
    stem: &str,
    done: &refresh::Refreshed,
    before: &mut Undo,
) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", undo.display());
    rox_package::fresh::dir(&undo.join("assets")).map_err(fail)?;

    let touched: BTreeSet<&String> = done
        .replaced_files
        .iter()
        .chain(done.files.iter().map(|asset| &asset.file))
        .collect();
    for file in touched {
        if !asset_store::flat_name(file) {
            continue;
        }

        match std::fs::copy(store.join(file), undo.join("assets").join(file)) {
            Ok(_) => before.restored.push(file.clone()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("keeping {file}: {e}")),
        }
    }

    let incoming: Vec<(Asset, Cow<'static, [u8]>)> = done
        .files
        .iter()
        .map(|asset| shipped_asset(stem, asset).map(|bytes| (asset.clone(), bytes)))
        .collect::<Result<_, _>>()?;
    before.created = incoming
        .iter()
        .map(|(asset, _)| asset.file.clone())
        .filter(|file| !before.restored.contains(file))
        .collect();

    let text = serde_json::to_string(&*before).map_err(|e| e.to_string())?;
    std::fs::write(undo.join(UNDO_FILE), text).map_err(fail)?;

    for (asset, bytes) in &incoming {
        asset_store::write_file_in(store, &asset.file, bytes)?;
    }

    Ok(())
}

/// The refresh a launch made, by workspace name, for the first window to offer undoing.
static OFFER: std::sync::Mutex<Option<(String, refresh::Refreshed)>> = std::sync::Mutex::new(None);

/// Offers undoing the launch's refresh in `origin`, the first window. From a task, since the
/// window is still being built here and a toast posted to it from here would be dropped.
pub(crate) fn offer_refresh_undo(origin: gpui::AnyWindowHandle, cx: &mut App) {
    let offered = OFFER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    let Some((name, done)) = offered else {
        return;
    };

    cx.spawn(async move |cx| {
        cx.update(|cx| refresh_toast(&name, &done).post(origin, cx))
            .ok();
    })
    .detach();
}

fn refresh_toast(name: &str, done: &refresh::Refreshed) -> rox_panel_api::toast::Toast {
    use refresh::Change;
    use rox_panel_api::{panel::Tone, toast::Toast};

    let named = |kind: Change| {
        let mut out: Vec<String> = Vec::new();
        let layouts = match kind {
            Change::Added => &done.added,
            Change::Replaced => &done.replaced,
            Change::Removed => &Vec::new(),
        };
        let parts = done
            .parts
            .iter()
            .filter(|(_, change)| *change == kind)
            .map(|(key, _)| match done.file_names.get(key) {
                Some(file) => file.clone(),
                None => part_label(key),
            });

        for label in layouts.iter().cloned().chain(parts) {
            if !out.contains(&label) {
                out.push(label);
            }
        }
        out.join(", ")
    };

    let lines = [
        ("workspace-refreshed-added", named(Change::Added)),
        ("workspace-refreshed-replaced", named(Change::Replaced)),
        ("workspace-refreshed-removed", named(Change::Removed)),
    ];
    let message: Vec<String> = lines
        .into_iter()
        .filter(|(_, names)| !names.is_empty())
        .map(|(key, names)| rox_i18n::t!(key, names = names).to_string())
        .collect();

    // Pinned: it arrives at launch, when nobody may be looking yet.
    Toast::new(Tone::Info, message.join(" "))
        .title(rox_i18n::t!("workspace-refreshed-title", name = name))
        .key("workspace-refreshed")
        .pinned(true)
        .action(
            rox_i18n::t!("workspace-refreshed-undo"),
            rox_design::assets::icons::ITERATION_CCW,
            |_, cx| {
                crate::workspace::with_front_workspace(cx, |ws, window, cx| {
                    ws.undo_shipped_refresh(window, cx)
                })
            },
        )
}

/// A pool shader or panel preset goes by its own name, a file by its file name, everything else
/// by what it is.
fn part_label(key: &str) -> String {
    let (field, entry) = key.split_once('/').unwrap_or((key, ""));
    let label = match field {
        "shaders" | "panel_presets" => return entry.to_string(),
        "palette_dark" | "palette_light" => "workspace-refreshed-part-colours",
        "appearance" => "workspace-refreshed-part-appearance",
        "assets" => "workspace-refreshed-part-files",
        "icons" => "workspace-refreshed-part-icons",
        "signals" => "workspace-refreshed-part-signals",
        "backdrop_shader" => "workspace-refreshed-part-backdrop-shader",
        "backdrop_renderer" => "workspace-refreshed-part-backdrop-renderer",
        "primary_layout" => "workspace-refreshed-part-main-layout",
        "mini_layout" => "workspace-refreshed-part-mini-layout",
        _ => "workspace-refreshed-part-screen-shader",
    };

    rox_i18n::t!(label).to_string()
}

/// Puts back the look and the files from before the launch's refresh, and records its version
/// as declined, so only a later one is brought in.
pub(crate) fn undo_refresh() -> Result<(), String> {
    let undo = settings::data_dir().join(UNDO_DIR);
    let kept = read_undo(&undo)?;
    restore_files(&undo, &asset_store::dir(), &kept)?;

    Settings::update(move |s| apply_undo(kept, s));
    let _ = std::fs::remove_dir_all(&undo);

    Ok(())
}

pub(crate) fn read_undo(undo: &Path) -> Result<Undo, String> {
    let text = std::fs::read_to_string(undo.join(UNDO_FILE)).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

pub(crate) fn restore_files(undo: &Path, store: &Path, kept: &Undo) -> Result<(), String> {
    for file in &kept.restored {
        let bytes =
            std::fs::read(undo.join("assets").join(file)).map_err(|e| format!("{file}: {e}"))?;
        asset_store::write_file_in(store, file, &bytes)?;
    }

    for file in kept
        .created
        .iter()
        .filter(|file| asset_store::flat_name(file))
    {
        if let Err(e) = std::fs::remove_file(store.join(file))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            log::warn!("workspace: removing {file}: {e}");
        }
    }

    Ok(())
}

pub(crate) fn apply_undo(kept: Undo, s: &mut Settings) {
    let marks = &mut s.session;
    match kept.taken {
        Some(taken) => marks.shipped_layouts.insert(kept.workspace.clone(), taken),
        None => marks.shipped_layouts.remove(&kept.workspace),
    };
    marks.shipped_declined.insert(kept.workspace, kept.version);

    s.look = kept.look;
    s.post_shader = kept.post_shader;
}

/// The adopting launch's backup is the copy kept while it still holds this look. Any other look
/// goes to the earlier looks Restore Earlier Layout offers.
fn keep_look_before_refresh(data: &Path) {
    if adoption_kept(data) {
        return;
    }

    settings::look_history::keep_now(&settings::look_path());
}

/// Whether the adopting launch's backup already holds the look as it is: 1.36.5's own, on the
/// first launch after the adoption.
fn adoption_kept(data: &Path) -> bool {
    let kept = std::fs::read(data.join(backup::V1).join(LOOK_FILE));
    let live = std::fs::read(data.join(LOOK_FILE));

    matches!((kept, live), (Ok(kept), Ok(live)) if kept == live)
}

const LOOK_FILE: &str = "workspace.json";

fn same_bundle(a: &WorkspaceBundle, b: &WorkspaceBundle) -> bool {
    serde_json::to_value(a).ok() == serde_json::to_value(b).ok()
}

fn back_up(data: &Path, rel: &Path) -> Result<(), String> {
    backup::take(data, rel)
        .map(|_| ())
        .map_err(|e| format!("backing up to {}: {e}", backup::V1))
}

const WATCH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(500);

fn reload_if_active(paths: &[PathBuf], cx: &mut App) {
    let active = Settings::load().look.bundle.name;
    if active.trim().is_empty() {
        return;
    }
    let file = file_of_in(&settings::workspaces_dir(), &active);
    if !paths.contains(&file) {
        return;
    }
    if was_own_write(&file) {
        return;
    }
    match roxw::read_bundle(&file) {
        Ok(_) => {
            log::info!("workspace: {active:?} changed on disk, re-applying");
            crate::workspace::apply_workspace_to_front(&active, cx);
        }
        Err(e) => log::warn!(
            "workspace: {} changed on disk but doesn't read, keeping the current look: {e}",
            file.display()
        ),
    }
}

fn asset_problems(dir: &Path, table: &[Asset]) -> Vec<String> {
    table
        .iter()
        .filter_map(|asset| {
            if !asset_store::flat_name(&asset.file) {
                return Some(format!("{:?} isn't a plain file name", asset.file));
            }

            match asset_store::sha256_file(&dir.join(&asset.file)) {
                Ok((bytes, sha256)) if bytes == asset.bytes && sha256 == asset.sha256 => None,
                Ok(_) => Some(format!("{} doesn't match its hash", asset.file)),
                Err(e) => Some(e),
            }
        })
        .collect()
}

/// What a batch touched in the two watched folders.
#[derive(Clone, Debug, Default, PartialEq)]
struct Touched {
    look: bool,
    core: bool,
    archives: Vec<PathBuf>,
}

impl Touched {
    fn any(&self) -> bool {
        self.look || self.core || !self.archives.is_empty()
    }
}

/// A delete alone touches nothing: the running values stay until a file is back.
fn touched_by(
    batch: &[notify_debouncer_full::DebouncedEvent],
    look: &Path,
    core: &Path,
    archives: &Path,
) -> Touched {
    use notify_debouncer_full::notify::EventKind;

    let mut touched = Touched::default();

    for event in batch {
        if !matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) {
            continue;
        }

        touched.look |= event.paths.iter().any(|path| path == look);
        touched.core |= event.paths.iter().any(|path| path == core);

        let saved = event
            .paths
            .iter()
            .filter(|path| path.parent() == Some(archives) && is_archive(path));
        touched.archives.extend(saved.cloned());
    }

    touched
}

/// The data folder for the look and the settings file, and the saved workspaces under it, on one
/// debouncer. Folders are watched rather than files: an editor that saves by rename replaces the
/// file a direct watch holds.
pub(crate) fn watch(cx: &mut App) {
    use notify_debouncer_full::notify::RecursiveMode;
    use notify_debouncer_full::{DebounceEventResult, new_debouncer};

    let file = settings::look_path();
    let core = settings::settings_path();
    let saved = settings::workspaces_dir();
    let Some(dir) = file.parent().map(Path::to_path_buf) else {
        return;
    };
    let (tx, events) = async_channel::unbounded::<Touched>();

    let (look_path, core_path, saved_dir) = (file.clone(), core.clone(), saved.clone());
    let mut debouncer =
        match new_debouncer(WATCH_DEBOUNCE, None, move |result: DebounceEventResult| {
            let Ok(batch) = result else { return };
            let touched = touched_by(&batch, &look_path, &core_path, &saved_dir);
            if touched.any() {
                let _ = tx.send_blocking(touched);
            }
        }) {
            Ok(debouncer) => debouncer,
            Err(e) => {
                log::warn!("settings watch: not watching: {e}");
                return;
            }
        };

    let mut watching = Vec::new();
    if let Err(e) = std::fs::create_dir_all(&saved) {
        log::warn!("settings watch: creating {}: {e}", saved.display());
    }
    for folder in [&dir, &saved] {
        match debouncer.watch(folder, RecursiveMode::NonRecursive) {
            Ok(()) => watching.push(folder.display().to_string()),
            Err(e) => log::warn!("settings watch: not watching {}: {e}", folder.display()),
        }
    }
    if watching.is_empty() {
        return;
    }
    log::info!("settings watch: watching {}", watching.join(" and "));

    // The first read is what later edits are told from.
    Settings::load();
    cx.spawn(async move |cx| {
        let _hold = debouncer;
        while let Ok(touched) = events.recv().await {
            let reloaded = cx.update(|cx| {
                if !touched.archives.is_empty() {
                    reload_if_active(&touched.archives, cx);
                    crate::workspaces_window::changed(cx);
                }
                if touched.look {
                    reload_look(&file, cx);
                }
                if touched.core {
                    reload_core(&core, cx);
                }
            });

            if reloaded.is_err() {
                break;
            }
        }
    })
    .detach();
}

/// A missing, unreadable or half-written file changes nothing: the next event brings the rest.
fn reload_core(file: &Path, cx: &mut App) {
    let (before, edited) = match Settings::take_edit() {
        FileEdit::Read { before, after } => (before, after),
        FileEdit::Unread => return,

        FileEdit::Refused(_) => {
            log::info!(
                "settings: {} doesn't parse yet, keeping what runs",
                file.display()
            );
            return;
        }
    };
    cx.default_global::<crate::settings::SettingsEdited>().0 += 1;

    let mut applied = settings::declared::reseed_core(&before, &edited, cx);
    applied.extend(reseed_hand_written(&before, &edited, cx));
    applied.extend(reseed_playback(&before, &edited, cx));
    applied.extend(rox_services::player::reseed_eq(&before, &edited, cx));
    applied.extend(reseed_scrobbling(&before, &edited, cx));
    if applied.is_empty() {
        return;
    }

    log::info!(
        "settings: {} changed on disk, applied {}",
        file.display(),
        applied.join(", ")
    );
    // Once for the batch, so an open page shows the value without a hook per key.
    cx.refresh_windows();
}

/// The settings without a declared entry that still apply while rox runs. Each goes through the
/// same call its Settings page row makes.
fn reseed_hand_written(before: &Settings, edited: &Settings, cx: &mut App) -> Vec<&'static str> {
    let mut applied = Vec::new();

    if before.language != edited.language && settings::set_language(edited.language.as_deref(), cx)
    {
        applied.push("language");
    }

    if before.tempo_analysis != edited.tempo_analysis
        && settings::set_tempo_analysis(edited.tempo_analysis, cx)
    {
        applied.push("tempo_analysis");
    }

    if before.saved_orders != edited.saved_orders
        && settings::orders::reseed(&edited.saved_orders, cx)
    {
        applied.push("saved_orders");
    }

    if before.addons_listings != edited.addons_listings
        && crate::addons::readdress(&edited.addons_listings, cx)
    {
        applied.push("addons_listings");
    }

    if before.acoustic_analysis != edited.acoustic_analysis
        && crate::embeddings::set_analysis(edited.acoustic_analysis, cx)
    {
        applied.push("acoustic_analysis");
    }

    let states = crate::workspace::running_states(cx);
    let library = states.first().map(|state| &state.library);
    if before.acoustic_model != edited.acoustic_model
        && crate::embeddings::use_extractor(&edited.acoustic_model, library, cx)
    {
        applied.push("acoustic_model");
    }

    applied
}

/// Only what the file itself changed is applied, on every running player. Against the player's
/// copy instead, a slider still settling would be pulled back to the file it hasn't written yet.
fn reseed_playback(before: &Settings, edited: &Settings, cx: &mut App) -> Vec<&'static str> {
    let changed: Vec<Playback> = Playback::ALL
        .into_iter()
        .filter(|value| value.differs(before, edited))
        .collect();
    let mut applied = Vec::new();
    for state in crate::workspace::running_states(cx) {
        state.player.update(cx, |player, cx| {
            for value in &changed {
                if value.apply(edited, player, cx) && !applied.contains(&value.key()) {
                    applied.push(value.key());
                }
            }
            player.took_file(edited);
        });
    }
    applied
}

fn reseed_scrobbling(before: &Settings, edited: &Settings, cx: &mut App) -> Vec<&'static str> {
    let mut applied = Vec::new();
    for state in crate::workspace::running_states(cx) {
        applied = state
            .scrobbler
            .update(cx, |scrobbler, cx| scrobbler.reseed(before, edited, cx));
    }
    applied
}

/// The playback values the player keeps its own copy of and writes back. Each applies through
/// the setter its Settings page row calls.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Playback {
    GainMode,
    GainPreamp,
    GainFallback,
    GainSave,
    GainAuto,
    Crossfade,
    CrossfadeAlbums,
    Speed,
    KeepPitch,
    Pitch,
    Step,
    StepPreview,
    LiveBuffer,
}

impl Playback {
    const ALL: [Playback; 13] = [
        Playback::GainMode,
        Playback::GainPreamp,
        Playback::GainFallback,
        Playback::GainSave,
        Playback::GainAuto,
        Playback::Crossfade,
        Playback::CrossfadeAlbums,
        Playback::Speed,
        Playback::KeepPitch,
        Playback::Pitch,
        Playback::Step,
        Playback::StepPreview,
        Playback::LiveBuffer,
    ];

    fn key(self) -> &'static str {
        match self {
            Playback::GainMode => "replay_gain.mode",
            Playback::GainPreamp => "replay_gain.preamp_db",
            Playback::GainFallback => "replay_gain.fallback_db",
            Playback::GainSave => "replay_gain.save",
            Playback::GainAuto => "replay_gain.auto",
            Playback::Crossfade => "crossfade_secs",
            Playback::CrossfadeAlbums => "crossfade_albums",
            Playback::Speed => "speed",
            Playback::KeepPitch => "speed_keep_pitch",
            Playback::Pitch => "pitch",
            Playback::Step => "step_ms",
            Playback::StepPreview => "step_preview_ms",
            Playback::LiveBuffer => "live_buffer_secs",
        }
    }

    fn differs(self, before: &Settings, edited: &Settings) -> bool {
        let (was, now) = (&before.replay_gain, &edited.replay_gain);

        match self {
            Playback::GainMode => was.mode != now.mode,
            Playback::GainPreamp => was.preamp_db != now.preamp_db,
            Playback::GainFallback => was.fallback_db != now.fallback_db,
            Playback::GainSave => was.save != now.save,
            Playback::GainAuto => was.auto != now.auto,
            Playback::Crossfade => before.crossfade_secs != edited.crossfade_secs,
            Playback::CrossfadeAlbums => before.crossfade_albums != edited.crossfade_albums,
            Playback::Speed => before.speed != edited.speed,
            Playback::KeepPitch => before.speed_keep_pitch != edited.speed_keep_pitch,
            Playback::Pitch => before.pitch != edited.pitch,
            Playback::Step => before.step_ms != edited.step_ms,
            Playback::StepPreview => before.step_preview_ms != edited.step_preview_ms,
            Playback::LiveBuffer => before.live_buffer_secs != edited.live_buffer_secs,
        }
    }

    /// True when the player's value moved.
    fn apply(self, edited: &Settings, player: &mut Player, cx: &mut Context<Player>) -> bool {
        let gain = edited.replay_gain;

        match self {
            Playback::GainMode => moved(player, cx, Player::replay_gain, |p, cx| {
                p.set_replay_gain_mode(gain.mode, cx)
            }),
            Playback::GainPreamp => moved(player, cx, Player::replay_gain, |p, cx| {
                p.set_replay_gain_preamp(gain.preamp_db, cx)
            }),
            Playback::GainFallback => moved(player, cx, Player::replay_gain, |p, cx| {
                p.set_replay_gain_fallback(gain.fallback_db, cx)
            }),
            Playback::GainSave => moved(player, cx, Player::replay_gain, |p, cx| {
                p.set_replay_gain_save(gain.save, cx)
            }),
            Playback::GainAuto => moved(player, cx, Player::replay_gain, |p, cx| {
                p.set_replay_gain_auto(gain.auto, cx)
            }),
            Playback::Crossfade => moved(player, cx, Player::crossfade_secs, |p, cx| {
                p.set_crossfade_secs(edited.crossfade_secs, cx)
            }),
            Playback::CrossfadeAlbums => moved(player, cx, Player::crossfade_albums, |p, cx| {
                p.set_crossfade_albums(edited.crossfade_albums, cx)
            }),
            Playback::Speed => moved(player, cx, Player::speed, |p, cx| {
                p.set_speed(edited.speed, cx)
            }),
            Playback::KeepPitch => moved(player, cx, Player::keep_pitch, |p, cx| {
                p.set_keep_pitch(edited.speed_keep_pitch, cx)
            }),
            Playback::Pitch => moved(player, cx, Player::pitch, |p, cx| {
                p.set_pitch(edited.pitch, cx)
            }),
            Playback::Step => moved(player, cx, Player::step_ms, |p, cx| {
                p.set_step_ms(edited.step_ms, cx)
            }),
            Playback::StepPreview => moved(player, cx, Player::step_preview_ms, |p, cx| {
                p.set_step_preview_ms(edited.step_preview_ms, cx)
            }),
            Playback::LiveBuffer => moved(player, cx, Player::live_buffer_secs, |p, cx| {
                p.set_live_buffer_secs(edited.live_buffer_secs, cx)
            }),
        }
    }
}

fn moved<T: PartialEq>(
    player: &mut Player,
    cx: &mut Context<Player>,
    read: fn(&Player) -> T,
    set: impl FnOnce(&mut Player, &mut Context<Player>),
) -> bool {
    let was = read(player);
    set(player, cx);
    read(player) != was
}

fn reload_look(file: &Path, cx: &mut App) {
    let (before, edited) = match Settings::take_look_edit() {
        FileEdit::Read { before, after } => (before.look, after.look),
        FileEdit::Unread => return,

        FileEdit::Refused(e) => {
            log::warn!(
                "look: {} changed on disk but doesn't read, keeping the current look: {e}",
                file.display()
            );
            return;
        }
    };
    if !part_moved(Some(&before), &edited, |look| look) {
        return;
    }
    log::info!("look: {} changed on disk, re-applying", file.display());

    show_live_look(&edited, Some(&before), cx);
    crate::workspace::reload_live_look_in_front(&edited, &before, cx);
}

/// With `was`, only what differs from it is shown.
pub(crate) fn show_live_look(look: &LookState, was: Option<&LookState>, cx: &mut App) {
    for problem in asset_problems(&asset_store::dir(), &look.bundle.assets) {
        log::warn!("look: {problem}");
    }
    asset_store::note(look.bundle.assets.clone());

    let (bundle, was) = (&look.bundle, was.map(|was| &was.bundle));
    show_look(bundle, was, cx);

    if part_moved(was, bundle, |b| &b.shaders) {
        settings::note_shader_pool(bundle.shaders.clone());
    }
    if let Some(shader) = part_laid(
        was,
        bundle,
        |b| &b.backdrop_shader,
        settings::backdrop_shader,
    ) {
        settings::note_backdrop_shader(shader);
    }
    if let Some(renderer) = part_laid(
        was,
        bundle,
        |b| &b.backdrop_renderer,
        settings::backdrop_renderer,
    ) {
        settings::note_backdrop_renderer(renderer);
    }
}

pub(crate) fn read_kept_look(path: &Path) -> Result<LookState, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;

    settings::read_look(&text)
}

mod refresh;

#[cfg(test)]
mod tests;
