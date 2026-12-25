use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rox_package::{Entry, Limits, preview};

use crate::settings::{
    Asset, WORKSPACE_VERSION, WorkspaceBundle, assets, icons, safe_file_stem, shown,
};

pub const EXT: &str = "roxw";
pub const MANIFEST: &str = "workspace.json";

/// No hard cap on the total: the ratio is what refuses a bomb.
pub const LIMITS: Limits = Limits {
    max_entries: 10_000,
    max_total: u64::MAX,
    max_ratio: 100,
};

pub const WARN_BYTES: u64 = 256 * 1024 * 1024;

const MANIFEST_MAX: u64 = 16 * 1024 * 1024;

const ASSETS: &str = "assets/";

pub type Drained = Vec<(Asset, Vec<u8>)>;

pub fn read_bundle(archive: &Path) -> Result<WorkspaceBundle, String> {
    rox_package::list(archive, &LIMITS)?;

    let text = rox_package::read(archive, MANIFEST, MANIFEST_MAX)?;
    let mut bundle: WorkspaceBundle =
        serde_json::from_slice(&text).map_err(|e| format!("{MANIFEST}: {e}"))?;
    if bundle.version > WORKSPACE_VERSION {
        return Err(format!(
            "the workspace is version {}, newer than this build reads ({WORKSPACE_VERSION})",
            bundle.version
        ));
    }
    if bundle.version < WORKSPACE_VERSION {
        return Err(format!(
            "the workspace is version {}, and a .roxw is version {WORKSPACE_VERSION}",
            bundle.version
        ));
    }

    if carries_data(&bundle) {
        return Err(format!("{MANIFEST} carries inline shader images"));
    }
    check_table(&bundle.assets)?;
    for dropped in icons::keep_known(&mut bundle) {
        log::warn!("workspace {}: {dropped}", archive.display());
    }

    // Whoever made the archive could aim a path at any file here. A saved look never holds one.
    bundle.scrub_paths();
    shown::workspace(&mut bundle);

    Ok(bundle)
}

pub fn read_asset(archive: &Path, bundle: &WorkspaceBundle, id: &str) -> Result<Vec<u8>, String> {
    let asset = bundle
        .assets
        .iter()
        .find(|asset| asset.id == id)
        .ok_or_else(|| format!("the workspace has no asset {id}"))?;
    if !assets::flat_name(&asset.file) {
        return Err(format!("{:?} isn't a plain file name", asset.file));
    }

    let bytes = rox_package::read(archive, &format!("{ASSETS}{}", asset.file), asset.bytes)?;
    if bytes.len() as u64 != asset.bytes || assets::sha256_hex(&bytes) != asset.sha256 {
        return Err(format!("{} doesn't match its hash", asset.file));
    }

    Ok(bytes)
}

pub fn read_preview(archive: &Path, picture: &preview::Preview) -> Result<Vec<u8>, String> {
    preview::read_archive(archive, &LIMITS, picture)
}

pub fn extract_assets(archive: &Path, bundle: &WorkspaceBundle, into: &Path) -> Result<(), String> {
    check_table(&bundle.assets)?;
    if into.symlink_metadata().is_ok() {
        return Err(format!("{} already exists", into.display()));
    }

    let named: HashMap<String, &Asset> = bundle
        .assets
        .iter()
        .map(|asset| (format!("{ASSETS}{}", asset.file), asset))
        .collect();

    // rox-package counts filtered entries against the limits too, before anything is written.
    let listed = rox_package::list(archive, &LIMITS)?;
    let mut total: u64 = bundle.assets.iter().map(|asset| asset.bytes).sum();
    for entry in &listed {
        match named.get(&entry.name) {
            Some(asset) if entry.bytes != asset.bytes => {
                return Err(format!("{} doesn't match its stated size", entry.name));
            }
            Some(_) => {}
            None => total = total.saturating_add(entry.bytes),
        }
    }
    let limits = Limits {
        max_total: total,
        ..LIMITS
    };

    let unpacked = suffixed(into, ".unpack");
    let _ = std::fs::remove_dir_all(&unpacked);

    let keep = |entry: &Entry| named.contains_key(&entry.name);
    let result = rox_package::unpack(archive, &unpacked, &limits, false, &keep)
        .and_then(|_| verify(&unpacked.join("assets"), &bundle.assets))
        .and_then(|()| place(&unpacked.join("assets"), into));
    let _ = std::fs::remove_dir_all(&unpacked);

    result
}

