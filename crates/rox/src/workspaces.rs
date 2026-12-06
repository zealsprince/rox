use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use gpui::{App, SharedString};

use rox_core::settings::assets as asset_store;
use rox_core::settings::panel_presets::{self, PresetEntry, PresetScope};
use rox_core::settings::roxw::{self, Drained};
use rox_core::settings::{
    self, Asset, LookState, NamedShader, Settings, WORKSPACE_VERSION, WorkspaceBundle,
};
use rox_design::assets;
use rox_design::palette::{self, Palette};
use rox_design::tokens;
use rox_package::preview::{self, Preview};
use rox_panel_api::panel::shader;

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
                let bundle = serde_json::from_slice::<WorkspaceBundle>(&bytes).ok()?;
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

fn needs_of(bundle: &WorkspaceBundle) -> Vec<crate::needs::Need> {
    crate::needs::needs(&required(bundle))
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
        let needs = needs_of(bundle);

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

pub(crate) fn migrate_saved(bundle: WorkspaceBundle) {
    migrate_saved_in(&settings::workspaces_dir(), bundle);
}

fn migrate_saved_in(dir: &Path, mut bundle: WorkspaceBundle) {
    let path = dir.join(file_name(&bundle.name));
    match read_file(&path) {
        Some(existing) if existing.name == bundle.name => return,
        Some(existing) => {
            let taken: Vec<String> = saved_in(dir).into_iter().map(|entry| entry.name).collect();
            let stem = stem_of(&path).unwrap_or_else(|| bundle.name.clone());
            let renamed = unique_name(&stem, |candidate| taken.iter().any(|n| n == candidate));
            log::info!(
                "settings: workspace {:?} shares a filename with {:?}, saving it as {renamed:?}",
                bundle.name,
                existing.name
            );
            bundle.name = renamed;
        }
        None => {}
    }
    store_in(dir, &bundle, None);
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

pub(crate) fn export_to(
    name: &str,
    origin: &Origin,
    to: &Path,
    pictures: Vec<(Preview, Vec<u8>)>,
) -> Result<u64, String> {
    let fail = |e: std::io::Error| format!("{}: {e}", to.display());

    if !pictures.is_empty() {
        let (mut bundle, origin) =
            resolve_with_origin(name).ok_or_else(|| format!("{name} isn't a workspace"))?;
        bundle.meta.previews = pictures.iter().map(|(held, _)| held.clone()).collect();

        let staging = suffixed(to, ".assets");
        let result = match &origin {
            Origin::Saved(archive) => pack_in(
                to,
                &bundle,
                Files {
                    archives: vec![archive.clone()],
                    previews: pictures,
                    ..Files::default()
                },
            ),
            Origin::Shipped(_) => stage_in(&staging, &bundle, &origin).and_then(|()| {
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
                std::fs::copy(archive, to).map_err(fail)?;
            }
        }
        Origin::Shipped(_) => {
            let (bundle, _) =
                shipped_bundle(name).ok_or_else(|| format!("{name} isn't shipped"))?;
            let staging = suffixed(to, ".files");
            let result = stage_in(&staging, &bundle, origin)
                .and_then(|()| roxw::write(to, &bundle, &staging));
            let _ = std::fs::remove_dir_all(&staging);
            result?;
        }
    }

    std::fs::metadata(to).map(|meta| meta.len()).map_err(fail)
}

pub fn apply_look(bundle: &WorkspaceBundle, cx: &mut App) {
    let persist = bundle.clone();
    Settings::update(move |s| persist.apply_to(s));
    show_look(bundle, cx);
}

fn show_look(bundle: &WorkspaceBundle, cx: &mut App) {
    // Before the app font is set: gpui remembers a family it couldn't find for the session.
    crate::workspace_fonts::register(cx);

    palette::set_palettes(
        Palette::from_map(&bundle.palette_dark),
        Palette::from_map_over(Palette::light(), &bundle.palette_light),
        cx,
    );
    let a = &bundle.appearance;
    palette::set_scalars(a.surface_opacity, a.backdrop_strength, cx);
    palette::set_backdrop_all_windows(a.backdrop_all_windows, cx);
    settings::set_app_frame(a.frame, cx);
    settings::set_seams(a.seams, cx);
    palette::set_keep_theme(a.keep_theme, cx);
    palette::set_art_theming(a.art_theming, cx);
    palette::set_theme_ease(a.theme_ease);
    settings::set_app_font(a.app_font.clone(), cx);
    settings::set_rating_style(a.rating_style, cx);
    settings::set_rating_dots(a.rating_dots, cx);
    tokens::set_slider_look(a.slider, cx);
    settings::set_hide_menubar(a.hide_menubar, cx);
    settings::set_menubar_buttons(a.menubar_buttons, cx);
    settings::set_os_decorations(a.os_decorations);
    settings::set_bare_child_windows(a.bare_child_windows);
    settings::set_child_titlebar(a.child_titlebar);
    settings::set_chrome_style(a.chrome_style);
    settings::set_chrome_side(a.chrome_side);
    settings::set_resize_border(a.resize_border);
    settings::set_backdrop_visual_look(&a.milkdrop);
    crate::backdrop_visual::wake(cx);
    crate::workspace::apply_decorations(cx);
    crate::workspace::apply_resize_border(cx);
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

const V1_BACKUP: &str = "v1-backup";

pub(crate) fn migrate_v1_files() {
    migrate_v1_files_in(&settings::workspaces_dir());
}

fn migrate_v1_files_in(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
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
        match migrate_v1_file(dir, &json) {
            Ok(name) => log::info!("workspace: converted {} to {name:?}", json.display()),
            Err(e) => log::warn!("workspace: converting {}: {e}", json.display()),
        }
    }
}

fn migrate_v1_file(dir: &Path, json: &Path) -> Result<String, String> {
    let stem = stem_of(json).ok_or_else(|| "the file has no usable name".to_string())?;
    let (mut bundle, drained) = roxw::read_v1(json)?;
    if bundle.name.trim().is_empty() {
        bundle.name = stem.clone();
    }

    let target = dir.join(format!("{stem}.{}", roxw::EXT));
    let target = match read_file(&target) {
        None if !target.exists() => target,
        Some(existing) if same_bundle(&existing, &bundle) => {
            back_up(dir, json)?;
            return Ok(existing.name);
        }

        _ => {
            let taken: Vec<String> = saved_in(dir).into_iter().map(|entry| entry.name).collect();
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
    back_up(dir, json)?;

    Ok(bundle.name)
}

fn same_bundle(a: &WorkspaceBundle, b: &WorkspaceBundle) -> bool {
    serde_json::to_value(a).ok() == serde_json::to_value(b).ok()
}

fn back_up(dir: &Path, json: &Path) -> Result<(), String> {
    let backup = dir.join(V1_BACKUP);
    std::fs::create_dir_all(&backup).map_err(|e| format!("{}: {e}", backup.display()))?;

    let stem = stem_of(json).unwrap_or_else(|| "workspace".to_string());
    let free = unique_name(&stem, |candidate| {
        backup.join(format!("{candidate}.json")).exists()
    });
    let to = backup.join(format!("{free}.json"));

    std::fs::rename(json, &to).map_err(|e| format!("{}: {e}", to.display()))
}

const WATCH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(500);

pub(crate) fn watch(cx: &mut App) {
    use notify_debouncer_full::notify::{EventKind, RecursiveMode};
    use notify_debouncer_full::{DebounceEventResult, new_debouncer};

    let dir = settings::workspaces_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log::warn!("workspace watch: creating {}: {e}", dir.display());
        return;
    }
    let (tx, events) = async_channel::unbounded::<Vec<PathBuf>>();
    let mut debouncer =
        match new_debouncer(WATCH_DEBOUNCE, None, move |result: DebounceEventResult| {
            let Ok(batch) = result else { return };
            let paths: Vec<PathBuf> = batch
                .iter()
                .filter(|event| matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)))
                .flat_map(|event| event.paths.iter().cloned())
                .filter(|path| is_archive(path))
                .collect();
            if !paths.is_empty() {
                let _ = tx.send_blocking(paths);
            }
        }) {
            Ok(debouncer) => debouncer,
            Err(e) => {
                log::warn!("workspace watch: not watching: {e}");
                return;
            }
        };
    if let Err(e) = debouncer.watch(&dir, RecursiveMode::NonRecursive) {
        log::warn!("workspace watch: not watching {}: {e}", dir.display());
        return;
    }
    log::info!("workspace watch: watching {}", dir.display());
    cx.spawn(async move |cx| {
        let _hold = debouncer;
        while let Ok(paths) = events.recv().await {
            if cx.update(|cx| reload_if_active(&paths, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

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

enum LiveChange {
    Own(Box<LookState>),
    Edited(Box<LookState>),
    Unreadable(String),
}

fn read_live(text: &str, own: impl Fn(&str) -> bool) -> LiveChange {
    let look: LookState = match serde_json::from_str(text) {
        Ok(look) => look,
        Err(e) => return LiveChange::Unreadable(e.to_string()),
    };

    if own(text) {
        return LiveChange::Own(Box::new(look));
    }

    if look.bundle.version > WORKSPACE_VERSION {
        return LiveChange::Unreadable(format!(
            "the look is version {}, newer than this build reads ({WORKSPACE_VERSION})",
            look.bundle.version
        ));
    }

    LiveChange::Edited(Box::new(look))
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

struct LiveSeen {
    layout: Option<serde_json::Value>,
}

/// Its folder is watched: an editor that saves by rename replaces the file a direct watch holds.
pub(crate) fn watch_live(cx: &mut App) {
    use notify_debouncer_full::notify::{EventKind, RecursiveMode};
    use notify_debouncer_full::{DebounceEventResult, new_debouncer};

    let file = settings::look_path();
    let Some(dir) = file.parent().map(Path::to_path_buf) else {
        return;
    };
    let (tx, events) = async_channel::unbounded::<()>();

    let watched = file.clone();
    let mut debouncer =
        match new_debouncer(WATCH_DEBOUNCE, None, move |result: DebounceEventResult| {
            let Ok(batch) = result else { return };
            let touched = batch
                .iter()
                .filter(|event| matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)))
                .any(|event| event.paths.contains(&watched));
            if touched {
                let _ = tx.send_blocking(());
            }
        }) {
            Ok(debouncer) => debouncer,
            Err(e) => {
                log::warn!("look watch: not watching: {e}");
                return;
            }
        };
    if let Err(e) = debouncer.watch(&dir, RecursiveMode::NonRecursive) {
        log::warn!("look watch: not watching {}: {e}", dir.display());
        return;
    }
    log::info!("look watch: watching {}", file.display());

    let mut seen = LiveSeen {
        layout: Settings::load().look.layout,
    };
    cx.spawn(async move |cx| {
        let _hold = debouncer;
        while let Ok(()) = events.recv().await {
            if cx.update(|cx| reload_live(&file, &mut seen, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

fn reload_live(file: &Path, seen: &mut LiveSeen, cx: &mut App) {
    let Ok(text) = std::fs::read_to_string(file) else {
        return;
    };

    let edited = match read_live(&text, settings::live_look::is_own_write) {
        LiveChange::Own(look) => {
            seen.layout = look.layout;
            return;
        }
        LiveChange::Unreadable(e) => {
            log::warn!(
                "look: {} changed on disk but doesn't read, keeping the current look: {e}",
                file.display()
            );
            return;
        }
        LiveChange::Edited(look) => look,
    };
    log::info!("look: {} changed on disk, re-applying", file.display());
    settings::live_look::forget_own_writes();

    let look = Settings::load().look;
    let dock_moved = edited.layout != seen.layout;
    seen.layout = edited.layout;

    show_live_look(&look, cx);
    crate::workspace::reload_live_look_in_front(&look, dock_moved, cx);
}

pub(crate) fn show_live_look(look: &LookState, cx: &mut App) {
    for problem in asset_problems(&asset_store::dir(), &look.bundle.assets) {
        log::warn!("look: {problem}");
    }
    asset_store::note(look.bundle.assets.clone());

    show_look(&look.bundle, cx);
    settings::note_shader_pool(look.bundle.shaders.clone());
    settings::note_backdrop_shader(look.bundle.backdrop_shader.clone());
    settings::note_backdrop_renderer(look.bundle.backdrop_renderer.clone());
}

pub(crate) fn read_kept_look(path: &Path) -> Result<LookState, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;

    match read_live(&text, |_| false) {
        LiveChange::Edited(look) | LiveChange::Own(look) => Ok(*look),
        LiveChange::Unreadable(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    fn named_bundle(name: &str) -> WorkspaceBundle {
        WorkspaceBundle {
            name: name.into(),
            ..Default::default()
        }
    }

    /// Nothing is saved in this folder, so a card never reads the real one.
    fn apply_card(bundle: &WorkspaceBundle) -> ApplyCard {
        ApplyCard::of_in(&std::env::temp_dir().join("rox-ws-nothing-saved"), bundle)
    }

    fn scratch(tmp: &tempfile::TempDir, tag: &str) -> PathBuf {
        let dir = tmp
            .path()
            .join(format!("rox-ws-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_shipped_asset_parses() {
        let files = rox_design::assets::shipped_workspaces();
        assert!(!files.is_empty());
        let parsed = shipped();
        assert_eq!(
            parsed.len(),
            files.len(),
            "a shipped workspace file failed to parse: {:?} vs {:?}",
            files.iter().map(|(stem, _)| stem).collect::<Vec<_>>(),
            parsed.iter().map(|e| &e.name).collect::<Vec<_>>()
        );
    }

    #[test]
    fn every_shipped_track_info_config_reads() {
        fn walk(node: &serde_json::Value, stem: &str) {
            if node.get("panel_name").and_then(|name| name.as_str()) == Some("track info") {
                let info = &node["info"]["panel"];
                let read: Result<rox_panels::transport::TrackInfoConfig, _> =
                    serde_json::from_value(info.clone());
                assert!(read.is_ok(), "{stem}: {info}");
            }
            for child in node
                .get("children")
                .and_then(|kids| kids.as_array())
                .into_iter()
                .flatten()
            {
                walk(child, stem);
            }
        }
        for (stem, bytes) in rox_design::assets::shipped_workspaces() {
            let bundle: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            for layout in bundle["layouts"].as_array().into_iter().flatten() {
                walk(&layout["dump"]["center"], &stem);
            }
        }
    }

    #[test]
    fn every_shipped_seek_and_library_config_reads() {
        fn walk(node: &serde_json::Value, stem: &str) {
            let info = &node["info"]["panel"];
            match node.get("panel_name").and_then(|name| name.as_str()) {
                Some("seek") => {
                    let read: Result<rox_panels::transport::SeekConfig, _> =
                        serde_json::from_value(info.clone());
                    assert!(read.is_ok(), "{stem}: {info}");
                }

                Some("library") => {
                    let read: Result<rox_panels::library::LibraryConfig, _> =
                        serde_json::from_value(info.clone());
                    assert!(read.is_ok(), "{stem}: {info}");
                }

                _ => {}
            }

            for child in node
                .get("children")
                .and_then(|kids| kids.as_array())
                .into_iter()
                .flatten()
            {
                walk(child, stem);
            }
        }

        for (stem, bytes) in rox_design::assets::shipped_workspaces() {
            let bundle: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            for layout in bundle["layouts"].as_array().into_iter().flatten() {
                walk(&layout["dump"]["center"], &stem);
            }
        }
    }

    #[test]
    fn every_shipped_window_controls_is_current() {
        fn walk(node: &serde_json::Value, stem: &str) {
            match node {
                serde_json::Value::Object(map) => {
                    let name = map.get("panel_name").and_then(|name| name.as_str());
                    assert_ne!(name, Some("mini toggle"), "{stem}: a retired mini toggle");
                    if name == Some("window controls") {
                        let info = &node["info"]["panel"];
                        assert!(info.get("items").is_some(), "{stem}: legacy shape {info}");
                        let read: Result<crate::panels::window_controls::WindowControlsConfig, _> =
                            serde_json::from_value(info.clone());
                        assert!(read.is_ok(), "{stem}: {info}");
                    }
                    map.values().for_each(|value| walk(value, stem));
                }
                serde_json::Value::Array(values) => {
                    values.iter().for_each(|value| walk(value, stem));
                }
                _ => {}
            }
        }
        for (stem, bytes) in rox_design::assets::shipped_workspaces() {
            let bundle: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            walk(&bundle, &stem);
        }
    }

    #[test]
    fn every_shipped_shader_splits_and_finds_its_images() {
        for (stem, bytes) in assets::shipped_workspaces() {
            let bundle: WorkspaceBundle =
                serde_json::from_slice(&bytes).unwrap_or_else(|err| panic!("{stem}: {err}"));
            assert_eq!(
                bundle.version, WORKSPACE_VERSION,
                "{stem}: a shipped bundle is the current version"
            );
            for pool in &bundle.shaders {
                let where_ = format!("{stem}: shader '{}'", pool.name);
                let spec = shader::parse_chain(&pool.source)
                    .unwrap_or_else(|err| panic!("{where_}: {err}"));
                assert!(
                    !spec.passes.is_empty(),
                    "{where_}: a program needs at least one pass"
                );
                for asset in &spec.assets {
                    if asset.is_cover() {
                        continue;
                    }
                    let carried = pool
                        .assets
                        .iter()
                        .find(|held| held.file == asset.file)
                        .unwrap_or_else(|| {
                            panic!("{where_}: declares {} and doesn't carry it", asset.file)
                        });
                    assert!(
                        carried.data.is_empty(),
                        "{where_}: {} is inline",
                        asset.file
                    );
                    let entry = bundle
                        .assets
                        .iter()
                        .find(|entry| entry.id == carried.asset)
                        .unwrap_or_else(|| {
                            panic!("{where_}: {} names no asset {}", asset.file, carried.asset)
                        });
                    let bytes = shipped_asset(&stem, entry)
                        .unwrap_or_else(|err| panic!("{where_}: {}: {err}", asset.file));
                    let image = image::load_from_memory(&bytes).unwrap_or_else(|err| {
                        panic!("{where_}: {} won't decode: {err}", asset.file)
                    });
                    assert!(
                        image.width() > 0 && image.height() > 0,
                        "{where_}: {} decoded to nothing",
                        asset.file
                    );
                }
            }

            let Some(post) = &bundle.post_shader else {
                continue;
            };
            let source = match post.name.as_deref() {
                Some(name) => bundle
                    .shaders
                    .iter()
                    .find(|entry| entry.name == name)
                    .map(|entry| entry.source.clone())
                    .unwrap_or_else(|| panic!("{stem}: overlay shader '{name}' isn't in the pool")),
                None => post.source.clone(),
            };
            if source.trim().is_empty() {
                continue;
            }
            assert!(
                shader::overlay(&source),
                "{stem}: the overlay shader covers the window; it needs `// @overlay` \
                 (and to actually leave the app readable)"
            );
        }
    }

    #[test]
    fn slugs_match_the_keys_the_locales_carry() {
        assert_eq!(shipped_slug("(Default)"), "default");
        assert_eq!(shipped_slug("Llama (WinAmp)"), "llama-winamp");
        assert_eq!(shipped_slug("CaTRoX"), "catrox");
        assert_eq!(shipped_slug("Foobar"), "foobar");
    }

    #[test]
    fn only_the_word_is_translated() {
        assert_eq!(display_title("Foobar"), "Foobar");
        assert_eq!(display_title("Phosphor"), "Phosphor");
        assert_eq!(display_title("Someone Else's Look"), "Someone Else's Look");
        assert_eq!(
            display_title("(Default)"),
            rox_i18n::t!("workspace-shipped-default")
        );
    }

    #[test]
    fn every_shipped_bundle_has_a_translated_blurb() {
        for entry in shipped() {
            let key = format!("workspace-shipped-{}-blurb", shipped_slug(&entry.name));
            assert!(
                rox_i18n::try_translate(&key).is_some(),
                "{} ships without {key}",
                entry.name
            );
        }
    }

    #[test]
    fn every_shipped_asset_matches_its_table() {
        for (stem, bytes) in assets::shipped_workspaces() {
            let bundle: WorkspaceBundle = serde_json::from_slice(&bytes).unwrap();
            for entry in &bundle.assets {
                shipped_asset(&stem, entry).unwrap_or_else(|err| panic!("{stem}: {err}"));
            }
        }
    }

    #[test]
    fn every_shipped_bundle_has_both_previews() {
        for (stem, _) in assets::shipped_workspaces() {
            for (mode, side) in [
                (palette::Mode::Dark, "dark"),
                (palette::Mode::Light, "light"),
            ] {
                assert!(
                    assets::workspace_preview(&stem, mode).is_some(),
                    "{stem} has no {side} preview"
                );
            }
        }
    }

    fn staged() -> (WorkspaceBundle, serde_json::Value) {
        let bundle: WorkspaceBundle =
            serde_json::from_str(include_str!("../tests/fixtures/staged-canvas.json")).unwrap();
        let canvas = staged_canvas(&bundle);
        (bundle, canvas)
    }

    fn staged_canvas(bundle: &WorkspaceBundle) -> serde_json::Value {
        assert_eq!(bundle.layouts.len(), 1);
        let center = &bundle.layouts[0].dump["center"];
        let groups = center["children"].as_array().expect("a stack");
        assert_eq!(groups.len(), 1, "one tab group fills the window");
        let panels = groups[0]["children"].as_array().expect("a tab group");
        assert_eq!(panels.len(), 1, "the tab group holds one panel");
        assert_eq!(panels[0]["panel_name"], crate::panels::canvas::PANEL_NAME);
        panels[0]["info"]["panel"].clone()
    }

    #[test]
    fn a_canvas_reads_every_item_as_a_kind_this_build_draws() {
        let (_, canvas) = staged();
        let state: rox_canvas::CanvasState = serde_json::from_value(canvas.clone()).unwrap();

        fn count(items: &serde_json::Value) -> usize {
            items.as_array().map_or(0, |items| {
                items
                    .iter()
                    .map(|item| 1 + count(&item["content"]["items"]))
                    .sum()
            })
        }
        let mut parsed = 0;
        state.walk(&mut |item, _| {
            parsed += 1;
            assert!(
                !matches!(item.content, rox_canvas::Content::Unknown(_)),
                "{} didn't parse",
                item.id
            );
        });
        assert_eq!(parsed, count(&canvas["items"]));
    }

    #[test]
    fn a_canvas_pools_a_beat_and_every_route_reads_the_pool() {
        let (bundle, canvas) = staged();
        let pooled: HashSet<u64> = bundle.signals.iter().map(|s| s.id).collect();

        assert!(
            bundle
                .signals
                .iter()
                .any(|s| matches!(s.source, rox_viz::signal::Source::Beat { .. }))
        );

        let routes: Vec<rox_viz::signal::Route> =
            serde_json::from_value(canvas["routes"].clone()).unwrap();
        assert!(!routes.is_empty());
        for route in &routes {
            assert!(
                route.time.is_some() || pooled.contains(&route.signal),
                "{} reads nothing",
                route.target
            );
        }
    }

    #[test]
    fn a_canvas_routes_reach_its_items_and_every_button_lights_up() {
        let (_, canvas) = staged();
        let state: rox_canvas::CanvasState = serde_json::from_value(canvas.clone()).unwrap();
        let routes: Vec<rox_viz::signal::Route> =
            serde_json::from_value(canvas["routes"].clone()).unwrap();

        for route in &routes {
            let (id, _) = route.target.rsplit_once('.').expect("item.property");
            assert!(state.find(id).is_some(), "{} names no item", route.target);
        }
        assert!(routes.iter().any(|route| route.time.is_some()));

        let mut buttons = 0;
        state.walk(&mut |item, _| {
            if item.action.is_empty() {
                return;
            }
            buttons += 1;
            assert!(
                crate::canvas::looks::worn(item),
                "{} shows no look under the pointer",
                item.id
            );
            swaps_in_every_case(item);
        });
        assert!(buttons > 0);
    }

    fn swaps_in_every_case(item: &rox_canvas::CanvasItem) {
        let swaps = |look: &Option<rox_canvas::Look>| {
            look.as_ref().is_some_and(|look| !look.asset.is_empty())
        };

        if swaps(&item.hover) || swaps(&item.pressed) {
            assert!(
                swaps(&item.hover) && swaps(&item.pressed),
                "{} swaps its picture for only one look",
                item.id
            );
            assert_eq!(item.hit, rox_canvas::Hit::Picture, "{}", item.id);
            for case in item.cases.iter().filter(|case| !case.asset.is_empty()) {
                assert!(
                    swaps(&case.hover) && swaps(&case.pressed),
                    "{} lights the wrong picture in {}",
                    item.id,
                    case.when
                );
            }
        }

        if let rox_canvas::Content::Group { items } = &item.content {
            for child in items.iter().filter(|child| child.action.is_empty()) {
                swaps_in_every_case(child);
            }
        }
    }

    #[test]
    fn a_canvas_weighs_under_every_warning_and_needs_nothing_installed() {
        let (bundle, _) = staged();
        let weight = crate::canvas::cost::heaviest(&bundle);

        assert!(
            crate::canvas::cost::warnings(&weight).is_empty(),
            "{}",
            crate::canvas::cost::tally(&weight)
        );
        assert!(bundle.requires.is_empty());
        assert!(required(&bundle).is_empty(), "{:?}", required(&bundle));
        assert_eq!(weight.cost.targets, 1);
    }

    #[test]
    fn a_look_whose_backdrop_names_a_renderer_lists_it_on_the_apply_card() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let bundle: WorkspaceBundle = serde_json::from_value(serde_json::json!({
            "version": WORKSPACE_VERSION,
            "name": "Ember Night",
            "backdrop_renderer": { "enabled": true, "owner": "plugin:ember" },
            "appearance": {},
        }))
        .unwrap();

        assert_eq!(required(&bundle), ["renderer/ember"]);

        let mut off = bundle.clone();
        if let Some(config) = off.backdrop_renderer.as_mut() {
            config.enabled = false;
        }
        assert!(required(&off).is_empty());

        off.requires = vec!["ember".into(), "plugin/tones".into()];
        assert_eq!(
            required(&off),
            ["plugin/tones"],
            "a plain id names no kind, so it names nothing"
        );
    }

    #[test]
    fn every_shipped_workspace_reads_and_writes_back_without_a_backdrop_renderer() {
        for (stem, bytes) in assets::shipped_workspaces() {
            let bundle: WorkspaceBundle =
                serde_json::from_slice(&bytes).unwrap_or_else(|err| panic!("{stem}: {err}"));
            assert!(bundle.backdrop_renderer.is_none(), "{stem}");

            let once = serde_json::to_string_pretty(&bundle).unwrap();
            assert!(!once.contains("backdrop_renderer"), "{stem}");
            let again: WorkspaceBundle = serde_json::from_str(&once).unwrap();
            assert_eq!(
                serde_json::to_string_pretty(&again).unwrap(),
                once,
                "{stem}"
            );
        }
    }

    #[test]
    fn a_canvas_fades_with_the_theme_as_one() {
        let (bundle, canvas) = staged();
        let ease = bundle
            .appearance
            .theme_ease
            .expect("the look sets a theme ease");
        assert!((350..=5000).contains(&ease), "a theme ease of {ease} ms");

        let state: rox_canvas::CanvasState = serde_json::from_value(canvas).unwrap();
        let mut themed = 0;
        state.walk(&mut |item, _| {
            if item.state != "app.theme" {
                return;
            }

            themed += 1;
            assert_eq!(item.ease, None, "{} fades on its own", item.id);
        });
        assert!(themed > 0);
    }

    #[test]
    fn a_canvas_pane_reaches_past_its_box_by_its_shadow() {
        let (_, canvas) = staged();
        let state: rox_canvas::CanvasState = serde_json::from_value(canvas).unwrap();

        let mut panes = 0;
        state.walk(&mut |item, _| {
            let rox_canvas::Content::Image { slice: Some(_), .. } = &item.content else {
                return;
            };

            panes += 1;
            let place = &item.place;
            assert_eq!(place.anchor, rox_canvas::Anchor::Center, "{}", item.id);
            assert_eq!(
                place.position.xy,
                [rox_canvas::Length::Units(0.); 2],
                "{}",
                item.id
            );
            assert_eq!(place.size[0], place.size[1], "{}", item.id);
            assert!(
                matches!(
                    place.size[0],
                    rox_canvas::Length::Mixed { stage, units } if stage == 1. && units > 0.
                ),
                "{} is sized {:?}",
                item.id,
                place.size[0]
            );
        });
        assert!(panes >= 4, "{panes} panes");
    }

    const WINDOWS: &[([f32; 2], &[&str])] = &[
        ([1100., 700.], &["wide"]),
        ([1440., 900.], &["wide"]),
        ([1600., 1000.], &["wide"]),
        ([1920., 1080.], &["wide"]),
        ([2560., 1440.], &["wide"]),
        ([1000., 1000.], &["wide", "tall"]),
        ([1100., 1000.], &["wide", "tall"]),
        ([900., 1200.], &["tall"]),
        ([1100., 1400.], &["tall"]),
        ([800., 1300.], &["tall"]),
    ];

    struct Laid {
        boxes: HashMap<String, [f32; 4]>,
        overruns: Vec<String>,
    }

    fn lay_out(
        state: &rox_canvas::CanvasState,
        window: [f32; 2],
        shape: &'static str,
        idle: bool,
    ) -> Laid {
        use crate::canvas::states;
        use rox_canvas::{Frame, Live, Viewport};

        let field = if idle { "empty" } else { "present" };
        let mut cases = states::Cases::new();
        cases.insert("canvas.shape", shape);
        for id in ["track.title", "track.artist", "track.album"] {
            cases.insert(id, field);
        }

        let viewport = Viewport {
            width: window[0],
            height: window[1],
        };
        let mut laid = Laid {
            boxes: HashMap::new(),
            overruns: Vec::new(),
        };

        let placed = |items: &[rox_canvas::CanvasItem]| -> Vec<rox_canvas::CanvasItem> {
            items
                .iter()
                .map(|item| {
                    states::placed(item, states::resolve(item, &cases, None).case).into_owned()
                })
                .collect()
        };
        let presence = |item: &rox_canvas::CanvasItem| {
            if states::resolve(item, &cases, None).visible {
                1.
            } else {
                0.
            }
        };

        let mut stack = vec![(
            state.items.clone(),
            placed(&state.items),
            vec![Frame::stage(&state.stage, viewport); state.items.len()],
        )];
        while let Some((originals, kids, frames)) = stack.pop() {
            for ((original, kid), frame) in originals.iter().zip(&kids).zip(&frames) {
                let Some(shown) = rox_canvas::project(
                    kid,
                    frame,
                    &state.camera,
                    viewport,
                    None,
                    true,
                    &Live::default(),
                ) else {
                    continue;
                };
                let [x0, y0] = shown.corners[0];
                let [x1, y1] = shown.corners[2];
                laid.boxes.insert(kid.id.clone(), [x0, y0, x1, y1]);

                let rox_canvas::Content::Group { items } = &original.content else {
                    continue;
                };
                let inner = placed(items);
                let group = rox_canvas::child_frame(kid, frame, &Live::default());
                let child_frames = rox_canvas::child_frames(kid, &group, &inner, presence);

                if let Some(how) = &kid.stack {
                    let entries = rox_canvas::stack::entries(how, &inner, group.size, presence);
                    let (cells, run) = rox_canvas::stack::cells(how, group.size, &entries);
                    let room = how.inner(group.size);
                    let (along, across) = (how.axis.along(), how.axis.across());

                    let past = cells.iter().zip(&entries).any(|(cell, entry)| {
                        entry.presence > 0.
                            && (cell.size[across] > room[across] + 16.5 || cell.at[along] < -0.5)
                    });
                    if run > room[along] + 0.5 || past {
                        laid.overruns
                            .push(format!("{} runs {run} in {room:?}: {cells:?}", kid.id));
                    }
                }

                stack.push((items.clone(), inner, child_frames));
            }
        }
        laid
    }

    fn staged_state() -> rox_canvas::CanvasState {
        let (_, canvas) = staged();
        serde_json::from_value(canvas).unwrap()
    }

    #[test]
    fn a_stacked_card_fits_its_glass_in_both_arrangements() {
        let state = staged_state();
        let card = state.find("card").expect("a card");
        let rox_canvas::Content::Group { items } = &card.content else {
            panic!("the card is a group");
        };
        assert!(items.iter().any(|child| child.id == "controls"));

        let inside = |inner: [f32; 4], outer: [f32; 4]| {
            inner[0] >= outer[0] - 0.5
                && inner[1] >= outer[1] - 0.5
                && inner[2] <= outer[2] + 0.5
                && inner[3] <= outer[3] + 0.5
        };

        for &(window, shapes) in WINDOWS {
            for &shape in shapes {
                for idle in [false, true] {
                    let laid = lay_out(&state, window, shape, idle);
                    let at = format!("at {window:?} {shape}{}", if idle { " idle" } else { "" });

                    let card_runs: Vec<&String> = laid
                        .overruns
                        .iter()
                        .filter(|overrun| {
                            ["card ", "controls ", "panes "]
                                .iter()
                                .any(|id| overrun.starts_with(id))
                        })
                        .collect();
                    assert!(card_runs.is_empty(), "{at}: {card_runs:?}");

                    let deck = laid.boxes["deck"];
                    for id in ["card", "controls", "cover-box", "seek", "buttons", "volume"] {
                        assert!(inside(laid.boxes[id], deck), "{at}: {id} leaves the deck");
                    }
                    let screen = [0., 0., window[0], window[1]];
                    for id in ["deck", "sheet"] {
                        assert!(
                            inside(laid.boxes[id], screen),
                            "{at}: {id} leaves the window"
                        );
                    }

                    let [x0, y0, x1, y1] = laid.boxes["cover-box"];
                    let cover = [x1 - x0, y1 - y0];
                    assert!((cover[0] - cover[1]).abs() < 0.01, "{at}: {cover:?}");
                    assert!(cover[0] >= 150., "{at}: the cover is {cover:?}");
                }
            }
        }
    }

    #[test]
    fn a_canvas_keeps_its_grids_apart() {
        let state = staged_state();
        let mut grids = Vec::new();
        state.walk(&mut |item, _| {
            if matches!(item.content, rox_canvas::Content::Grid { .. }) {
                grids.push(item.id.clone());
            }
        });
        assert!(grids.len() >= 6, "{grids:?}");

        for &(window, shapes) in WINDOWS {
            for &shape in shapes {
                let laid = lay_out(&state, window, shape, false);
                for (ix, a) in grids.iter().enumerate() {
                    for b in &grids[ix + 1..] {
                        let (p, q) = (laid.boxes[a], laid.boxes[b]);
                        let w = p[2].min(q[2]) - p[0].max(q[0]);
                        let h = p[3].min(q[3]) - p[1].max(q[1]);
                        assert!(
                            w <= 0.5 || h <= 0.5,
                            "at {window:?} {shape} {a} {p:?} overlaps {b} {q:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_canvas_moves_every_item_that_follows_the_shape() {
        let state = staged_state();
        let mut followers = 0;
        state.walk(&mut |item, _| {
            if item.state != "canvas.shape" {
                return;
            }

            followers += 1;
            assert!(
                item.cases
                    .iter()
                    .any(|case| case.when == "tall" && case.moves()),
                "{} follows the shape and doesn't move",
                item.id
            );
        });
        assert!(followers > 0);

        for id in ["panes", "deck", "sheet", "card", "controls", "cover-box"] {
            assert_eq!(
                state.find(id).map(|item| item.state.as_str()),
                Some("canvas.shape"),
                "{id}"
            );
        }
    }

    #[test]
    fn shipped_trust_collects_every_shader_a_bundle_carries() {
        let bundle = WorkspaceBundle {
            shaders: vec![NamedShader {
                name: "Grain".into(),
                source: "// the pool entry".into(),
                path: None,
                assets: Vec::new(),
            }],
            post_shader: Some(rox_core::settings::PostShaderConfig {
                enabled: true,
                source: "// the screen one".into(),
                ..Default::default()
            }),
            layouts: vec![rox_core::settings::NamedLayout {
                name: "one".into(),
                size: None,
                dump: serde_json::json!({
                    "panel_name": "StackPanel",
                    "children": [
                        {
                            "panel_name": "shader",
                            "info": { "panel": { "source": "// the shader panel" }},
                        },
                        {
                            "panel_name": "waveform",
                            "info": { "panel": {
                                "shader": { "source": "// the surface one" },
                            }},
                        },
                        { "panel_name": "queue", "info": { "panel": { "source": "" }}},
                    ],
                }),
            }],
            ..WorkspaceBundle::default()
        };

        let prints = bundle_fingerprints(&bundle);
        let expected: Vec<String> = [
            "// the pool entry",
            "// the screen one",
            "// the shader panel",
            "// the surface one",
        ]
        .into_iter()
        .map(shader::fingerprint)
        .collect();
        assert_eq!(prints.len(), expected.len(), "{prints:?}");
        for print in expected {
            assert!(prints.contains(&print), "{prints:?}");
        }

        trust_shipped_shaders();
    }

    #[test]
    fn the_review_lists_each_unapproved_shader_once() {
        let agreed = "// this one is already agreed to";
        let bundle = WorkspaceBundle {
            shaders: vec![
                NamedShader {
                    name: "Grain".into(),
                    source: "// grain".into(),
                    path: None,
                    assets: Vec::new(),
                },
                NamedShader {
                    name: "Bloom".into(),
                    source: "// bloom".into(),
                    path: None,
                    assets: Vec::new(),
                },
                NamedShader {
                    name: "Old".into(),
                    source: agreed.into(),
                    path: None,
                    assets: Vec::new(),
                },
            ],
            post_shader: Some(rox_core::settings::PostShaderConfig {
                enabled: true,
                name: Some("Grain".into()),
                source: "// a stale copy of grain".into(),
                ..Default::default()
            }),
            layouts: vec![rox_core::settings::NamedLayout {
                name: "one".into(),
                size: None,
                dump: serde_json::json!({
                    "panel_name": "StackPanel",
                    "children": [
                        {
                            "panel_name": "waveform",
                            "info": { "panel": { "shader": { "source": "// grain" }}},
                        },
                        {
                            "panel_name": "shader",
                            "info": { "panel": { "source": "// only in the dump" }},
                        },
                        { "panel_name": "queue", "info": { "panel": { "source": "" }}},
                    ],
                }),
            }],
            ..WorkspaceBundle::default()
        };

        settings::note_approved(&shader::fingerprint(agreed));
        let pending = unapproved_shaders(&bundle);
        let labels: Vec<&str> = pending.iter().map(|s| s.label.as_str()).collect();
        let hashed = shader::fingerprint("// only in the dump")[..8].to_string();
        assert_eq!(labels, ["Grain", "Bloom", hashed.as_str()], "{labels:?}");

        let line = apply_card(&bundle).shader_line().expect("a shader line");
        let expected_prefix = rox_i18n::t!(
            "workspace-apply-shader-count",
            count = 3u64,
            names = "Grain, Bloom, "
        );
        assert!(line.starts_with(expected_prefix.as_ref()), "{line}");

        for shader in &pending {
            settings::note_approved(&shader::fingerprint(&shader.source));
        }
        assert!(unapproved_shaders(&bundle).is_empty());
        assert!(apply_card(&bundle).shader_line().is_none());

        for source in ["// grain", "// bloom", "// only in the dump", agreed] {
            settings::forget_approved(&shader::fingerprint(source));
        }
        assert!(unapproved_shaders(&WorkspaceBundle::default()).is_empty());
    }

    #[test]
    fn a_canvas_shader_item_is_reviewed_like_a_panels() {
        use crate::panels::canvas::{CanvasConfig, state_of};
        use rox_canvas::{CanvasItem, CanvasState, Content};

        let source = "// only on a canvas's item";
        let item = CanvasItem {
            id: "glow".into(),
            content: Content::Shader {
                shader: serde_json::to_value(shader::PanelShader {
                    source: source.into(),
                    ..shader::PanelShader::default()
                })
                .expect("serializes"),
            },
            ..CanvasItem::default()
        };
        let config = CanvasConfig {
            canvas: CanvasState {
                items: vec![item],
                ..CanvasState::default()
            },
            ..CanvasConfig::default()
        };
        let dump = serde_json::json!({
            "panel_name": "StackPanel",
            "children": [serde_json::to_value(state_of(&config)).expect("serializes")],
        });
        let bundle = WorkspaceBundle {
            layouts: vec![rox_core::settings::NamedLayout {
                name: "staged".into(),
                size: None,
                dump,
            }],
            ..WorkspaceBundle::default()
        };

        let pending = unapproved_shaders(&bundle);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].source, source);
        assert!(wears_shaders(&bundle));

        let bare = without_shaders(&bundle);
        let canvas = &bare.layouts[0].dump["children"][0]["info"]["panel"];
        let config: CanvasConfig = serde_json::from_value(canvas.clone()).expect("parses");
        let parked = crate::canvas::shader::of(&config.canvas.items[0]).expect("a shader item");
        assert!(!parked.enabled);
        assert_eq!(parked.source, source);
        assert!(!wears_shaders(&bare));

        settings::note_approved(&shader::fingerprint(source));
        assert!(unapproved_shaders(&bundle).is_empty());
        settings::forget_approved(&shader::fingerprint(source));
    }

    #[test]
    fn an_agreed_look_still_says_it_wears_shaders() {
        let source = "// worn everywhere";
        let bundle = WorkspaceBundle {
            shaders: vec![NamedShader {
                name: "Lace".into(),
                source: source.into(),
                path: None,
                assets: Vec::new(),
            }],
            post_shader: Some(rox_core::settings::PostShaderConfig {
                enabled: true,
                name: Some("Lace".into()),
                ..Default::default()
            }),
            layouts: vec![rox_core::settings::NamedLayout {
                name: "one".into(),
                size: None,
                dump: serde_json::json!({
                    "panel_name": "waveform",
                    "info": { "panel": { "shader": { "name": "Lace" }}},
                }),
            }],
            ..WorkspaceBundle::default()
        };

        settings::note_approved(&shader::fingerprint(source));
        let card = apply_card(&bundle);
        assert!(card.shaders.is_empty(), "nothing left to agree to");
        assert!(card.wears_shaders);
        assert!(card.splits_apply(), "the dialog still offers both yeses");
        settings::forget_approved(&shader::fingerprint(source));

        assert!(!apply_card(&WorkspaceBundle::default()).splits_apply());
    }

    #[test]
    fn applying_without_shaders_parks_them_rather_than_dropping_them() {
        let bundle = WorkspaceBundle {
            shaders: vec![NamedShader {
                name: "Lace".into(),
                source: "// lace".into(),
                path: None,
                assets: Vec::new(),
            }],
            post_shader: Some(rox_core::settings::PostShaderConfig {
                enabled: true,
                name: Some("Lace".into()),
                ..Default::default()
            }),
            layouts: vec![rox_core::settings::NamedLayout {
                name: "one".into(),
                size: None,
                dump: serde_json::json!({
                    "panel_name": "StackPanel",
                    "children": [
                        {
                            "panel_name": "waveform",
                            "info": { "panel": { "shader": { "name": "Lace" }}},
                        },
                        {
                            "panel_name": "shader",
                            "info": { "panel": { "source": "// its own" }},
                        },
                    ],
                }),
            }],
            panel_presets: vec![rox_core::settings::PanelPreset {
                name: "Scope".into(),
                panel: serde_json::json!({
                    "panel_name": "spectrum",
                    "info": { "panel": { "shader": { "source": "// a preset's own" }}},
                }),
            }],
            ..WorkspaceBundle::default()
        };

        assert!(
            unapproved_shaders(&bundle)
                .iter()
                .any(|pending| pending.source == "// a preset's own")
        );

        let bare = without_shaders(&bundle);
        assert!(!wears_shaders(&bare));
        let preset = &bare.panel_presets[0].panel["info"]["panel"]["shader"];
        assert_eq!(preset["enabled"], false);
        assert_eq!(preset["source"], "// a preset's own");
        let post = bare.post_shader.as_ref().expect("the overlay travels");
        assert!(!post.enabled);
        assert_eq!(post.name.as_deref(), Some("Lace"));
        assert_eq!(bare.shaders.len(), 1, "the pool travels either way");
        assert_eq!(bare.shaders[0].source, "// lace");
        assert_eq!(bare.layouts.len(), 1);
        let panels = bare.layouts[0].dump["children"]
            .as_array()
            .expect("children");
        assert_eq!(panels.len(), 2);
        let worn = &panels[0]["info"]["panel"]["shader"];
        assert_eq!(worn["enabled"], false);
        assert_eq!(worn["name"], "Lace", "the panel still knows what it wore");
        let own = &panels[1]["info"]["panel"];
        assert_eq!(own["enabled"], false);
        assert_eq!(own["source"], "// its own");
        assert!(wears_shaders(&bundle), "the original is left alone");
    }

    #[test]
    fn assets_are_data_and_never_ask_for_approval() {
        let source = "// @asset plate: plate.png";
        let bundle = |assets: Vec<rox_core::settings::ShaderAsset>| WorkspaceBundle {
            shaders: vec![NamedShader {
                name: "Serpent".into(),
                source: source.into(),
                path: None,
                assets,
            }],
            ..WorkspaceBundle::default()
        };

        settings::note_approved(&shader::fingerprint(source));
        let bare = bundle(Vec::new());
        let plated = bundle(vec![rox_core::settings::ShaderAsset {
            file: "plate.png".into(),
            asset: "serpent-plate".into(),
            data: String::new(),
        }]);
        assert!(unapproved_shaders(&plated).is_empty(), "a plate isn't code");
        assert_eq!(
            bundle_fingerprints(&bare),
            bundle_fingerprints(&plated),
            "the same source hashes the same however it's dressed"
        );

        settings::forget_approved(&shader::fingerprint(source));
        let pending = unapproved_shaders(&plated);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].label, "Serpent");
    }

    #[test]
    fn a_card_reads_out_as_a_byline() {
        let mut bundle = named_bundle("Nightfall");
        bundle.meta.author = "Nova".into();
        bundle.meta.version = "2.1".into();
        bundle.meta.description = "Warm and quiet.".into();
        let card = apply_card(&bundle);
        assert_eq!(card.name, "Nightfall");
        let expected_byline = format!(
            "{}, {}",
            rox_i18n::t!("workspace-byline-author", author = "Nova"),
            rox_i18n::t!("workspace-byline-version", version = "2.1")
        );
        assert_eq!(
            card.byline.as_ref().map(|line| line.as_ref()),
            Some(expected_byline.as_str())
        );
        assert_eq!(
            card.description.as_ref().map(|line| line.as_ref()),
            Some("Warm and quiet.")
        );

        let plain = apply_card(&named_bundle("Plain"));
        assert!(plain.byline.is_none());
        assert!(plain.description.is_none());
    }

    #[test]
    fn the_confirm_names_the_screen_shader_a_look_wears() {
        let mut bundle = named_bundle("Inked");
        bundle.shaders = vec![NamedShader {
            name: "Dither".into(),
            source: "// dither".into(),
            path: None,
            assets: Vec::new(),
        }];
        bundle.post_shader = Some(rox_core::settings::PostShaderConfig {
            enabled: true,
            name: Some("Dither".into()),
            ..Default::default()
        });
        let line = apply_card(&bundle).screen_shader.expect("a shader line");
        assert!(line.contains("Dither"), "{line}");

        bundle.post_shader = Some(rox_core::settings::PostShaderConfig {
            enabled: true,
            source: "// inline".into(),
            ..Default::default()
        });
        assert!(apply_card(&bundle).screen_shader.is_some());

        bundle.post_shader = Some(rox_core::settings::PostShaderConfig {
            enabled: false,
            name: Some("Dither".into()),
            ..Default::default()
        });
        assert!(apply_card(&bundle).screen_shader.is_none());
        bundle.post_shader = Some(rox_core::settings::PostShaderConfig {
            enabled: true,
            name: Some("Gone".into()),
            ..Default::default()
        });
        assert!(apply_card(&bundle).screen_shader.is_none());
        bundle.post_shader = None;
        assert!(apply_card(&bundle).screen_shader.is_none());
    }

    #[test]
    fn a_save_over_a_workspace_keeps_its_card() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "card");
        let mut first = named_bundle("Nightfall");
        first.meta.author = "Nova".into();
        first.meta.description = "Warm and quiet.".into();
        first.meta.created = "2026-01-02".into();
        first.meta.updated = "2026-01-02".into();
        store_in(&dir, &first, None);

        let again = snapshot_in(&dir, "Nightfall", &Settings::default());
        assert_eq!(again.meta.author, "Nova");
        assert_eq!(again.meta.description, "Warm and quiet.");
        assert_eq!(again.meta.created, "2026-01-02", "the first day survives");
        assert_ne!(again.meta.updated, "2026-01-02", "today stamps updated");

        let mut mine = Settings::default();
        mine.look.bundle.meta.author = "Juniper".into();
        assert_eq!(snapshot_in(&dir, "Nightfall", &mine).meta.author, "Juniper");

        let fresh = snapshot_in(&dir, "Daybreak", &Settings::default());
        assert!(fresh.meta.author.is_empty());
        assert_eq!(fresh.meta.created, fresh.meta.updated);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_authors_reads_the_cards_that_name_somebody() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "authors");
        let mut signed = named_bundle("Nightfall");
        signed.meta.author = "Nova".into();
        store_in(&dir, &signed, None);
        store_in(&dir, &named_bundle("Plain"), None);

        let authors = saved_authors_in(&dir);
        assert_eq!(authors.get("Nightfall").map(String::as_str), Some("Nova"));
        assert!(!authors.contains_key("Plain"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn presets_elsewhere_skips_the_live_workspace_and_inlines_pool_names() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "elsewhere");
        let lyrics = |name: &str, shader: serde_json::Value| settings::PanelPreset {
            name: name.into(),
            panel: serde_json::json!({
                "panel_name": "lyrics",
                "children": [],
                "info": { "panel": { "shader": shader } },
            }),
        };

        let mut live = named_bundle("Daylight");
        live.panel_presets
            .push(lyrics("Mine", serde_json::json!({ "enabled": true })));
        store_in(&dir, &live, None);

        let mut other = named_bundle("Nightfall");
        other.shaders.push(NamedShader {
            name: "Grain".into(),
            source: "grain text".into(),
            ..Default::default()
        });
        other.panel_presets.push(lyrics(
            "Glow",
            serde_json::json!({ "enabled": true, "name": "Grain" }),
        ));
        other.panel_presets.push(settings::PanelPreset {
            name: "Scope".into(),
            panel: serde_json::json!({ "panel_name": "spectrum" }),
        });
        store_in(&dir, &other, None);

        let entries = presets_elsewhere_in(&dir, "Daylight", "lyrics");
        assert_eq!(entries.len(), 1, "the live bundle and other kinds stay out");
        assert_eq!(entries[0].scope, PresetScope::Other("Nightfall".into()));
        assert_eq!(entries[0].preset.name, "Glow");

        let shader = &entries[0].preset.panel["info"]["panel"]["shader"];
        assert_eq!(shader["source"], "grain text");
        assert!(shader.get("name").is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn relink_takes_only_a_file_that_still_matches() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "relink");
        let dir = root.join("Nightfall");
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(dir.join("Grain.wgsl"), "// grain\n").unwrap();
        std::fs::write(dir.join("Bloom.wgsl"), "// something else").unwrap();

        let mut pool = vec![
            NamedShader {
                name: "Grain".into(),
                source: "// grain".into(),
                path: None,
                assets: Vec::new(),
            },
            NamedShader {
                name: "Bloom".into(),
                source: "// bloom".into(),
                path: None,
                assets: Vec::new(),
            },
            NamedShader {
                name: "Gone".into(),
                source: "// gone".into(),
                path: None,
                assets: Vec::new(),
            },
        ];
        assert!(relink_ejected_in(&root, "Nightfall", &mut pool));
        assert_eq!(pool[0].path, Some(dir.join("Grain.wgsl")));
        assert!(pool[1].path.is_none(), "a drifted file is not the entry");
        assert!(pool[2].path.is_none(), "no file, no bookmark");

        assert!(!relink_ejected_in(&root, "Nightfall", &mut pool[..1]));
        let mut elsewhere = vec![pool[0].clone()];
        elsewhere[0].path = None;
        assert!(!relink_ejected_in(&root, "Daybreak", &mut elsewhere));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unique_name_counts_up_past_collisions() {
        let taken: HashSet<&str> = ["Neon", "Neon (2)"].into_iter().collect();
        assert_eq!(unique_name("Fresh", |c| taken.contains(c)), "Fresh");
        assert_eq!(unique_name("Neon", |c| taken.contains(c)), "Neon (3)");
    }

    #[test]
    fn file_name_folds_what_a_filename_cant_hold() {
        assert_eq!(file_name("Nightfall"), "Nightfall.roxw");
        assert_eq!(file_name("Drum & Bass / Neuro"), "Drum & Bass   Neuro.roxw");
        assert_eq!(file_name("  padded  "), "padded.roxw");
        assert_eq!(file_name(".hidden"), "hidden.roxw");
        assert_eq!(file_name("..."), "workspace.roxw");
        assert_eq!(file_name(""), "workspace.roxw");
    }

    #[test]
    fn store_lists_and_resolves_by_name() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "store");
        assert!(store_in(&dir, &named_bundle("Nightfall"), None));

        let list = saved_in(&dir);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Nightfall");
        assert!(!list[0].builtin);
        let archive = dir.join("Nightfall.roxw");
        assert_eq!(list[0].path.as_deref(), Some(archive.as_path()));

        let (back, origin) = resolve_in(&dir, "Nightfall").expect("stored bundle resolves");
        assert_eq!(back.name, "Nightfall");
        assert_eq!(back.version, WORKSPACE_VERSION);
        assert_eq!(origin, Origin::Saved(archive.clone()));
        assert!(roxw::read_bundle(&archive).is_ok(), "an archive");

        remove_in(&dir, "Nightfall");
        assert!(saved_in(&dir).is_empty());
        remove_in(&dir, "Nightfall");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_lists_roxw_files_by_name() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "list");
        for name in ["Zephyr", "Alpha", "Mid"] {
            store_in(&dir, &named_bundle(name), None);
        }
        std::fs::write(dir.join("notes.txt"), "not a bundle").unwrap();
        std::fs::write(dir.join("Old.json"), "{}").unwrap();
        std::fs::create_dir(dir.join("nested")).unwrap();
        std::fs::create_dir(dir.join(V1_BACKUP)).unwrap();

        let names: Vec<String> = saved_in(&dir).into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["Alpha", "Mid", "Zephyr"]);

        let _ = std::fs::remove_dir_all(&dir);
        assert!(saved_in(&dir).is_empty());
    }

    #[test]
    fn resolve_prefers_saved_over_shipped() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "resolve");
        let shipped_name = shipped()
            .first()
            .map(|e| e.name.clone())
            .expect("a workspace ships");

        let (built_in, origin) = resolve_in(&dir, &shipped_name).expect("shipped resolves");
        assert_eq!(built_in.name, shipped_name);
        assert!(matches!(origin, Origin::Shipped(_)));

        let mut mine = named_bundle(&shipped_name);
        mine.palette_dark.insert("accent".into(), "#336699".into());
        store_in(&dir, &mine, None);
        let (shadowed, _) = resolve_in(&dir, &shipped_name).expect("saved shadows shipped");
        assert_eq!(
            shadowed.palette_dark.get("accent").map(String::as_str),
            Some("#336699")
        );

        assert!(resolve_in(&dir, "does-not-exist").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn all_appends_user_bundles_after_shipped() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "all");
        std::fs::write(dir.join("Mine.roxw"), b"").unwrap();

        let list = all_in(&dir);
        let cut = list.iter().position(|e| !e.builtin).unwrap_or(list.len());
        assert!(list[..cut].iter().all(|e| e.builtin));
        assert!(list[cut..].iter().all(|e| !e.builtin));
        assert_eq!(list.last().map(|e| e.name.as_str()), Some("Mine"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_import_names_from_stem_and_dedupes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "import");
        let path = dir.join("Nightfall.json");
        std::fs::write(&path, serde_json::to_string(&v1_bundle("")).unwrap()).unwrap();

        let tmp = tempfile::tempdir().unwrap();
        let empty = scratch(&tmp, "import-empty");
        let bundle = import_file_in(&empty, &path).expect("nameless bundle reads");
        assert_eq!(bundle.name, "Nightfall");
        assert!(empty.join("Nightfall.roxw").is_file());

        let deduped = import_file_in(&empty, &path).expect("bundle reads");
        assert_eq!(deduped.name, "Nightfall (2)");
        assert!(empty.join("Nightfall (2).roxw").is_file());

        let again = import_file_in(&empty, &empty.join("Nightfall.roxw")).expect("archive reads");
        assert_eq!(again.name, "Nightfall (3)");

        std::fs::write(dir.join("notes.txt"), "not a workspace").unwrap();
        assert!(import_file_in(&empty, &dir.join("notes.txt")).is_err());

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn an_import_refuses_a_newer_format() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "newer");
        let mut future = named_bundle("Future");
        future.version = WORKSPACE_VERSION + 1;

        let json = dir.join("Future.json");
        std::fs::write(&json, serde_json::to_string(&future).unwrap()).unwrap();
        assert!(import_file_in(&dir, &json).is_err());

        let archive = dir.join("Future.roxw");
        std::fs::write(&archive, serde_json::to_string(&future).unwrap()).unwrap();
        assert!(import_file_in(&dir, &archive).is_err());

        assert_eq!(saved_in(&dir).len(), 1);
        assert!(resolve_in(&dir, "Future").is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn versioned(dir: &Path, file: &str, name: &str, version: &str) -> PathBuf {
        let mut bundle = named_bundle(name);
        bundle.meta.version = version.to_string();

        let path = dir.join(file);
        roxw::write(&path, &bundle, dir).unwrap();
        path
    }

    #[test]
    fn a_replace_keeps_the_recorded_file_and_its_name() {
        let tmp = tempfile::tempdir().unwrap();
        let saved = scratch(&tmp, "replace-saved");
        let incoming = scratch(&tmp, "replace-incoming");
        let stored = versioned(&saved, "Catalog Look.roxw", "Catalog Look", "1");

        let download = versioned(&incoming, "download-0.roxw", "Renamed Look", "2");
        let bundle = replace_file(&download, &stored).unwrap();
        assert_eq!(bundle.name, "Catalog Look");

        let names: Vec<String> = saved_in(&saved).into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["Catalog Look"]);

        let read = roxw::read_bundle(&stored).unwrap();
        assert_eq!(read.name, "Catalog Look");
        assert_eq!(read.meta.version, "2");

        let _ = std::fs::remove_dir_all(&saved);
        let _ = std::fs::remove_dir_all(&incoming);
    }

    #[test]
    fn a_replace_whose_name_inside_points_elsewhere_takes_the_file_stem() {
        let tmp = tempfile::tempdir().unwrap();
        let saved = scratch(&tmp, "replace-stem");
        let incoming = scratch(&tmp, "replace-stem-incoming");

        let stored = versioned(&saved, "Mine.roxw", "Catalog Look", "1");
        let download = versioned(&incoming, "download-0.roxw", "Catalog Look", "2");

        assert_eq!(replace_file(&download, &stored).unwrap().name, "Mine");
        assert_eq!(roxw::read_bundle(&stored).unwrap().meta.version, "2");

        let _ = std::fs::remove_dir_all(&saved);
        let _ = std::fs::remove_dir_all(&incoming);
    }

    #[test]
    fn a_replace_that_fails_its_check_leaves_the_old_file_as_it_was() {
        let tmp = tempfile::tempdir().unwrap();
        let saved = scratch(&tmp, "replace-fail");
        let incoming = scratch(&tmp, "replace-fail-incoming");
        let stored = versioned(&saved, "Catalog Look.roxw", "Catalog Look", "1");
        let before = std::fs::read(&stored).unwrap();

        let junk = incoming.join("download-0.roxw");
        std::fs::write(&junk, b"not a zip at all").unwrap();

        let object = incoming.join("download-1.roxw");
        let lamp = rox_core::settings::roxo::ObjectBundle {
            name: "Lamp".to_string(),
            ..Default::default()
        };
        rox_core::settings::roxo::write(&object, &lamp, &[]).unwrap();

        for download in [&junk, &object] {
            assert!(replace_file(download, &stored).is_err(), "{download:?}");
            assert_eq!(std::fs::read(&stored).unwrap(), before);
        }

        let left: Vec<_> = std::fs::read_dir(&saved).unwrap().flatten().collect();
        assert_eq!(left.len(), 1);

        let _ = std::fs::remove_dir_all(&saved);
        let _ = std::fs::remove_dir_all(&incoming);
    }

    #[test]
    fn keep_both_stores_a_deduped_copy_and_leaves_the_old_file() {
        let tmp = tempfile::tempdir().unwrap();
        let saved = scratch(&tmp, "keep-both");
        let incoming = scratch(&tmp, "keep-both-incoming");
        let stored = versioned(&saved, "Catalog Look.roxw", "Catalog Look", "1");
        let before = std::fs::read(&stored).unwrap();

        let download = versioned(&incoming, "download-0.roxw", "Catalog Look", "2");
        let bundle = import_file_in(&saved, &download).unwrap();
        assert_eq!(bundle.name, "Catalog Look (2)");

        assert_eq!(std::fs::read(&stored).unwrap(), before);
        let kept = roxw::read_bundle(&saved.join("Catalog Look (2).roxw")).unwrap();
        assert_eq!(kept.meta.version, "2");

        let _ = std::fs::remove_dir_all(&saved);
        let _ = std::fs::remove_dir_all(&incoming);
    }

    fn v1_bundle(name: &str) -> WorkspaceBundle {
        WorkspaceBundle {
            version: 1,
            ..named_bundle(name)
        }
    }

    fn plated_v1(name: &str, bytes: &[u8]) -> serde_json::Value {
        use base64::Engine as _;

        serde_json::json!({
            "version": 1,
            "name": name,
            "shaders": [{
                "name": "Lace",
                "source": "// @asset frame: frame.png",
                "assets": [{
                    "file": "frame.png",
                    "data": base64::engine::general_purpose::STANDARD.encode(bytes),
                }],
            }],
        })
    }

    #[test]
    fn a_v1_json_imports_with_its_images() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "import-v1");
        let into = scratch(&tmp, "import-v1-into");
        let json = dir.join("Lacework.json");
        std::fs::write(&json, plated_v1("Lacework", b"a frame").to_string()).unwrap();

        let bundle = import_file_in(&into, &json).expect("a version 1 export imports");
        assert_eq!(bundle.version, WORKSPACE_VERSION);
        assert_eq!(bundle.assets.len(), 1);
        let asset = &bundle.assets[0];
        assert_eq!(bundle.shaders[0].assets[0].asset, asset.id);

        let archive = into.join("Lacework.roxw");
        let (stored, origin) = resolve_in(&into, "Lacework").expect("stored");
        assert_eq!(origin, Origin::Saved(archive.clone()));
        assert!(stored.shaders[0].assets[0].data.is_empty());
        assert_eq!(
            roxw::read_asset(&archive, &stored, &asset.id).unwrap(),
            b"a frame"
        );

        let staged = into.join("staged");
        stage_in(&staged, &stored, &origin).expect("stages");
        assert_eq!(std::fs::read(staged.join(&asset.file)).unwrap(), b"a frame");

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&into);
    }

    // Critters as 1.36.2 (c4cb69a1) shipped it, with every appearance field its writer puts there.
    const WRITTEN_BY_1_36_2: &str = include_str!("../tests/fixtures/workspace-1.36.2.json");

    #[test]
    fn a_bundle_1_36_2_wrote_imports_and_converts() {
        use base64::Engine as _;

        // Renamed, or the shipped Critters takes the name.
        let mut source: serde_json::Value = serde_json::from_str(WRITTEN_BY_1_36_2).unwrap();
        assert_eq!(source["version"], 1);
        source["name"] = "Etching".into();
        let plate = base64::engine::general_purpose::STANDARD
            .decode(source["shaders"][2]["assets"][0]["data"].as_str().unwrap())
            .unwrap();

        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "import-1362");
        let into = scratch(&tmp, "import-1362-into");
        let json = dir.join("Etching.json");
        std::fs::write(&json, source.to_string()).unwrap();

        let imported = import_file_in(&into, &json).expect("a 1.36.2 export imports");
        let (stored, _) = resolve_in(&into, "Etching").expect("stored");
        assert_eq!(
            serde_json::to_value(&stored).unwrap(),
            serde_json::to_value(&imported).unwrap()
        );

        assert_eq!(stored.version, WORKSPACE_VERSION);
        assert_eq!(stored.name, "Etching");
        assert_eq!(stored.meta.author, "zealsprince");
        assert_eq!(
            serde_json::to_value(&stored.palette_dark).unwrap(),
            source["palette_dark"]
        );
        let layouts: Vec<(&str, &serde_json::Value)> = stored
            .layouts
            .iter()
            .map(|layout| (layout.name.as_str(), &layout.dump))
            .collect();
        let wanted: Vec<(&str, &serde_json::Value)> = source["layouts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|layout| (layout["name"].as_str().unwrap(), &layout["dump"]))
            .collect();
        assert_eq!(layouts, wanted);
        assert_eq!(
            stored.signals.len(),
            source["signals"].as_array().unwrap().len()
        );
        assert_eq!(
            stored.post_shader.as_ref().unwrap().name.as_deref(),
            source["post_shader"]["name"].as_str()
        );
        assert!(stored.appearance.keep_theme && stored.appearance.hide_menubar);
        assert!(!stored.appearance.os_decorations);

        let lace = stored.shaders.iter().find(|s| s.name == "Lace").unwrap();
        assert!(lace.assets[0].data.is_empty());
        assert_eq!(
            roxw::read_asset(&into.join("Etching.roxw"), &stored, &lace.assets[0].asset).unwrap(),
            plate
        );

        migrate_v1_files_in(&dir);
        let (migrated, _) = resolve_in(&dir, "Etching").expect("converted in place");
        assert_eq!(
            serde_json::to_value(&migrated).unwrap(),
            serde_json::to_value(&stored).unwrap()
        );
        assert!(dir.join(V1_BACKUP).join("Etching.json").is_file());

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&into);
    }

    #[test]
    fn a_card_edit_keeps_the_files_of_a_workspace_that_isnt_live() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "card-files");
        let json = dir.join("Lacework.json");
        std::fs::write(&json, plated_v1("Lacework", b"a frame").to_string()).unwrap();
        import_file_in(&dir, &json).unwrap();

        let (mut bundle, _) = resolve_in(&dir, "Lacework").unwrap();
        bundle.meta.author = "Nova".into();
        let tmp = tempfile::tempdir().unwrap();
        let live = scratch(&tmp, "card-files-live");
        assert!(
            store_in(&dir, &bundle, Some(&live)),
            "the old archive has the file"
        );

        let (back, _) = resolve_in(&dir, "Lacework").unwrap();
        assert_eq!(back.meta.author, "Nova");
        let id = &back.assets[0].id;
        assert_eq!(
            roxw::read_asset(&dir.join("Lacework.roxw"), &back, id).unwrap(),
            b"a frame"
        );

        let mut orphan = back.clone();
        orphan.assets[0].sha256 = "00".repeat(32);
        assert!(!store_in(&dir, &orphan, Some(&live)));
        assert!(resolve_in(&dir, "Lacework").is_some());

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&live);
    }

    #[test]
    fn the_folder_migration_converts_once_and_keeps_the_json() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "migrate-v1");
        let json = dir.join("Lacework.json");
        let text = plated_v1("Lacework", b"a frame").to_string();
        std::fs::write(&json, &text).unwrap();
        std::fs::write(
            dir.join("Plain.json"),
            serde_json::to_string(&v1_bundle("")).unwrap(),
        )
        .unwrap();

        migrate_v1_files_in(&dir);

        let names: Vec<String> = saved_in(&dir).into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["Lacework", "Plain"]);
        assert!(!json.exists());
        assert_eq!(
            std::fs::read_to_string(dir.join(V1_BACKUP).join("Lacework.json")).unwrap(),
            text
        );
        assert!(dir.join(V1_BACKUP).join("Plain.json").is_file());

        let (bundle, _) = resolve_in(&dir, "Lacework").unwrap();
        let id = &bundle.assets[0].id;
        assert_eq!(
            roxw::read_asset(&dir.join("Lacework.roxw"), &bundle, id).unwrap(),
            b"a frame"
        );

        let before = std::fs::read(dir.join("Lacework.roxw")).unwrap();
        migrate_v1_files_in(&dir);
        assert_eq!(std::fs::read(dir.join("Lacework.roxw")).unwrap(), before);
        assert_eq!(saved_in(&dir).len(), 2);

        std::fs::write(&json, &text).unwrap();
        migrate_v1_files_in(&dir);
        assert_eq!(saved_in(&dir).len(), 2);
        assert!(!json.exists());
        assert!(dir.join(V1_BACKUP).join("Lacework (2).json").is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_filename_collision_survives_the_migration() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "migrate-v1-collide");
        let mut theirs = named_bundle("Nightfall");
        theirs
            .palette_dark
            .insert("accent".into(), "#111111".into());
        store_in(&dir, &theirs, None);

        let mut mine = v1_bundle("Nightfall");
        mine.palette_dark.insert("accent".into(), "#222222".into());
        std::fs::write(
            dir.join("Nightfall.json"),
            serde_json::to_string(&mine).unwrap(),
        )
        .unwrap();

        migrate_v1_files_in(&dir);

        let names: Vec<String> = saved_in(&dir).into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["Nightfall", "Nightfall (2)"]);
        let accent = |name: &str| {
            resolve_in(&dir, name)
                .unwrap()
                .0
                .palette_dark
                .get("accent")
                .cloned()
        };
        assert_eq!(accent("Nightfall").as_deref(), Some("#111111"));
        assert_eq!(accent("Nightfall (2)").as_deref(), Some("#222222"));
        assert!(dir.join(V1_BACKUP).join("Nightfall.json").is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn applying_a_workspace_swaps_its_files_in() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "apply-files");
        let json = dir.join("Lacework.json");
        std::fs::write(&json, plated_v1("Lacework", b"a frame").to_string()).unwrap();
        import_file_in(&dir, &json).unwrap();
        let (bundle, origin) = resolve_in(&dir, "Lacework").unwrap();

        let live = dir.join("assets");
        std::fs::create_dir_all(&live).unwrap();
        std::fs::write(live.join("old.png"), b"the last look").unwrap();
        let staged = dir.join("assets.incoming");
        let mut table = None;
        swap_in_files_with(&staged, &bundle, &origin, |from, assets| {
            std::fs::remove_dir_all(&live).unwrap();
            std::fs::rename(from, &live).unwrap();
            table = Some(assets);
            Ok(())
        })
        .expect("swaps");

        assert_eq!(table.as_deref(), Some(bundle.assets.as_slice()));
        assert!(!live.join("old.png").exists());
        assert_eq!(
            std::fs::read(live.join(&bundle.assets[0].file)).unwrap(),
            b"a frame"
        );

        let mut broken = bundle.clone();
        broken.assets[0].sha256 = "00".repeat(32);
        let failed = swap_in_files_with(&staged, &broken, &origin, |_, _| {
            panic!("a failed stage never swaps")
        });
        assert!(failed.is_err());
        assert!(!staged.exists());

        let (critters, origin) = resolve_in(&dir, "Critters").expect("Critters ships");
        assert_eq!(origin, Origin::Shipped("Critters".into()));
        assert!(!critters.assets.is_empty());
        stage_in(&staged, &critters, &origin).expect("stages");
        for asset in &critters.assets {
            let (bytes, sha256) = asset_store::sha256_file(&staged.join(&asset.file)).unwrap();
            assert_eq!(
                (bytes, sha256.as_str()),
                (asset.bytes, asset.sha256.as_str())
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrate_skips_a_name_already_on_disk() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "migrate");
        let mut first = named_bundle("Nightfall");
        first.palette_dark.insert("accent".into(), "#111111".into());
        migrate_saved_in(&dir, first);

        let mut second = named_bundle("Nightfall");
        second
            .palette_dark
            .insert("accent".into(), "#222222".into());
        migrate_saved_in(&dir, second);

        assert_eq!(saved_in(&dir).len(), 1);
        let (kept, _) = resolve_in(&dir, "Nightfall").expect("bundle resolves");
        assert_eq!(
            kept.palette_dark.get("accent").map(String::as_str),
            Some("#111111")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrate_keeps_both_sides_of_a_filename_collision() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "collide");
        let mut first = named_bundle("Live/Studio");
        first.palette_dark.insert("accent".into(), "#111111".into());
        let mut second = named_bundle("Live Studio");
        second
            .palette_dark
            .insert("accent".into(), "#222222".into());
        assert_eq!(file_name(&first.name), file_name(&second.name));

        migrate_saved_in(&dir, first);
        migrate_saved_in(&dir, second);

        let names: Vec<String> = saved_in(&dir).into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["Live Studio", "Live Studio (2)"]);
        assert_eq!(
            resolve_in(&dir, "Live Studio")
                .unwrap()
                .0
                .palette_dark
                .get("accent")
                .map(String::as_str),
            Some("#111111")
        );
        assert_eq!(
            resolve_in(&dir, "Live Studio (2)")
                .unwrap()
                .0
                .palette_dark
                .get("accent")
                .map(String::as_str),
            Some("#222222")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_look_an_apply_replaces_is_kept_and_taken_back_once() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "previous");
        let assets = dir.join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        std::fs::write(assets.join("plate.png"), b"a plate").unwrap();

        let mut s = Settings::default();
        s.look.bundle.name = "Nightfall".into();
        s.look.bundle.meta.updated = "2026-01-02".into();
        s.look
            .bundle
            .palette_dark
            .insert("accent".into(), "#336699".into());
        s.look.bundle.assets = vec![Asset {
            id: "plate".into(),
            file: "plate.png".into(),
            sha256: asset_store::sha256_hex(b"a plate"),
            bytes: 7,
            ..Asset::default()
        }];

        let path = dir.join(PREVIOUS_FILE);
        assert_eq!(
            keep_previous_in(&path, &s, &assets).as_deref(),
            Some("Nightfall")
        );

        let (kept, aside) = take_previous_in(&path).expect("a look is kept");
        assert!(!path.exists(), "taken once");
        assert_eq!(kept.name, "Nightfall");
        assert_eq!(kept.meta.updated, "2026-01-02", "the card isn't restamped");
        assert_eq!(
            kept.palette_dark.get("accent").map(String::as_str),
            Some("#336699")
        );
        assert_eq!(
            roxw::read_asset(&aside, &kept, "plate").unwrap(),
            b"a plate"
        );
        assert!(take_previous_in(&path).is_none());

        std::fs::write(&path, b"an older copy").unwrap();
        std::fs::remove_file(assets.join("plate.png")).unwrap();
        assert!(keep_previous_in(&path, &s, &assets).is_none());
        assert!(!path.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_very_large_look_is_not_kept_to_restore() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "previous-large");
        let mut s = Settings::default();
        s.look.bundle.name = "Huge".into();
        s.look.bundle.assets = vec![Asset {
            id: "film".into(),
            file: "film.png".into(),
            bytes: PREVIOUS_MAX + 1,
            ..Asset::default()
        }];

        let path = dir.join(PREVIOUS_FILE);
        std::fs::write(&path, b"an older copy").unwrap();
        assert!(keep_previous_in(&path, &s, &dir).is_none());
        assert!(!path.exists(), "the older copy goes too");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_live_watch_skips_its_own_write() {
        let text = r##"{"bundle":{"palette_dark":{"accent":"#112233"}}}"##;

        assert!(matches!(read_live(text, |_| true), LiveChange::Own(_)));
        match read_live(text, |_| false) {
            LiveChange::Edited(look) => assert_eq!(
                look.bundle.palette_dark.get("accent").map(String::as_str),
                Some("#112233")
            ),
            _ => panic!("an outside edit should re-apply"),
        }
    }

    #[test]
    fn the_live_watch_leaves_a_half_saved_or_newer_file_alone() {
        let half = r##"{"bundle":{"palette_dark":{"accent":"#1122"##;
        assert!(matches!(
            read_live(half, |_| false),
            LiveChange::Unreadable(_)
        ));

        let newer = format!(r#"{{"bundle":{{"version":{}}}}}"#, WORKSPACE_VERSION + 1);
        match read_live(&newer, |_| false) {
            LiveChange::Unreadable(e) => assert!(e.contains("newer"), "{e}"),
            _ => panic!("a newer look should be refused"),
        }
    }

    #[test]
    fn an_edited_table_names_the_files_that_dont_match() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, "live-assets");
        std::fs::write(dir.join("plate.png"), b"plate").unwrap();
        std::fs::write(dir.join("moved.png"), b"other bytes").unwrap();

        let entry = |file: &str, bytes: &[u8]| Asset {
            id: file.split('.').next().unwrap().to_string(),
            file: file.to_string(),
            sha256: asset_store::sha256_hex(bytes),
            bytes: bytes.len() as u64,
            ..Asset::default()
        };
        let table = [
            entry("plate.png", b"plate"),
            entry("moved.png", b"moved"),
            entry("gone.png", b"gone"),
            entry("../up.png", b"up"),
        ];

        let problems = asset_problems(&dir, &table);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems.iter().all(|p| !p.contains("plate.png")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
