use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use rox_plugins::{Host, HostConfig, Kind, hash, loader, manifest, wire};
use serde_json::{Value, json};

const ID: &str = "internet-archive";

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins")
}

fn host(tmp: &tempfile::TempDir, tag: &str) -> Option<Host> {
    let dir = examples().join(ID);
    let manifest = manifest::load(&dir, Kind::Plugin).expect("the example's manifest loads");

    if let Err(e) = manifest::entry_for(&manifest, &dir) {
        eprintln!("skipping the internet archive example tests: {e}");
        return None;
    }

    let data_dir = tmp
        .path()
        .join(format!("rox-plugins-archive-{tag}-{}", std::process::id()));

    Some(Host::new(HostConfig::new(
        dir,
        manifest,
        json!({}),
        data_dir,
    )))
}

fn call(host: &Host, method: &'static str, params: Value) -> Value {
    host.call(method, params, host.timeouts().listing)
        .unwrap_or_else(|e| panic!("{method}: {e}"))
}

#[test]
fn the_folder_loads_with_its_icon_radio_and_links() {
    let tmp = tempfile::tempdir().unwrap();
    let found = loader::scan(
        &[(Kind::Plugin, &examples())],
        &tmp.path()
            .join(format!("rox-plugins-cache-{}", std::process::id())),
    );
    let archive = found
        .iter()
        .find(|loaded| loaded.id == ID)
        .expect("the scan finds it");

    assert!(
        archive.runs()
            || archive
                .error
                .as_ref()
                .map(ToString::to_string)
                .as_deref()
                .is_some_and(|e| e.contains("interpreter"))
    );

    let source = archive
        .manifest
        .as_ref()
        .and_then(|m| m.capabilities.source.clone())
        .expect("it declares a source");
    assert!(source.radio && source.links);
    assert_eq!(source.icon, "icon.svg");

    let download = &source.actions[0];
    assert_eq!(download.id, "download");
    assert!(download.offered_on("track") && download.offered_on("node"));

    let again = hash::folder_hash(&archive.dir).unwrap();
    assert_eq!(archive.hash, again, "the hash is stable");
}

#[test]
fn download_refuses_what_it_cant_download_without_the_network() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "download") else {
        return;
    };

    let err = host
        .call(
            "source.action",
            json!({"action": "download", "items": ["label:some-netlabel"], "params": {}}),
            host.timeouts().listing,
        )
        .unwrap_err();
    assert!(err.contains("only a song or a release"), "{err}");

    let err = host
        .call(
            "source.job",
            json!({"job": "d999"}),
            host.timeouts().listing,
        )
        .unwrap_err();
    assert!(err.contains("no job"), "{err}");

    host.stop("test over");
}

#[test]
fn the_roots_mark_the_home_and_carry_a_notice() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "roots") else {
        return;
    };
    let before = hash::folder_hash(&examples().join(ID)).unwrap();

    host.ensure().expect("hello answers");

    let roots = call(
        &host,
        "source.browse",
        json!({"node": null, "cursor": null}),
    );
    let homes: Vec<&str> = roots["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["node"]["home"] == json!(true))
        .map(|entry| entry["node"]["id"].as_str().unwrap())
        .collect();
    assert_eq!(homes, ["home"]);
    assert!(roots["notice"]["link"]["url"].is_string());

    let after = hash::folder_hash(&examples().join(ID)).unwrap();
    assert_eq!(before, after);
}

#[test]
fn links_point_at_the_archive_and_places_have_none() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "links") else {
        return;
    };
    host.ensure().expect("hello answers");

    let link = |item: &str| call(&host, "source.link", json!({"item": item}));

    assert_eq!(
        link("item:NS050")["url"],
        "https://archive.org/details/NS050"
    );
    assert_eq!(
        link("NS050/01 Track.mp3")["url"],
        "https://archive.org/details/NS050/01%20Track.mp3"
    );
    assert!(link("genre:ambient").is_null());
    assert!(link("home").is_null());
}

const SEARCH_URL: &str = "https://archive.org/advancedsearch.php";

fn stand_in_search() -> String {
    let body = json!({
        "response": {
            "numFound": 1,
            "docs": [{
                "identifier": "NS050",
                "title": "A Release",
                "creator": "Someone",
                "downloads": 1234,
                "year": "2019",
            }],
        },
    })
    .to_string();

    format!("{}/advancedsearch.php", serve(body))
}

fn serve(body: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let address = listener.local_addr().unwrap();

    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };

            let mut head = Vec::new();
            let mut chunk = [0u8; 1024];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&chunk[..n]),
                }
            }

            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });

    format!("http://{address}")
}

fn host_searching(tmp: &tempfile::TempDir, tag: &str, search_url: &str) -> Option<Host> {
    host_reaching(tmp, tag, &[(SEARCH_URL, search_url)])
}