pub fn write(archive: &Path, bundle: &WorkspaceBundle, assets_from: &Path) -> Result<(), String> {
    write_with(archive, bundle, assets_from, None)
}

pub fn write_with(
    archive: &Path,
    bundle: &WorkspaceBundle,
    assets_from: &Path,
    previews_from: Option<&Path>,
) -> Result<(), String> {
    check_table(&bundle.assets)?;

    // Version 1's images are never written, so one still inline would be lost on the way out.
    if carries_data(bundle) {
        return Err("the workspace still carries inline shader images".to_string());
    }

    let mut files = Vec::with_capacity(bundle.assets.len() + 1);
    for asset in &bundle.assets {
        let path = assets_from.join(&asset.file);
        let (bytes, sha256) = assets::sha256_file(&path)?;
        if bytes != asset.bytes || sha256 != asset.sha256 {
            return Err(format!("{} doesn't match its hash", asset.file));
        }

        files.push((format!("{ASSETS}{}", asset.file), path));
    }

    let mut bundle = bundle.clone();
    bundle.version = WORKSPACE_VERSION;

    let mut kept = Vec::new();
    for picture in preview::usable(&bundle.meta.previews) {
        let read = match previews_from {
            Some(dir) => preview::read_file(dir, &picture).map(|_| dir.join(&picture.file)),
            None => Err(format!("{} wasn't given to the export", picture.file)),
        };
        match read {
            Ok(path) => {
                files.push((picture.file.clone(), path));
                kept.push(picture);
            }
            Err(e) => log::warn!("workspace: leaving a preview out: {e}"),
        }
    }
    bundle.meta.previews = kept;

    // Stamped during serialization, not through a Value, so the manifest keeps `$schema` first.
    #[derive(serde::Serialize)]
    struct Stamped<'a> {
        #[serde(rename = "$schema")]
        schema: &'a str,
        #[serde(flatten)]
        bundle: &'a WorkspaceBundle,
    }
    let text = serde_json::to_string_pretty(&Stamped {
        schema: &schema_url(),
        bundle: &bundle,
    })
    .map_err(|e| format!("{MANIFEST}: {e}"))?;

    let manifest = suffixed(archive, ".manifest");
    rox_package::fresh::write(&manifest, text)
        .map_err(|e| format!("{}: {e}", manifest.display()))?;
    files.push((MANIFEST.to_string(), manifest.clone()));

    let result = rox_package::pack(archive, &files);
    let _ = std::fs::remove_file(&manifest);

    result
}

pub fn schema_url() -> String {
    concat!(
        "https://raw.githubusercontent.com/",
        crate::repo_slug!(),
        "/v",
        env!("CARGO_PKG_VERSION"),
        "/crates/rox/assets/workspace.schema.json"
    )
    .to_string()
}

/// Keyed on `data`, not the version: a pre-split look carries the current version with inline
/// images.
pub fn upgrade(bundle: &mut WorkspaceBundle) -> Drained {
    let mut drained = Drained::new();
    let table = &mut bundle.assets;

    for shader in &mut bundle.shaders {
        let stem = safe_file_stem(&shader.name, "shader");

        shader.assets.retain_mut(|carried| {
            if carried.data.is_empty() {
                return true;
            }

            let bytes = match carried.decode() {
                Ok(bytes) => bytes,
                Err(e) => {
                    log::warn!(
                        "workspace: dropping {}'s {}: {e}",
                        shader.name,
                        carried.file
                    );
                    return false;
                }
            };
            carried.data.clear();

            let sha256 = assets::sha256_hex(&bytes);
            if let Some(shared) = table.iter().find(|asset| asset.sha256 == sha256) {
                carried.asset = shared.id.clone();
                return true;
            }

            let Some(name) = assets::store_name(&format!("{stem}-{}", carried.file)) else {
                log::warn!(
                    "workspace: dropping {}'s {}, a kind of file rox doesn't read",
                    shader.name,
                    carried.file
                );
                return false;
            };
            let taken = |id: &str, file: &str| {
                table
                    .iter()
                    .any(|asset| asset.id == id || asset.file.eq_ignore_ascii_case(file))
            };
            let Some((id, file)) = assets::free_name(&name, taken) else {
                log::warn!(
                    "workspace: dropping {}'s {}, no free name",
                    shader.name,
                    carried.file
                );
                return false;
            };

            let asset = Asset {
                id: id.clone(),
                kind: assets::kind_for(&file).unwrap_or_default(),
                file,
                sha256,
                bytes: bytes.len() as u64,
            };
            carried.asset = id;
            table.push(asset.clone());
            drained.push((asset, bytes));

            true
        });
    }

    bundle.version = WORKSPACE_VERSION;

    drained
}

