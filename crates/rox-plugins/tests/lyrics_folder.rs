use std::path::{Path, PathBuf};

use rox_plugins::{Host, HostConfig, Kind, hash, manifest, wire};
use serde_json::{Value, json};

const SHEET: &str = "[ar:Some Artist]\n[ti:Some Song]\n\
[00:12.00]<00:12.00>Bring <00:12.40>me <00:12.80>home\n\
[00:15.00]<00:15.00>One <00:15.50>more\n";

const PLAIN: &str = "First line\nSecond line\n";

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins")
}

fn plugin_dir() -> PathBuf {
    examples().join("lyrics-folder")
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn host(tag: &str) -> Option<(Host, Scratch)> {
    let dir = plugin_dir();
    let manifest = manifest::load(&dir, Kind::Plugin).expect("the example's manifest loads");

    if let Err(e) = manifest::entry_for(&manifest, &dir) {
        eprintln!("skipping the lyrics-folder example tests: {e}");
        return None;
    }

    let scratch = Scratch(std::env::temp_dir().join(format!(
        "rox-plugins-lyrics-folder-{tag}-{}",
        std::process::id()
    )));
    let sheets = scratch.0.join("sheets");
    std::fs::create_dir_all(&sheets).unwrap();
    std::fs::write(sheets.join("Some Artist - Some Song.lrc"), SHEET).unwrap();
    std::fs::write(sheets.join("Other Artist - Other Song.lrc"), PLAIN).unwrap();

    let host = Host::new(HostConfig::new(
        dir,
        manifest,
        json!({ "folder": sheets }),
        scratch.0.join("data"),
    ));

    Some((host, scratch))
}

fn call(host: &Host, method: &'static str, params: Value) -> Value {
    host.call(method, params, host.timeouts().listing)
        .unwrap_or_else(|e| panic!("{method}: {e}"))
}

fn ask(host: &Host, artist: &str, title: &str) -> wire::LyricsCandidates {
    let answer = call(
        host,
        "provider.lyrics",
        json!({"artist": artist, "title": title, "album": "", "duration_secs": null}),
    );

    wire::decode(answer).expect("a checked answer")
}

#[test]
fn the_folder_loads_as_a_provider_only_plugin() {
    let manifest = manifest::load(&plugin_dir(), Kind::Plugin).unwrap();
    assert_eq!(manifest.capabilities.source, None);
    assert!(manifest.capabilities.providers.lyrics);
    assert!(!manifest.capabilities.providers.metadata);
    assert!(!manifest.capabilities.providers.artist);

    let Some((host, _scratch)) = host("load") else {
        return;
    };
    let before = hash::folder_hash(&plugin_dir()).unwrap();

    host.ensure().expect("hello answers");
    ask(&host, "Some Artist", "Some Song");
    host.stop("test over");

    let after = hash::folder_hash(&plugin_dir()).unwrap();
    assert_eq!(
        before, after,
        "running it wrote nothing into its own folder"
    );
}

#[test]
fn a_tagged_file_answers_with_a_hint() {
    let Some((host, _scratch)) = host("tagged") else {
        return;
    };

    let found = ask(&host, "some artist", "Some Song!");
    host.stop("test over");

    assert_eq!(found.candidates.len(), 1);
    let hit = &found.candidates[0];
    assert_eq!(
        (hit.artist.as_str(), hit.title.as_str()),
        ("Some Artist", "Some Song")
    );
    assert!(hit.synced);
    assert_eq!(hit.confidence, Some(1.0));
    assert!(hit.text.contains("<00:12.40>"), "word tags come through");
}

#[test]
fn a_named_file_answers_without_a_hint() {
    let Some((host, _scratch)) = host("named") else {
        return;
    };

    let found = ask(&host, "Other Artist", "Other Song");
    host.stop("test over");

    assert_eq!(found.candidates.len(), 1);
    let hit = &found.candidates[0];
    assert!(!hit.synced);
    assert_eq!(hit.confidence, None);
    assert_eq!(hit.text, PLAIN);
}

#[test]
fn no_match_answers_an_empty_list() {
    let Some((host, _scratch)) = host("miss") else {
        return;
    };

    let other = ask(&host, "Some Artist", "Another Song");
    let blank = ask(&host, "", "");
    host.stop("test over");

    assert!(other.candidates.is_empty());
    assert!(blank.candidates.is_empty());
}

/// With folders to hand over, rox offers `files` and the plugin lists and opens through it. A
/// sheet linked in from outside the folder isn't handed over.
#[test]
fn through_rox_it_reads_the_folder_and_nothing_linked_out_of_it() {
    let Some((host, scratch)) = host("handover") else {
        return;
    };
    let sheets = scratch.0.join("sheets").canonicalize().unwrap();
    let outside = scratch.0.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("Linked Artist - Linked Song.lrc"), PLAIN).unwrap();

    #[cfg(unix)]
    std::os::unix::fs::symlink(
        outside.join("Linked Artist - Linked Song.lrc"),
        sheets.join("Linked Artist - Linked Song.lrc"),
    )
    .unwrap();

    let dir = plugin_dir();
    let mut config = HostConfig::new(
        dir.clone(),
        manifest::load(&dir, Kind::Plugin).unwrap(),
        json!({ "folder": sheets }),
        scratch.0.join("data"),
    );
    config.files = Some(std::sync::Arc::new(rox_plugins::files::Handover::new(
        vec![rox_plugins::files::Root {
            name: "config:folder".into(),
            path: sheets.clone(),
        }],
        None,
        None,
    )));
    drop(host);
    let host = Host::new(config);

    let found = ask(&host, "Some Artist", "Some Song");
    let linked = ask(&host, "Linked Artist", "Linked Song");
    host.stop("test over");

    assert_eq!(found.candidates.len(), 1, "read through rox");
    assert!(linked.candidates.is_empty(), "a link out of the folder");
}
