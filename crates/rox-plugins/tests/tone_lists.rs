use std::path::{Path, PathBuf};

use rox_plugins::{Host, HostConfig, Kind, hash, manifest, wire};
use serde_json::{Value, json};

fn plugin_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/tone-lists")
}

fn host(tmp: &tempfile::TempDir) -> Option<(Host, PathBuf)> {
    let dir = plugin_dir();
    let manifest = manifest::load(&dir, Kind::Plugin).expect("the example's manifest loads");

    if let Err(e) = manifest::entry_for(&manifest, &dir) {
        eprintln!("skipping the tone-lists example tests: {e}");
        return None;
    }

    let data_dir = tmp.path().join("data");
    let host = Host::new(HostConfig::new(dir, manifest, json!({}), data_dir.clone()));

    Some((host, data_dir))
}

fn call(host: &Host, method: &'static str, params: Value) -> Value {
    host.call(method, params, host.timeouts().listing)
        .unwrap_or_else(|e| panic!("{method}: {e}"))
}

/// The service's playlists, as `(id, name)`.
fn listed(host: &Host) -> Vec<(String, String)> {
    let answer: wire::PlaylistsAnswer =
        wire::decode(call(host, "source.playlists", json!({}))).expect("the listing reads");

    answer
        .playlists
        .into_iter()
        .map(|playlist| (playlist.id, playlist.name))
        .collect()
}

/// A playlist's keys in order, read page by page the way rox reads one.
fn read(host: &Host, id: &str) -> Result<Vec<String>, String> {
    let mut keys = Vec::new();
    let mut cursor = Value::Null;

    loop {
        let page = host.call(
            "source.sync",
            json!({"collection": id, "token": null, "cursor": cursor}),
            host.timeouts().listing,
        )?;
        let page: wire::SyncPage = wire::decode(page)?;
        keys.extend(page.tracks.into_iter().map(|track| track.key));

        match page.cursor {
            Some(next) => cursor = next.into(),
            None => return Ok(keys),
        }
    }
}

#[test]
fn the_manifest_declares_every_playlist_edit() {
    let manifest = manifest::load(&plugin_dir(), Kind::Plugin).unwrap();
    let declared = manifest.capabilities.source.unwrap().playlists.unwrap();

    assert!(declared.create && declared.rename && declared.delete && declared.items);
    assert!(manifest.capabilities.sandbox.is_some());
}

#[test]
fn a_playlist_is_made_renamed_filled_and_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let Some((host, _)) = host(&tmp) else {
        return;
    };
    let before = hash::folder_hash(&plugin_dir()).unwrap();

    assert_eq!(
        listed(&host),
        [
            ("p1".to_string(), "Warm Up".to_string()),
            ("p2".to_string(), "High Notes".to_string())
        ]
    );
    assert_eq!(
        read(&host, "p2").unwrap(),
        ["tone:C5", "tone:E5", "tone:C5"],
        "a track can come twice"
    );

    let made: wire::CreatedPlaylist = wire::decode(call(
        &host,
        "source.playlist_create",
        json!({"name": "Fresh", "items": ["tone:A4", "tone:A3"]}),
    ))
    .unwrap();
    assert_eq!(read(&host, &made.id).unwrap(), ["tone:A4", "tone:A3"]);

    let renamed = call(
        &host,
        "source.playlist_rename",
        json!({"id": made.id, "name": "Long Drive"}),
    );
    assert!(renamed.is_null());
    assert!(listed(&host).contains(&(made.id.clone(), "Long Drive".to_string())));

    let five = ["tone:E5", "tone:A3", "tone:A4", "tone:C4", "tone:E5"];
    let set = call(
        &host,
        "source.playlist_set",
        json!({"id": made.id, "items": five, "token": made.token}),
    );
    assert_eq!(
        read(&host, &made.id).unwrap(),
        five,
        "read across two pages"
    );
    let set = wire::written(set).unwrap();
    assert_eq!(set.token, token(&host, &made.id), "the token a read gives");

    call(&host, "source.playlist_delete", json!({"id": made.id}));
    assert!(listed(&host).iter().all(|(id, _)| *id != made.id));

    host.stop("test over");

    let after = hash::folder_hash(&plugin_dir()).unwrap();
    assert_eq!(before, after, "the edits went to the data folder");
}

/// The token a whole read of the playlist ends on.
fn token(host: &Host, id: &str) -> Option<String> {
    let mut cursor = Value::Null;
    loop {
        let page = call(
            host,
            "source.sync",
            json!({"collection": id, "token": null, "cursor": cursor}),
        );
        let page: wire::SyncPage = wire::decode(page).unwrap();
        match page.cursor {
            Some(next) => cursor = next.into(),
            None => return page.token,
        }
    }
}

#[test]
fn a_set_built_on_a_list_the_file_no_longer_holds_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let Some((host, _)) = host(&tmp) else {
        return;
    };
    let read_at = token(&host, "p1").unwrap();

    // Another app writes first.
    call(
        &host,
        "source.playlist_set",
        json!({"id": "p1", "items": ["tone:E5"]}),
    );

    let stale = host.call(
        "source.playlist_set",
        json!({"id": "p1", "items": ["tone:C4"], "token": read_at}),
        host.timeouts().listing,
    );
    assert!(stale.is_err());
    assert_eq!(read(&host, "p1").unwrap(), ["tone:E5"]);

    host.stop("test over");
}

#[test]
fn an_edit_with_a_track_it_doesnt_have_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let Some((host, _)) = host(&tmp) else {
        return;
    };

    let refused = host.call(
        "source.playlist_set",
        json!({"id": "p1", "items": ["tone:A3", "song:elsewhere"]}),
        host.timeouts().listing,
    );
    assert!(refused.is_err());
    assert_eq!(
        read(&host, "p1").unwrap(),
        ["tone:A3", "tone:C4", "tone:E4"],
        "the list it had"
    );

    host.stop("test over");
}

#[test]
fn a_playlist_it_cant_read_whole_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let Some((host, data_dir)) = host(&tmp) else {
        return;
    };

    // A key this version can't list, as a file from a later one might hold.
    std::fs::create_dir_all(&data_dir).unwrap();
    let stored =
        json!({"next": 2, "lists": {"p1": {"name": "Mixed", "items": ["tone:A3", "tone:B9"]}}});
    std::fs::write(data_dir.join("playlists.json"), stored.to_string()).unwrap();

    let failed = read(&host, "p1").expect_err("a shorter list would be taken as whole");
    assert!(failed.contains("tone:B9"), "{failed}");

    // A file that won't parse fails the listing and is left as it was.
    std::fs::write(data_dir.join("playlists.json"), "{ not json").unwrap();
    let listing = host.call("source.playlists", json!({}), host.timeouts().listing);
    assert!(listing.is_err());

    let edit = host.call(
        "source.playlist_rename",
        json!({"id": "p1", "name": "Over"}),
        host.timeouts().listing,
    );
    assert!(edit.is_err());
    assert_eq!(
        std::fs::read_to_string(data_dir.join("playlists.json")).unwrap(),
        "{ not json"
    );

    host.stop("test over");
}
