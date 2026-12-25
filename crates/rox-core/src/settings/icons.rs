//! A workspace's icon replacements: the rules each one meets wherever it comes in, and the set the
//! live look hands the renderer. A replacement that breaks a rule is dropped alone, and its
//! built-in icon shows.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::Path;

use rox_design::assets::{self as design, IconReplacement};
use rox_package::svg;

use crate::settings::{Asset, AssetKind, WorkspaceBundle, assets};

/// One per built-in icon, which the table's keys can't pass: each is a distinct replaceable name.
pub fn max() -> usize {
    design::replaceable_icons().count()
}

/// Why a file can't stand in for an icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotReplaceable { name: String },
    NotSvg,
    TooLarge { kib: u64 },
    ReadsFiles,
    DoesntParse(String),
    Unreadable(String),
    Unsaved(String),
}

impl Refusal {
    /// The log line, naming the file.
    pub fn describe(&self, file: &str) -> String {
        match self {
            Refusal::NotReplaceable { name } => {
                format!("{name} isn't a built-in icon a workspace can replace")
            }
            Refusal::NotSvg => format!("{file} isn't an SVG"),
            Refusal::TooLarge { kib } => format!("{file} is over {kib} KiB"),
            Refusal::ReadsFiles => format!("{file} could read a file from disk"),
            Refusal::DoesntParse(e) => format!("{file} doesn't parse: {e}"),
            Refusal::Unreadable(e) => format!("couldn't read {file}: {e}"),
            Refusal::Unsaved(e) => format!("couldn't keep {file}: {e}"),
        }
    }
}

fn too_large() -> Refusal {
    Refusal::TooLarge {
        kib: svg::MAX_BYTES / 1024,
    }
}

pub fn check(name: &str, asset: &Asset, bytes: &[u8]) -> Result<(), String> {
    checked(name, asset, bytes).map_err(|refusal| refusal.describe(&asset.file))
}

fn checked(name: &str, asset: &Asset, bytes: &[u8]) -> Result<(), Refusal> {
    named(name, asset)?;

    if bytes.len() as u64 > svg::MAX_BYTES {
        return Err(too_large());
    }
    if svg::reads_files(bytes) {
        return Err(Refusal::ReadsFiles);
    }

    // Without this, parsing opens the files an image element names.
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    };
    // The renderer's own parser, so what passes here is what gpui will draw.
    usvg::Tree::from_data(bytes, &options).map_err(|e| Refusal::DoesntParse(e.to_string()))?;

    Ok(())
}

/// The checks that need no bytes.
fn named(name: &str, asset: &Asset) -> Result<(), Refusal> {
    if !design::replaceable_icon(name) {
        return Err(Refusal::NotReplaceable {
            name: name.to_string(),
        });
    }
    if asset.kind != AssetKind::Svg || !svg::named_svg(&asset.file) {
        return Err(Refusal::NotSvg);
    }
    if asset.bytes > svg::MAX_BYTES {
        return Err(too_large());
    }

    Ok(())
}

/// Drops each replacement that names something other than a built-in icon or an SVG in the
/// table, then each SVG nothing replaces. Gives a line per drop.
pub fn keep_known(bundle: &mut WorkspaceBundle) -> Vec<String> {
    keep_passing(bundle, |_, _| Ok(()))
}

/// [`keep_known`], then the bytes `read` gives for each one held to [`check`].
pub fn keep_checked(
    bundle: &mut WorkspaceBundle,
    read: impl Fn(&Asset) -> Result<Vec<u8>, String>,
) -> Vec<String> {
    keep_passing(bundle, |name, asset| {
        read(asset).and_then(|bytes| check(name, asset, &bytes))
    })
}

fn keep_passing(
    bundle: &mut WorkspaceBundle,
    passes: impl Fn(&str, &Asset) -> Result<(), String>,
) -> Vec<String> {
    let mut dropped = Vec::new();
    let table = &bundle.assets;

    bundle.icons.retain(|name, id| {
        let Some(asset) = table.iter().find(|asset| asset.id == *id) else {
            dropped.push(format!("the {name} icon names no asset {id}"));
            return false;
        };

        let named = named(name, asset).map_err(|refusal| refusal.describe(&asset.file));
        match named.and_then(|()| passes(name, asset)) {
            Ok(()) => true,
            Err(e) => {
                dropped.push(format!("leaving the {name} icon built in: {e}"));
                false
            }
        }
    });

    // An SVG is only ever an icon, so one nothing replaces has no place in the look.
    let icons = &bundle.icons;
    bundle
        .assets
        .retain(|asset| asset.kind != AssetKind::Svg || icons.values().any(|id| *id == asset.id));

    dropped
}

