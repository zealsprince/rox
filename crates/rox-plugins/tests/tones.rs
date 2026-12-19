use std::path::{Path, PathBuf};

use rox_plugins::{Host, HostConfig, Kind, Options, Stream, hash, loader, manifest, wire};
use serde_json::{Value, json};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins")
}

fn host(tmp: &tempfile::TempDir, tag: &str) -> Option<Host> {
    let dir = examples().join("tones");
    let manifest = manifest::load(&dir, Kind::Plugin).expect("the example's manifest loads");

    if let Err(e) = manifest::entry_for(&manifest, &dir) {
        eprintln!("skipping the tones example tests: {e}");
        return None;
    }

    let data_dir = tmp
        .path()
        .join(format!("rox-plugins-tones-{tag}-{}", std::process::id()));

    Some(Host::new(HostConfig::new(
        dir,
        manifest,
        json!({}),
        data_dir,
    )))
}

fn call(host: &Host, method: &'static str, params: Value) -> Value {
    host.call(method, params, host.timeouts().sync_first)
        .unwrap_or_else(|e| panic!("{method}: {e}"))
}

#[test]
fn the_folder_loads_as_a_plugin_and_hashes() {
    let tmp = tempfile::tempdir().unwrap();
    let found = loader::scan(
        &[(Kind::Plugin, &examples())],
        &tmp.path()
            .join(format!("rox-plugins-cache-{}", std::process::id())),
    );
    let tones = found
        .iter()
        .find(|loaded| loaded.id == "tones")
        .expect("the scan finds it");

    assert!(
        tones.runs()
            || tones
                .error
                .as_ref()
                .map(ToString::to_string)
                .as_deref()
                .is_some_and(|e| e.contains("interpreter"))
    );
    assert_eq!(tones.manifest.as_ref().unwrap().api, 1);
    assert!(tones.programs.is_empty());

    let again = hash::folder_hash(&tones.dir).unwrap();
    assert_eq!(tones.hash, again, "the hash is stable");
}

#[test]
fn it_says_hello_and_lists_two_collections() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "roots") else {
        return;
    };
    let before = hash::folder_hash(&examples().join("tones")).unwrap();

    host.ensure().expect("hello answers");

    let roots = call(
        &host,
        "source.browse",
        json!({"node": null, "cursor": null}),
    );
    let nodes: Vec<(&str, bool)> = roots["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["node"]["id"].as_str().unwrap(),
                e["node"]["collection"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        nodes,
        vec![("tones", true), ("chords", true), ("notes", false)]
    );
    assert!(roots["cursor"].is_null());

    let found = call(
        &host,
        "source.search",
        json!({"query": "minor", "cursor": null}),
    );
    assert_eq!(found["entries"][0]["track"]["key"], "chord:A minor");

    host.stop("test over");

    let after = hash::folder_hash(&examples().join("tones")).unwrap();
    assert_eq!(
        before, after,
        "running it wrote nothing into its own folder"
    );
}

#[test]
fn a_sync_pages_then_answers_unchanged() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "sync") else {
        return;
    };

    let mut keys = Vec::new();
    let mut cursor = Value::Null;
    let mut pages = 0;
    let token = loop {
        let page = call(
            &host,
            "source.sync",
            json!({"collection": "tones", "token": null, "cursor": cursor}),
        );
        pages += 1;

        for track in page["tracks"].as_array().unwrap() {
            keys.push(track["key"].as_str().unwrap().to_string());
        }

        cursor = page["cursor"].clone();
        if cursor.is_null() {
            break page["token"].as_str().unwrap().to_string();
        }
        assert!(page["token"].is_null(), "only the last page carries it");
    };

    assert!(pages > 1, "the example pages its syncs");
    assert_eq!(keys.len(), 6);
    assert_eq!(keys[0], "tone:A3");

    let again = call(
        &host,
        "source.sync",
        json!({"collection": "tones", "token": token, "cursor": null}),
    );
    assert_eq!(again["unchanged"], true);

    host.stop("test over");
}

#[test]
fn a_track_reads_whole_as_a_wav_of_its_stated_length() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "read") else {
        return;
    };

    let listed = call(
        &host,
        "source.browse",
        json!({"node": "chords", "cursor": null}),
    );
    let track = &listed["entries"][0]["track"];
    let duration_ms = track["duration_ms"].as_u64().unwrap();

    let stream = Stream::open(&host, track["key"].as_str().unwrap(), Options::default()).unwrap();
    assert_eq!(stream.hint, "wav");
    assert!(stream.seekable && !stream.live);

    let mut bytes = Vec::new();
    loop {
        let chunk = stream.read_at(bytes.len() as u64, 256 * 1024).unwrap();
        if chunk.is_empty() {
            break;
        }
        bytes.extend_from_slice(&chunk);
    }
    assert_eq!(Some(bytes.len() as u64), stream.length);

    drop(stream);
    host.stop("test over");

    let (rate, frames) = decode(bytes);
    assert_eq!(frames, rate as u64 * duration_ms / 1000);
}