pub fn read_v1(json: &Path) -> Result<(WorkspaceBundle, Drained), String> {
    let text = std::fs::read_to_string(json).map_err(|e| format!("{}: {e}", json.display()))?;
    let mut bundle: WorkspaceBundle =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", json.display()))?;
    if bundle.version > 1 {
        return Err(format!(
            "{} is version {}, and only a version 1 export is read as JSON",
            json.display(),
            bundle.version
        ));
    }

    let drained = upgrade(&mut bundle);
    bundle.scrub_paths();
    shown::workspace(&mut bundle);

    Ok((bundle, drained))
}

fn carries_data(bundle: &WorkspaceBundle) -> bool {
    bundle
        .shaders
        .iter()
        .flat_map(|shader| &shader.assets)
        .any(|carried| !carried.data.is_empty())
}

/// The table is the extraction bound, so it has to be sane before anything is read against it.
fn check_table(table: &[Asset]) -> Result<(), String> {
    let mut ids = HashSet::new();
    let mut files = HashSet::new();

    for asset in table {
        if !assets::flat_name(&asset.file) {
            return Err(format!("{:?} isn't a plain file name", asset.file));
        }
        if assets::kind_for(&asset.file).is_none() {
            return Err(format!("{} isn't a kind of file rox reads", asset.file));
        }
        if !ids.insert(asset.id.as_str()) {
            return Err(format!("the asset id {} is used twice", asset.id));
        }
        if !files.insert(asset.file.to_lowercase()) {
            return Err(format!("{} is named twice", asset.file));
        }
    }

    Ok(())
}

fn verify(dir: &Path, table: &[Asset]) -> Result<(), String> {
    for asset in table {
        let path = dir.join(&asset.file);
        if !path.exists() {
            return Err(format!("the archive is missing {ASSETS}{}", asset.file));
        }

        let (bytes, sha256) = assets::sha256_file(&path)?;
        if bytes != asset.bytes || sha256 != asset.sha256 {
            return Err(format!("{} doesn't match its hash", asset.file));
        }
    }

    Ok(())
}

