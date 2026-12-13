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

pub fn check(name: &str, asset: &Asset, bytes: &[u8]) -> Result<(), String> {
    named(name, asset)?;

    if bytes.len() as u64 > svg::MAX_BYTES {
        return Err(format!(
            "{} is over {} KiB",
            asset.file,
            svg::MAX_BYTES / 1024
        ));
    }
    if svg::reads_files(bytes) {
        return Err(format!("{} could read a file from disk", asset.file));
    }

    // The renderer's own parser, so what passes here is what gpui will draw.
    usvg::Tree::from_data(bytes, &usvg::Options::default())
        .map_err(|e| format!("{} doesn't parse: {e}", asset.file))?;

    Ok(())
}

/// The checks that need no bytes.
fn named(name: &str, asset: &Asset) -> Result<(), String> {
    if !design::replaceable_icon(name) {
        return Err(format!(
            "{name} isn't a built-in icon a workspace can replace"
        ));
    }
    if asset.kind != AssetKind::Svg || !svg::named_svg(&asset.file) {
        return Err(format!("{} isn't an SVG", asset.file));
    }
    if asset.bytes > svg::MAX_BYTES {
        return Err(format!(
            "{} is over {} KiB",
            asset.file,
            svg::MAX_BYTES / 1024
        ));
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

        match named(name, asset).and_then(|()| passes(name, asset)) {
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

/// The live look's replacements out of the asset store, each read no further than the cap.
pub fn live(icons: &BTreeMap<String, String>) -> (Vec<IconReplacement>, Vec<String>) {
    live_in(&assets::dir(), &assets::all(), icons)
}

fn live_in(
    dir: &Path,
    table: &[Asset],
    icons: &BTreeMap<String, String>,
) -> (Vec<IconReplacement>, Vec<String>) {
    let mut set = Vec::new();
    let mut dropped = Vec::new();

    for (name, id) in icons {
        let read = table
            .iter()
            .find(|asset| asset.id == *id)
            .ok_or_else(|| format!("no asset {id}"))
            .and_then(|asset| {
                named(name, asset)?;

                let bytes = read_capped(dir, asset)?;
                check(name, asset, &bytes)?;

                Ok(bytes)
            });

        match read {
            Ok(bytes) => set.push(IconReplacement {
                name: name.clone(),
                sha256: assets::sha256_hex(&bytes),
                bytes,
            }),
            Err(e) => dropped.push(format!("leaving the {name} icon built in: {e}")),
        }
    }

    (set, dropped)
}

/// The file can be longer than its table entry says, so the read stops one byte past the cap.
fn read_capped(dir: &Path, asset: &Asset) -> Result<Vec<u8>, String> {
    let path = assets::path_in(dir, asset)
        .ok_or_else(|| format!("{:?} names no flat file", asset.file))?;
    let file = std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;

    let mut bytes = Vec::new();
    file.take(svg::MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;

    Ok(bytes)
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
            ("stop".to_string(), "big".to_string()),
            ("shuffle".to_string(), "gone".to_string()),
        ]);

        let (set, dropped) = live_in(dir, &table, &icons);

        assert_eq!(set.len(), 1);
        assert_eq!(set[0].name, "play");
        assert_eq!(set[0].bytes, SQUARE);
        assert_eq!(set[0].sha256, assets::sha256_hex(SQUARE));
        assert_eq!(dropped.len(), 3, "{dropped:?}");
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

    #[test]
    fn the_switch_is_on_until_turned_off() {
        assert!(Settings::default().workspace_icons);

        let off: Settings = serde_json::from_str(r#"{"workspace_icons": false}"#).unwrap();
        assert!(!off.workspace_icons);

        let unset: Settings = serde_json::from_str("{}").unwrap();
        assert!(unset.workspace_icons);
    }
}