#[test]
fn a_chord_names_its_notes_as_chapters_and_lyrics() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "notes") else {
        return;
    };

    let chord = Stream::open(&host, "chord:A minor", Options::default()).unwrap();
    let starts: Vec<(u64, &str)> = chord
        .chapters
        .iter()
        .map(|chapter| (chapter.start_ms, chapter.title.as_str()))
        .collect();
    assert_eq!(starts, [(0, "A3"), (5000, "C4"), (10_000, "E4")]);

    let tone = Stream::open(&host, "tone:A4", Options::default()).unwrap();
    assert!(tone.chapters.is_empty());

    let sheet: wire::LyricsAnswer = wire::decode(call(
        &host,
        "source.lyrics",
        json!({"key": "chord:A minor"}),
    ))
    .unwrap();
    assert!(sheet.synced);
    assert_eq!(sheet.text, "[00:00.00]A3\n[00:05.00]C4\n[00:10.00]E4");

    let none = call(&host, "source.lyrics", json!({"key": "tone:A4"}));
    assert!(none.is_null(), "a tone has no sheet");

    drop((chord, tone));
    host.stop("test over");
}

#[test]
fn export_runs_as_a_job_and_reveals_its_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "export") else {
        return;
    };

    let manifest = manifest::load(&examples().join("tones"), Kind::Plugin).unwrap();
    let declared = &manifest.capabilities.source.unwrap().actions[0];
    assert!(declared.offered_on("track") && declared.offered_on("node"));

    let started = call(
        &host,
        "source.action",
        json!({"action": "export", "items": ["tones"], "params": {"seconds": 1}}),
    );
    let started: wire::ActionAnswer = wire::decode(started).expect("a job answer");
    let job = started.job.expect("export is a job");

    let state = loop {
        let state: wire::JobState =
            wire::decode(call(&host, "source.job", json!({"job": job}))).unwrap();
        if state.finished || state.error.is_some() {
            break state;
        }

        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    host.stop("test over");

    assert_eq!(state.error, None);
    assert_eq!((state.done, state.total), (6, 6));

    let folder = PathBuf::from(state.reveal.expect("the folder to show"));
    assert!(folder.is_absolute());
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 6);
    assert!(
        !folder.starts_with(examples()),
        "the plugin writes outside its own folder"
    );

    std::fs::remove_dir_all(folder.parent().unwrap()).ok();
}

fn level(by: Value, descending: bool) -> wire::SortLevel {
    let mut level = by;
    level["descending"] = descending.into();

    serde_json::from_value(level).unwrap()
}

/// A place's page, asked for in `sort`, and the titles it listed in order.
fn sorted_page(host: &Host, node: &str, sort: &[wire::SortLevel]) -> (wire::Page, Vec<String>) {
    let page: wire::Page = wire::decode(call(
        host,
        "source.browse",
        json!({"node": node, "cursor": null, "sort": sort}),
    ))
    .expect("the page reads");

    let titles = page
        .entries
        .iter()
        .filter_map(|entry| match entry {
            wire::Entry::Track(track) => Some(track.title.clone()),

            _ => None,
        })
        .collect();

    (page, titles)
}

#[test]
fn a_place_says_what_it_sorts_by_and_echoes_what_it_applied() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "sort") else {
        return;
    };

    let (listed, titles) = sorted_page(&host, "tones", &[]);
    assert_eq!(listed.sorts, ["title", "duration", "track_number"]);
    let hertz = &listed.fields[0];
    assert_eq!((hertz.id.as_str(), hertz.sorts), ("hertz", true));
    assert_eq!(listed.applied(&[]), Ok(Vec::new()));
    assert_eq!(titles[0], "A3, 220 Hz", "as listed, lowest first");

    let highest = [level(json!({"field": "hertz"}), true)];
    let (page, titles) = sorted_page(&host, "tones", &highest);
    assert_eq!(page.applied(&highest), Ok(highest.to_vec()));
    assert_eq!(
        titles,
        ["E5, 659 Hz", "C5, 523 Hz", "A4, 440 Hz", "E4, 330 Hz"]
    );

    let next: wire::Page = wire::decode(call(
        &host,
        "source.browse",
        json!({"node": "tones", "cursor": page.cursor, "sort": highest}),
    ))
    .unwrap();
    assert_eq!(
        next.applied(&highest),
        Ok(highest.to_vec()),
        "a later page echoes the same"
    );

    let last_track = [level(json!({"key": "track_number"}), true)];
    let (page, titles) = sorted_page(&host, "tones", &last_track);
    assert_eq!(page.applied(&last_track), Ok(last_track.to_vec()));
    assert_eq!(
        titles,
        ["E5, 659 Hz", "C5, 523 Hz", "A4, 440 Hz", "E4, 330 Hz"],
        "disc, then track, last first"
    );

    host.stop("test over");
}

#[test]
fn chords_apply_the_first_level_only_and_say_so() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "first-level") else {
        return;
    };

    let asked = [
        level(json!({"key": "title"}), true),
        level(json!({"field": "hertz"}), false),
    ];
    let (page, titles) = sorted_page(&host, "chords", &asked);
    host.stop("test over");

    assert_eq!(page.applied(&asked), Ok(asked[..1].to_vec()));
    assert_eq!(titles, ["G major", "F major", "C major", "A minor"]);
}