/// A replacement the live look names that fell back to the built-in icon, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broken {
    pub name: String,
    pub file: String,
    pub refusal: Refusal,
}

impl Broken {
    pub fn describe(&self) -> String {
        format!(
            "leaving the {} icon built in: {}",
            self.name,
            self.refusal.describe(&self.file)
        )
    }
}

/// The live look's replacements out of the asset store, each read no further than the cap.
pub fn live(icons: &BTreeMap<String, String>) -> (Vec<IconReplacement>, Vec<Broken>) {
    live_in(&assets::dir(), &assets::all(), icons)
}

fn live_in(
    dir: &Path,
    table: &[Asset],
    icons: &BTreeMap<String, String>,
) -> (Vec<IconReplacement>, Vec<Broken>) {
    let mut set = Vec::new();
    let mut broken = Vec::new();

    for (name, id) in icons {
        let Some(asset) = table.iter().find(|asset| asset.id == *id) else {
            broken.push(Broken {
                name: name.clone(),
                file: id.clone(),
                refusal: Refusal::Unreadable("the workspace holds no such file".to_string()),
            });
            continue;
        };

        let read = named(name, asset).and_then(|()| {
            let bytes = read_capped(dir, asset).map_err(Refusal::Unreadable)?;
            checked(name, asset, &bytes)?;

            Ok(bytes)
        });

        match read {
            Ok(bytes) => set.push(IconReplacement {
                name: name.clone(),
                sha256: assets::sha256_hex(&bytes),
                bytes,
            }),
            Err(refusal) => broken.push(Broken {
                name: name.clone(),
                file: asset.file.clone(),
                refusal,
            }),
        }
    }

    (set, broken)
}