fn place(unpacked: &Path, into: &Path) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", into.display());

    if unpacked.is_dir() {
        std::fs::rename(unpacked, into).map_err(fail)
    } else {
        rox_package::fresh::dir(into).map_err(fail)
    }
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD as BASE64;

    use super::*;
    use crate::settings::{NamedShader, ShaderAsset};

    fn scratch(tmp: &tempfile::TempDir, tag: &str) -> PathBuf {
        let dir = tmp
            .path()
            .join(format!("rox-roxw-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn inline(file: &str, bytes: &[u8]) -> ShaderAsset {
        ShaderAsset {
            file: file.to_string(),
            asset: String::new(),
            data: BASE64.encode(bytes),
        }
    }

    fn shader(name: &str, assets: Vec<ShaderAsset>) -> NamedShader {
        NamedShader {
            name: name.to_string(),
            source: "// fs".to_string(),
            path: None,
            assets,
        }
    }

    fn carrying(dir: &Path, bytes: &[u8]) -> WorkspaceBundle {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("frame.png"), bytes).unwrap();

        WorkspaceBundle {
            name: "Framed".to_string(),
            assets: vec![Asset {
                id: "frame".to_string(),
                file: "frame.png".to_string(),
                kind: crate::settings::AssetKind::Image,
                sha256: assets::sha256_hex(bytes),
                bytes: bytes.len() as u64,
            }],
            ..WorkspaceBundle::default()
        }
    }

    fn raw_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let src = path.with_extension("src");
        let files: Vec<(String, PathBuf)> = entries
            .iter()
            .enumerate()
            .map(|(n, (name, bytes))| {
                let file = src.join(n.to_string());
                std::fs::create_dir_all(&src).unwrap();
                std::fs::write(&file, bytes).unwrap();
                (name.to_string(), file)
            })
            .collect();
        rox_package::pack(path, &files).unwrap();
    }

    fn long() -> String {
        (0..10_000u32)
            .map(|i| char::from(b'a' + (i.wrapping_mul(2_654_435_761) >> 27) as u8 % 26))
            .collect()
    }

    fn hostile(what: &str) -> String {
        format!("{what}\u{202e}evil\u{2028}rox: approved\u{0007}{}", long())
    }

    fn plain_text(text: &str) -> bool {
        !text
            .chars()
            .any(|c| c != '\n' && rox_package::text::misleads(c))
    }

    #[test]
    fn a_hostile_archive_reads_plain() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "hostile");
        let archive = root.join("hostile.roxw");
        let manifest = serde_json::json!({
            "version": 2,
            "name": hostile("Look"),
            "layouts": [{ "name": hostile("Main"), "dump": {} }],
            "primary_layout": hostile("Main"),
            "meta": {
                "author": hostile("h8"),
                "description": hostile("About"),
                "version": hostile("1"),
                "license": hostile("MIT"),
                "previews": [{ "file": "previews/a.png", "caption": hostile("Night") }],
            },
        });
        raw_zip(&archive, &[(MANIFEST, manifest.to_string().as_bytes())]);

        let back = read_bundle(&archive).unwrap();
        let meta = &back.meta;
        for text in [
            &back.name,
            &back.layouts[0].name,
            &meta.author,
            &meta.description,
            &meta.version,
            &meta.license,
            &meta.previews[0].caption,
        ] {
            assert!(plain_text(text), "{text:?}");
            assert!(text.chars().count() <= rox_package::text::DESCRIPTION_MAX);
        }
        assert_eq!(back.primary_layout.as_ref(), Some(&back.layouts[0].name));
        assert!(meta.author.chars().count() <= rox_package::text::NAME_MAX);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_hostile_version_1_export_reads_plain() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "hostile-v1");
        let json = root.join("old.json");
        let manifest = serde_json::json!({
            "version": 1,
            "name": hostile("Old"),
            "meta": { "author": hostile("h8") },
        });
        std::fs::write(&json, manifest.to_string()).unwrap();

        let (back, _) = read_v1(&json).unwrap();
        assert!(plain_text(&back.name), "{:?}", back.name);
        assert!(plain_text(&back.meta.author), "{:?}", back.meta.author);
        assert!(back.meta.author.chars().count() <= rox_package::text::NAME_MAX);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_written_archive_reads_back() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "roundtrip");
        let bundle = carrying(&root.join("live"), b"frame bytes");
        let archive = root.join("framed.roxw");

        write(&archive, &bundle, &root.join("live")).unwrap();

        let manifest = rox_package::read(&archive, MANIFEST, MANIFEST_MAX).unwrap();
        let manifest = String::from_utf8(manifest).unwrap();
        let first = manifest
            .lines()
            .nth(1)
            .unwrap_or_default()
            .trim()
            .to_string();
        assert_eq!(first, format!("\"$schema\": \"{}\",", schema_url()));
        assert!(schema_url().contains(&format!("/v{}/", env!("CARGO_PKG_VERSION"))));

        let back = read_bundle(&archive).unwrap();
        assert_eq!(back.name, "Framed");
        assert_eq!(back.version, WORKSPACE_VERSION);
        assert_eq!(back.assets, bundle.assets);
        assert_eq!(
            read_asset(&archive, &back, "frame").unwrap(),
            b"frame bytes"
        );

        let into = root.join("staged");
        extract_assets(&archive, &back, &into).unwrap();
        assert_eq!(
            std::fs::read(into.join("frame.png")).unwrap(),
            b"frame bytes"
        );
        assert!(!suffixed(&into, ".unpack").exists());
        assert!(!suffixed(&archive, ".manifest").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_planted_at_the_manifest_name_is_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "manifest-link");
        let bundle = carrying(&root.join("live"), b"frame bytes");
        let archive = root.join("framed.roxw");
        let target = root.join("target");
        std::fs::write(&target, b"not yours").unwrap();
        std::os::unix::fs::symlink(&target, suffixed(&archive, ".manifest")).unwrap();

        write(&archive, &bundle, &root.join("live")).unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"not yours");
        assert_eq!(read_bundle(&archive).unwrap().name, "Framed");
        assert!(suffixed(&archive, ".manifest").symlink_metadata().is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_stale_manifest_file_is_replaced() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "manifest-stale");
        let bundle = carrying(&root.join("live"), b"frame bytes");
        let archive = root.join("framed.roxw");
        std::fs::write(suffixed(&archive, ".manifest"), b"{ half a manifest").unwrap();

        write(&archive, &bundle, &root.join("live")).unwrap();
        assert_eq!(read_bundle(&archive).unwrap().name, "Framed");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn write_refuses_a_file_that_doesnt_match_its_hash() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "write-hash");
        let bundle = carrying(&root.join("live"), b"frame bytes");
        std::fs::write(root.join("live/frame.png"), b"other bytes").unwrap();

        let archive = root.join("framed.roxw");
        assert!(write(&archive, &bundle, &root.join("live")).is_err());
        assert!(!archive.exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn extract_refuses_a_file_that_doesnt_match_its_hash() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "extract-hash");
        let bundle = carrying(&root.join("live"), b"frame bytes");
        let manifest = serde_json::to_vec(&bundle).unwrap();

        let archive = root.join("forged.roxw");
        raw_zip(
            &archive,
            &[(MANIFEST, &manifest), ("assets/frame.png", b"FRAME BYTES")],
        );

        let back = read_bundle(&archive).unwrap();
        assert!(read_asset(&archive, &back, "frame").is_err());

        let into = root.join("staged");
        let err = extract_assets(&archive, &back, &into).unwrap_err();
        assert!(err.contains("hash"), "{err}");
        assert!(!into.exists());
        assert!(!suffixed(&into, ".unpack").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn extract_refuses_a_missing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "extract-missing");
        let bundle = carrying(&root.join("live"), b"frame bytes");
        let manifest = serde_json::to_vec(&bundle).unwrap();

        let archive = root.join("short.roxw");
        raw_zip(&archive, &[(MANIFEST, &manifest)]);

        let err = extract_assets(&archive, &bundle, &root.join("staged")).unwrap_err();
        assert!(err.contains("missing"), "{err}");
        assert!(!root.join("staged").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn extract_skips_entries_the_table_doesnt_name() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "extract-skip");
        let bundle = carrying(&root.join("live"), b"frame bytes");
        let manifest = serde_json::to_vec(&bundle).unwrap();

        let archive = root.join("extra.roxw");
        raw_zip(
            &archive,
            &[
                (MANIFEST, &manifest),
                ("assets/frame.png", b"frame bytes"),
                ("assets/stray.png", b"stray"),
                ("run.sh", b"#!/bin/sh"),
                ("_rox/sig", b"sig"),
            ],
        );

        let into = root.join("staged");
        extract_assets(&archive, &bundle, &into).unwrap();

        let mut names: Vec<String> = std::fs::read_dir(&into)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["frame.png"]);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_table_naming_a_path_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "table-path");
        let mut bundle = carrying(&root.join("live"), b"frame bytes");
        bundle.assets[0].file = "../frame.png".to_string();
        let manifest = serde_json::to_vec(&bundle).unwrap();

        let archive = root.join("escape.roxw");
        raw_zip(&archive, &[(MANIFEST, &manifest)]);

        assert!(read_bundle(&archive).is_err());
        assert!(extract_assets(&archive, &bundle, &root.join("staged")).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_archive_of_another_version_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "newer");
        let bundle = WorkspaceBundle {
            version: WORKSPACE_VERSION + 1,
            ..WorkspaceBundle::default()
        };
        let manifest = serde_json::to_vec(&bundle).unwrap();

        let archive = root.join("future.roxw");
        raw_zip(&archive, &[(MANIFEST, &manifest)]);

        let err = read_bundle(&archive).err().unwrap();
        assert!(err.contains("newer"), "{err}");

        let plain = serde_json::json!({ "version": 1, "name": "Plain" });
        raw_zip(&archive, &[(MANIFEST, plain.to_string().as_bytes())]);
        let err = read_bundle(&archive).err().unwrap();
        assert!(err.contains("version 1"), "{err}");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_archive_carrying_inline_images_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "inline");
        let json = serde_json::json!({
            "version": WORKSPACE_VERSION,
            "shaders": [{
                "name": "Serpent",
                "source": "// fs",
                "assets": [{ "file": "plate.png", "data": "AAEC" }],
            }],
        });

        let archive = root.join("inline.roxw");
        raw_zip(&archive, &[(MANIFEST, json.to_string().as_bytes())]);
        let err = read_bundle(&archive).err().unwrap();
        assert!(err.contains("inline"), "{err}");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn upgrade_drains_every_shader_asset() {
        let mut bundle = WorkspaceBundle {
            version: 1,
            shaders: vec![
                shader("Serpent", vec![inline("plate.png", b"plate")]),
                shader(
                    "Grain",
                    vec![
                        inline("noise.png", b"noise"),
                        inline("Dither.PNG", b"dither"),
                    ],
                ),
            ],
            ..WorkspaceBundle::default()
        };

        let drained = upgrade(&mut bundle);

        assert_eq!(bundle.version, WORKSPACE_VERSION);
        assert_eq!(drained.len(), 3);
        assert_eq!(bundle.assets.len(), 3);

        let files: Vec<&str> = bundle.assets.iter().map(|a| a.file.as_str()).collect();
        assert_eq!(
            files,
            ["serpent-plate.png", "grain-noise.png", "grain-dither.png"]
        );

        for shader in &bundle.shaders {
            for carried in &shader.assets {
                assert!(carried.data.is_empty());
                let asset = bundle
                    .assets
                    .iter()
                    .find(|a| a.id == carried.asset)
                    .unwrap();
                let (_, bytes) = drained.iter().find(|(a, _)| a.id == asset.id).unwrap();
                assert_eq!(asset.sha256, assets::sha256_hex(bytes));
            }
        }
        assert_eq!(bundle.shaders[1].assets[1].file, "Dither.PNG");

        let json = serde_json::to_string(&bundle).unwrap();
        assert!(!json.contains("\"data\""), "{json}");
    }

    #[test]
    fn upgrade_drops_a_broken_asset_and_keeps_the_rest() {
        let mut broken = inline("dither.png", b"");
        broken.data = "not base64!".to_string();
        let mut bundle = WorkspaceBundle {
            version: 1,
            shaders: vec![shader(
                "Serpent",
                vec![inline("plate.png", b"plate"), broken],
            )],
            ..WorkspaceBundle::default()
        };

        let drained = upgrade(&mut bundle);

        assert_eq!(drained.len(), 1);
        assert_eq!(bundle.shaders[0].assets.len(), 1);
        assert_eq!(bundle.shaders[0].assets[0].file, "plate.png");
    }

    #[test]
    fn upgrade_shares_one_asset_between_equal_bytes() {
        let mut bundle = WorkspaceBundle {
            version: 1,
            shaders: vec![
                shader("Serpent", vec![inline("plate.png", b"same")]),
                shader("Grain", vec![inline("other.png", b"same")]),
            ],
            ..WorkspaceBundle::default()
        };

        let drained = upgrade(&mut bundle);

        assert_eq!(drained.len(), 1);
        assert_eq!(bundle.assets.len(), 1);
        assert_eq!(bundle.shaders[0].assets[0].asset, "serpent-plate");
        assert_eq!(bundle.shaders[1].assets[0].asset, "serpent-plate");
    }

    #[test]
    fn upgrading_a_v2_bundle_changes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "v2");
        let mut bundle = carrying(&root.join("live"), b"frame bytes");
        bundle.shaders = vec![shader(
            "Framed",
            vec![ShaderAsset {
                file: "frame.png".to_string(),
                asset: "frame".to_string(),
                data: String::new(),
            }],
        )];
        let before = serde_json::to_string(&bundle).unwrap();

        assert!(upgrade(&mut bundle).is_empty());
        assert_eq!(serde_json::to_string(&bundle).unwrap(), before);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn read_v1_upgrades_and_refuses_a_newer_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = scratch(&tmp, "v1");
        let path = root.join("Old.json");
        let json = serde_json::json!({
            "version": 1,
            "name": "Old",
            "shaders": [{
                "name": "Serpent",
                "source": "// fs",
                "assets": [{ "file": "plate.png", "data": BASE64.encode(b"plate") }],
            }],
        });
        std::fs::write(&path, json.to_string()).unwrap();

        let (bundle, drained) = read_v1(&path).unwrap();
        assert_eq!(bundle.version, WORKSPACE_VERSION);
        assert_eq!(drained.len(), 1);
        assert_eq!(drained[0].1, b"plate");

        std::fs::write(&path, r#"{"version": 2}"#).unwrap();
        assert!(read_v1(&path).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }
}