fn host_reaching(tmp: &tempfile::TempDir, tag: &str, swaps: &[(&str, &str)]) -> Option<Host> {
    let source = examples().join(ID);
    let root = tmp
        .path()
        .join(format!("rox-plugins-archive-{tag}-{}", std::process::id()));
    let dir = root.join(ID);
    std::fs::create_dir_all(&dir).unwrap();

    for name in ["plugin.json", "icon.svg"] {
        std::fs::copy(source.join(name), dir.join(name)).unwrap();
    }

    let mut script = std::fs::read_to_string(source.join("archive.py")).unwrap();
    for (url, stand_in) in swaps {
        assert!(script.contains(url), "{url} moved");
        script = script.replace(url, stand_in);
    }
    std::fs::write(dir.join("archive.py"), script).unwrap();

    let manifest = manifest::load(&dir, Kind::Plugin).expect("the copy's manifest loads");
    if let Err(e) = manifest::entry_for(&manifest, &dir) {
        eprintln!("skipping the internet archive example tests: {e}");
        return None;
    }

    Some(Host::new(HostConfig::new(
        dir,
        manifest,
        json!({}),
        root.join("data"),
    )))
}

#[test]
fn every_search_view_declares_the_fields_its_rows_carry() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host_searching(&tmp, "search", &stand_in_search()) else {
        return;
    };
    host.ensure().expect("hello answers");

    for view in [None, Some("all"), Some("releases"), Some("labels")] {
        let mut params = json!({"query": "release", "cursor": null});
        if let Some(view) = view {
            params["view"] = json!(view);
        }

        let page = call(&host, "source.search", params);
        let carries_downloads = page["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["node"]["values"]["downloads"] == json!(1234));
        assert_eq!(
            carries_downloads,
            view != Some("labels"),
            "{view:?}: {page}"
        );

        if let Err(e) = wire::decode::<wire::Page>(page) {
            panic!("{view:?}: {e}");
        }
    }

    host.stop("test over");
}

const METADATA_URL: &str = "https://archive.org/metadata/";

fn song(track: u32, title: &str, tags: Value) -> Value {
    let mut file = json!({
        "name": format!("{track:02}-{title}.mp3"),
        "source": "original",
        "format": "VBR MP3",
        "title": title,
        "track": format!("{track}/12"),
        "length": "200.5",
        "size": "4000000",
    });
    file.as_object_mut()
        .unwrap()
        .extend(tags.as_object().unwrap().clone());
    file
}

fn stand_in_metadata() -> String {
    // The service sends some files' `creator` encoded twice over, as on laridae031.
    let damaged = "Iambic\u{00c3}\u{0082}\u{00c2}\u{00b2}";
    let fine = [
        "Plain Name",
        "Bj\u{00f6}rk",
        "Sigur R\u{00f3}s",
        "M\u{00f6}tley Cr\u{00fc}e",
        "S\u{00e3}o Paulo",
        "Jo\u{00e3}o",
        "\u{5742}\u{672c}\u{9f8d}\u{4e00}",
        "\u{041a}\u{0438}\u{043d}\u{043e}",
    ];

    let mut files = vec![
        song(
            1,
            "Regulus",
            json!({"artist": "Iambic\u{00b2}", "creator": damaged}),
        ),
        song(2, "Touch The Sky", json!({"creator": damaged})),
        song(3, "Enigma", json!({"creator": "Bj\u{00c3}\u{00b6}rk"})),
        song(4, "Situla", json!({})),
    ];
    for (n, name) in fine.iter().enumerate() {
        files.push(song(
            5 + n as u32,
            &format!("Fine {n}"),
            json!({"creator": name}),
        ));
    }

    let body = json!({
        "metadata": {
            "identifier": "laridae031",
            "title": "iambic2 - under these stars, we'll sleep again [laridae031]",
            "creator": "iambic2",
            "subject": "ambient; electronic",
            "year": "2007",
            "licenseurl": "http://creativecommons.org/licenses/by-nc-nd/2.5/",
        },
        "files": files,
    })
    .to_string();

    format!("{}/metadata/", serve(body))
}

#[test]
fn a_release_shows_each_artist_as_its_tag_spells_it() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host_reaching(&tmp, "artists", &[(METADATA_URL, &stand_in_metadata())]) else {
        return;
    };
    host.ensure().expect("hello answers");

    let page = call(
        &host,
        "source.browse",
        json!({"node": "item:laridae031", "cursor": null}),
    );
    let artists: Vec<&str> = page["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["track"]["artist"].as_str().unwrap())
        .collect();

    assert_eq!(
        artists,
        [
            "Iambic\u{00b2}",
            "Iambic\u{00b2}",
            "Bj\u{00f6}rk",
            "iambic2",
            "Plain Name",
            "Bj\u{00f6}rk",
            "Sigur R\u{00f3}s",
            "M\u{00f6}tley Cr\u{00fc}e",
            "S\u{00e3}o Paulo",
            "Jo\u{00e3}o",
            "\u{5742}\u{672c}\u{9f8d}\u{4e00}",
            "\u{041a}\u{0438}\u{043d}\u{043e}",
        ],
        "{page}"
    );

    if let Err(e) = wire::decode::<wire::Page>(page) {
        panic!("{e}");
    }

    host.stop("test over");
}