#[test]
fn a_track_carries_the_details_a_tone_has() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "details") else {
        return;
    };

    let page: wire::Page = wire::decode(call(
        &host,
        "source.browse",
        json!({"node": "chords", "cursor": null}),
    ))
    .expect("the host takes the details");
    let wire::Entry::Track(chord) = &page.entries[0] else {
        panic!("a chord lists as a track");
    };
    assert_eq!(
        (chord.sample_rate_hz, chord.bit_depth),
        (Some(44_100), Some(16))
    );
    assert_eq!(
        chord.comment.as_deref(),
        Some("Sine waves at 262, 330 and 392 Hz together")
    );
    assert_eq!(chord.composer, None, "nothing a tone doesn't have");

    let synced: wire::SyncPage = wire::decode(call(
        &host,
        "source.sync",
        json!({"collection": "tones", "token": null, "cursor": null}),
    ))
    .unwrap();
    assert_eq!(
        synced.tracks[0].comment.as_deref(),
        Some("A sine wave at 220 Hz"),
        "a kept row gets them too"
    );

    host.stop("test over");
}

/// The ids of the nodes a place lists.
fn node_ids(host: &Host, node: &str) -> Vec<String> {
    let page: wire::Page = wire::decode(call(
        host,
        "source.browse",
        json!({"node": node, "cursor": null}),
    ))
    .expect("the page reads");

    page.entries
        .iter()
        .filter_map(|entry| match entry {
            wire::Entry::Node(node) => Some(node.id.clone()),

            _ => None,
        })
        .collect()
}

#[test]
fn the_notes_folder_unfolds_two_levels_in_a_declared_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "folders") else {
        return;
    };

    let manifest = manifest::load(&examples().join("tones"), Kind::Plugin).unwrap();
    let tree = &manifest.capabilities.panels[0];
    assert_eq!(tree.panel_name(), Some("source tree"));
    assert_eq!(tree.preset["info"]["panel"]["root"], "notes");

    assert_eq!(
        node_ids(&host, "notes"),
        ["octave:3", "octave:4", "octave:5"]
    );
    assert_eq!(
        node_ids(&host, "octave:3"),
        ["note:F3", "note:G3", "note:A3"],
        "lowest first"
    );

    let rooted: Vec<String> = call(
        &host,
        "source.browse",
        json!({"node": "note:A3", "cursor": null}),
    )["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["track"]["key"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(rooted, ["tone:A3", "chord:A minor"]);
    assert!(
        node_ids(&host, "note:A3").is_empty(),
        "a note is the tree's last level"
    );

    host.stop("test over");
}

#[test]
fn export_lists_the_notes_in_what_was_picked() {
    let tmp = tempfile::tempdir().unwrap();
    let Some(host) = host(&tmp, "options") else {
        return;
    };

    let manifest = manifest::load(&examples().join("tones"), Kind::Plugin).unwrap();
    let export = &manifest.capabilities.source.unwrap().actions[0];
    assert_eq!(export.params["properties"]["note"]["format"], "options");

    let answer: wire::OptionsAnswer = wire::decode(call(
        &host,
        "source.options",
        json!({"action": "export", "field": "note", "items": ["chord:A minor", "tone:E5"]}),
    ))
    .expect("the options read");
    let values: Vec<&str> = answer.options.iter().map(|o| o.value.as_str()).collect();
    assert_eq!(values, ["all", "A3", "C4", "E4", "E5"]);

    let started: wire::ActionAnswer = wire::decode(call(
        &host,
        "source.action",
        json!({"action": "export", "items": ["chords"], "params": {"seconds": 1, "note": "C4"}}),
    ))
    .unwrap();
    let job = started.job.expect("export is a job");

    let state = loop {
        let state: wire::JobState =
            wire::decode(call(&host, "source.job", json!({"job": job}))).unwrap();
        if state.finished || state.error.is_some() {
            break state;
        }

        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    host.stop("test over");

    assert_eq!(state.error, None);
    assert_eq!(state.total, 3, "C4 is in three of the chords");

    let folder = PathBuf::from(state.reveal.unwrap());
    let mut written: Vec<String> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    written.sort();
    assert_eq!(
        written,
        [
            "chord A minor C4.wav",
            "chord C major C4.wav",
            "chord F major C4.wav"
        ]
    );
}

fn decode(bytes: Vec<u8>) -> (u32, u64) {
    let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("wav");

    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            source,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .expect("the WAV probes");

    let track = format.default_track(TrackType::Audio).unwrap();
    let id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .unwrap()
        .audio()
        .unwrap()
        .clone();
    let rate = params.sample_rate.unwrap();

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .expect("a decoder for it");

    let mut frames = 0u64;
    while let Some(packet) = format.next_packet().expect("packets read") {
        if packet.track_id == id {
            frames += decoder.decode(&packet).expect("packets decode").frames() as u64;
        }
    }

    (rate, frames)
}