/// The file can be longer than its table entry says, so the read stops one byte past the cap.
fn read_capped(dir: &Path, asset: &Asset) -> Result<Vec<u8>, String> {
    let path = assets::path_in(dir, asset)
        .ok_or_else(|| format!("{:?} names no flat file", asset.file))?;
    // The reason shows under the icon's cell beside its file name, so the data dir's path stays out.
    let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;

    let mut bytes = Vec::new();
    file.take(svg::MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;

    Ok(bytes)
}

/// A file the user picked to stand in for an icon, read no further than one byte past the cap.
pub fn read_svg(path: &Path) -> Result<Vec<u8>, Refusal> {
    let file = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if !svg::named_svg(file) {
        return Err(Refusal::NotSvg);
    }

    let unreadable = |e: std::io::Error| Refusal::Unreadable(e.to_string());
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(unreadable)?
        .take(svg::MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;

    Ok(bytes)
}

/// Has `bytes` stand in for the live look's `name` icon. The checked bytes are the ones stored, so
/// the file can't change between the check and the copy.
pub fn replace(name: &str, file: &str, bytes: &[u8]) -> Result<(), Refusal> {
    let mut bundle = live_bundle();
    replace_in(&assets::dir(), &mut bundle, name, file, bytes)?;
    commit(bundle);

    Ok(())
}

/// Puts the live look's `name` icon back to the built-in. Says whether it was replaced.
pub fn reset(name: &str) -> bool {
    let mut bundle = live_bundle();
    if !reset_in(&assets::dir(), &mut bundle, name) {
        return false;
    }
    commit(bundle);

    true
}

/// The asset table the store holds beside the look's icons.
fn live_bundle() -> WorkspaceBundle {
    WorkspaceBundle {
        assets: assets::all(),
        icons: crate::settings::Settings::load().look.bundle.icons,
        ..WorkspaceBundle::default()
    }
}

fn commit(bundle: WorkspaceBundle) {
    let WorkspaceBundle {
        assets: table,
        icons,
        ..
    } = bundle;

    assets::note(table.clone());
    crate::settings::Settings::update(move |s| {
        s.look.bundle.assets = table;
        s.look.bundle.icons = icons;
    });
}

fn replace_in(
    dir: &Path,
    bundle: &mut WorkspaceBundle,
    name: &str,
    file: &str,
    bytes: &[u8],
) -> Result<(), Refusal> {
    let offered = Asset {
        id: String::new(),
        file: file.to_string(),
        kind: AssetKind::Svg,
        sha256: String::new(),
        bytes: bytes.len() as u64,
    };
    checked(name, &offered, bytes)?;

    let asset = assets::import_in(dir, &bundle.assets, file, bytes).map_err(Refusal::Unsaved)?;
    // The same bytes already held as an image would come back as that image.
    if asset.kind != AssetKind::Svg {
        return Err(Refusal::NotSvg);
    }

    if !bundle.assets.contains(&asset) {
        bundle.assets.push(asset.clone());
    }
    bundle.icons.insert(name.to_string(), asset.id);
    drop_unused(dir, bundle);

    Ok(())
}

fn reset_in(dir: &Path, bundle: &mut WorkspaceBundle, name: &str) -> bool {
    if bundle.icons.remove(name).is_none() {
        return false;
    }
    drop_unused(dir, bundle);

    true
}

/// Two icons can share one file, so an SVG goes only once nothing names it.
fn drop_unused(dir: &Path, bundle: &mut WorkspaceBundle) {
    let icons = &bundle.icons;

    bundle.assets.retain(|asset| {
        let used = asset.kind != AssetKind::Svg || icons.values().any(|id| *id == asset.id);
        if !used
            && let Some(path) = assets::path_in(dir, asset)
            && let Err(e) = std::fs::remove_file(&path)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            log::warn!("workspace icons: removing {}: {e}", path.display());
        }

        used
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Settings, roxw};

    const SQUARE: &[u8] =
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 4h16v16H4z"/></svg>"#;

    fn svg_asset(id: &str, bytes: &[u8]) -> Asset {
        Asset {
            id: id.to_string(),
            file: format!("{id}.svg"),
            kind: AssetKind::Svg,
            sha256: assets::sha256_hex(bytes),
            bytes: bytes.len() as u64,
        }
    }

    fn replacing(pairs: &[(&str, &str, &[u8])]) -> WorkspaceBundle {
        let mut bundle = WorkspaceBundle {
            name: "Skinned".to_string(),
            ..WorkspaceBundle::default()
        };
        for (name, id, bytes) in pairs {
            bundle.assets.push(svg_asset(id, bytes));
            bundle.icons.insert(name.to_string(), id.to_string());
        }
        bundle
    }

    #[test]
    fn a_plain_svg_for_a_built_in_icon_passes() {
        assert_eq!(check("play", &svg_asset("play", SQUARE), SQUARE), Ok(()));
        assert_eq!(check("search", &svg_asset("s", SQUARE), SQUARE), Ok(()));
    }

    #[test]
    fn each_rule_refuses_what_it_should() {
        let good = svg_asset("play", SQUARE);

        assert!(check("not-an-icon", &good, SQUARE).is_err());
        assert!(check("triangle-alert", &good, SQUARE).is_err(), "fixed");
        assert!(check("shield-off", &good, SQUARE).is_err(), "fixed");
        assert!(check("../app/rox-music", &good, SQUARE).is_err());

        let png = Asset {
            file: "play.png".to_string(),
            kind: AssetKind::Image,
            ..good.clone()
        };
        assert!(check("play", &png, SQUARE).is_err());

        let mislabelled = Asset {
            file: "play.png".to_string(),
            ..good.clone()
        };
        assert!(check("play", &mislabelled, SQUARE).is_err());

        let mut big = SQUARE.to_vec();
        big.extend(std::iter::repeat_n(b' ', svg::MAX_BYTES as usize));
        assert!(check("play", &good, &big).is_err());

        for tag in [
            r#"<image href="/etc/passwd"/>"#,
            r#"<filter id="f"><feImage href="a.png"/></filter>"#,
            r#"<foreignObject/>"#,
            r#"<s:image xmlns:s="http://www.w3.org/2000/svg" href="/etc/passwd"/>"#,
        ] {
            let reads = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{tag}</svg>"#
            );
            assert!(check("play", &good, reads.as_bytes()).is_err(), "{tag}");
        }

        assert!(check("play", &good, b"<svg").is_err(), "doesn't parse");
        assert!(check("play", &good, b"not xml at all").is_err());
    }

    #[test]
    fn an_unknown_name_and_a_stray_svg_are_dropped() {
        let mut bundle = replacing(&[
            ("play", "play", SQUARE),
            ("not-an-icon", "stray", SQUARE),
            ("triangle-alert", "warn", SQUARE),
        ]);
        bundle
            .icons
            .insert("pause".to_string(), "missing".to_string());
        bundle.assets.push(svg_asset("unused", SQUARE));
        bundle.assets.push(Asset {
            id: "frame".to_string(),
            file: "frame.png".to_string(),
            kind: AssetKind::Image,
            ..Asset::default()
        });
        bundle
            .icons
            .insert("skip-back".to_string(), "frame".to_string());

        let dropped = keep_known(&mut bundle);

        assert_eq!(dropped.len(), 4, "{dropped:?}");
        assert_eq!(
            bundle.icons.into_iter().collect::<Vec<_>>(),
            [("play".to_string(), "play".to_string())]
        );
        let ids: Vec<&str> = bundle.assets.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            ids,
            ["play", "frame"],
            "the image stays, the SVGs nothing uses go"
        );
    }

    #[test]
    fn a_workspace_holds_at_most_one_per_built_in_icon() {
        let mut bundle = WorkspaceBundle::default();
        bundle.assets.push(svg_asset("shape", SQUARE));
        for name in design::replaceable_icons() {
            bundle.icons.insert(name.to_string(), "shape".to_string());
        }
        for extra in ["extra-1", "extra-2", "triangle-alert"] {
            bundle.icons.insert(extra.to_string(), "shape".to_string());
        }

        keep_known(&mut bundle);

        assert_eq!(bundle.icons.len(), max());
    }

    #[test]
    fn a_broken_file_falls_back_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let broken = b"<svg><path d=";
        std::fs::write(dir.join("play.svg"), SQUARE).unwrap();
        std::fs::write(dir.join("pause.svg"), broken).unwrap();
        std::fs::write(
            dir.join("big.svg"),
            vec![b' '; svg::MAX_BYTES as usize + 10],
        )
        .unwrap();

        let table = vec![
            svg_asset("play", SQUARE),
            svg_asset("pause", broken),
            // The table says small, the file on disk grew.
            svg_asset("big", SQUARE),
        ];
        let icons = BTreeMap::from([
            ("play".to_string(), "play".to_string()),
            ("pause".to_string(), "pause".to_string()),
            ("square".to_string(), "big".to_string()),
            ("shuffle".to_string(), "gone".to_string()),
        ]);

        let (set, broken) = live_in(dir, &table, &icons);

        assert_eq!(set.len(), 1);
        assert_eq!(set[0].name, "play");
        assert_eq!(set[0].bytes, SQUARE);
        assert_eq!(set[0].sha256, assets::sha256_hex(SQUARE));

        let why: Vec<(&str, &str, &Refusal)> = broken
            .iter()
            .map(|broken| (broken.name.as_str(), broken.file.as_str(), &broken.refusal))
            .collect();
        assert_eq!(why.len(), 3, "{broken:?}");
        assert!(matches!(
            why[0],
            ("pause", "pause.svg", Refusal::DoesntParse(_))
        ));
        assert!(matches!(
            why[1],
            ("shuffle", "gone", Refusal::Unreadable(_))
        ));
        assert_eq!(
            why[2],
            ("square", "big.svg", &too_large()),
            "the file grew past the cap"
        );
    }

    #[test]
    fn replacements_survive_a_save_an_archive_and_an_apply() {
        let tmp = tempfile::tempdir().unwrap();
        let live = tmp.path().join("assets");
        std::fs::create_dir_all(&live).unwrap();
        std::fs::write(live.join("play.svg"), SQUARE).unwrap();

        let mut settings = Settings::default();
        settings.look.bundle = replacing(&[("play", "play", SQUARE)]);

        let saved = WorkspaceBundle::from_settings("Skinned".to_string(), &settings);
        assert_eq!(saved.icons, settings.look.bundle.icons);

        let archive = tmp.path().join("Skinned.roxw");
        roxw::write(&archive, &saved, &live).unwrap();

        let back = roxw::read_bundle(&archive).unwrap();
        assert_eq!(back.icons, saved.icons);
        assert_eq!(back.assets, saved.assets);
        assert_eq!(roxw::read_asset(&archive, &back, "play").unwrap(), SQUARE);

        let into = tmp.path().join("extracted");
        roxw::extract_assets(&archive, &back, &into).unwrap();
        assert_eq!(std::fs::read(into.join("play.svg")).unwrap(), SQUARE);

        let mut other = Settings::default();
        back.clone().apply_to(&mut other);
        assert_eq!(other.look.bundle.icons, back.icons);

        WorkspaceBundle::default().apply_to(&mut other);
        assert!(
            other.look.bundle.icons.is_empty(),
            "a look without them swaps them out"
        );
    }

    const DISC: &[u8] =
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/></svg>"#;

    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn the_editor_replaces_an_icon_and_resets_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("assets");
        let mut bundle = WorkspaceBundle::default();

        replace_in(&dir, &mut bundle, "play", "My Play.svg", SQUARE).unwrap();
        let first = bundle.icons["play"].clone();
        assert_eq!(bundle.assets.len(), 1);
        assert_eq!(bundle.assets[0].kind, AssetKind::Svg);
        assert_eq!(files(&dir), ["my-play.svg"]);

        replace_in(&dir, &mut bundle, "play", "disc.svg", DISC).unwrap();
        assert_ne!(bundle.icons["play"], first);
        assert_eq!(files(&dir), ["disc.svg"], "the file nothing names goes");

        replace_in(&dir, &mut bundle, "pause", "disc copy.svg", DISC).unwrap();
        assert_eq!(
            bundle.icons["pause"], bundle.icons["play"],
            "same bytes, one file"
        );
        assert_eq!(bundle.assets.len(), 1);

        assert!(reset_in(&dir, &mut bundle, "play"));
        assert_eq!(files(&dir), ["disc.svg"], "pause still draws it");

        assert!(reset_in(&dir, &mut bundle, "pause"));
        assert!(bundle.icons.is_empty());
        assert!(bundle.assets.is_empty());
        assert!(files(&dir).is_empty());

        assert!(!reset_in(&dir, &mut bundle, "pause"), "nothing to reset");
    }

    #[test]
    fn the_editor_keeps_nothing_it_refuses() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("assets");
        let mut bundle = WorkspaceBundle::default();
        bundle.assets.push(Asset {
            id: "frame".to_string(),
            file: "frame.png".to_string(),
            kind: AssetKind::Image,
            ..Asset::default()
        });
        let before = bundle.clone();

        let mut big = SQUARE.to_vec();
        big.extend(std::iter::repeat_n(b' ', svg::MAX_BYTES as usize));
        let cases: [(&str, &str, &[u8], Refusal); 5] = [
            (
                "triangle-alert",
                "a.svg",
                SQUARE,
                Refusal::NotReplaceable {
                    name: "triangle-alert".to_string(),
                },
            ),
            ("play", "a.png", SQUARE, Refusal::NotSvg),
            ("play", "a.svg", &big, too_large()),
            (
                "play",
                "a.svg",
                br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="/etc/passwd"/></svg>"#,
                Refusal::ReadsFiles,
            ),
            (
                "play",
                "a.svg",
                b"<svg",
                Refusal::DoesntParse(String::new()),
            ),
        ];

        for (name, file, bytes, want) in cases {
            let got = replace_in(&dir, &mut bundle, name, file, bytes).unwrap_err();
            match want {
                Refusal::DoesntParse(_) => assert!(matches!(got, Refusal::DoesntParse(_))),
                want => assert_eq!(got, want),
            }
        }

        assert_eq!(bundle.assets, before.assets);
        assert_eq!(bundle.icons, before.icons);
        assert!(files(&dir).is_empty());
    }

    #[test]
    fn a_picked_file_is_read_only_as_far_as_the_cap() {
        let tmp = tempfile::tempdir().unwrap();
        let png = tmp.path().join("play.png");
        let big = tmp.path().join("Big.SVG");
        std::fs::write(&png, SQUARE).unwrap();
        std::fs::write(&big, vec![b' '; svg::MAX_BYTES as usize * 2]).unwrap();

        assert_eq!(read_svg(&png), Err(Refusal::NotSvg));
        assert_eq!(read_svg(&big).unwrap().len() as u64, svg::MAX_BYTES + 1);
        assert!(matches!(
            read_svg(&tmp.path().join("gone.svg")),
            Err(Refusal::Unreadable(_))
        ));
    }

    #[test]
    fn the_switch_is_on_until_turned_off() {
        assert!(Settings::default().workspace_icons);

        let off: Settings = serde_json::from_str(r#"{"workspace_icons": false}"#).unwrap();
        assert!(!off.workspace_icons);

        let unset: Settings = serde_json::from_str("{}").unwrap();
        assert!(unset.workspace_icons);
    }
}
