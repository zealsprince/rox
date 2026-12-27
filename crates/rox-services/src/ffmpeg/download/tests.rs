use std::io::Cursor;
use std::net::TcpListener;

use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;

use super::*;

const ENTRY: &str = "tool/binaries/ffmpeg-test";
const BODY: &[u8] = b"#!/bin/sh\necho 'ffmpeg version test Copyright (c) nobody'\n";

fn zipped(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body).unwrap();
    }

    zip.finish().unwrap().into_inner()
}

fn sha(bytes: &[u8]) -> &'static str {
    let hex: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    hex.leak()
}

fn build(archive: &[u8]) -> Build {
    Build {
        os: "test",
        arch: "test",
        version: "test",
        packager: Packager::Imageio,
        path: "",
        bytes: archive.len() as u64,
        sha256: sha(archive),
        entry: ENTRY,
        unpacked: BODY.len() as u64,
    }
}

/// Answers one request on loopback with `body`. Its thread isn't waited for: a connection a
/// firewall refuses never arrives.
fn serve(body: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/ffmpeg.zip", listener.local_addr().unwrap());

    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let _ = stream.read(&mut [0u8; 4096]).unwrap();
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        // A refused download hangs up before the body is through.
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&body);
    });

    url
}

struct Run {
    outcome: Result<(), Failed>,
    data: tempfile::TempDir,
}

impl Run {
    fn dir(&self) -> PathBuf {
        dir_in(self.data.path())
    }

    fn left(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.dir())
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

fn run(
    served: Vec<u8>,
    build: &Build,
    progress: &Progress,
    start: impl FnOnce(&Path) -> Result<(), String>,
) -> Run {
    let data = tempfile::tempdir().unwrap();
    let url = serve(served);

    let outcome = install_from(&url, build, &dir_in(data.path()), progress, start);

    Run { outcome, data }
}

fn starts(_: &Path) -> Result<(), String> {
    Ok(())
}

fn never(_: &Path) -> Result<(), String> {
    panic!("started a file that should have been refused");
}

#[test]
fn a_good_archive_leaves_one_file_that_starts() {
    let archive = zipped(&[("tool/readme.txt", b"hello"), (ENTRY, BODY)]);
    let run = run(archive.clone(), &build(&archive), &Progress::new(), starts);

    assert_eq!(run.outcome, Ok(()));
    assert_eq!(run.left(), [FILE]);
    assert_eq!(std::fs::read(run.dir().join(FILE)).unwrap(), BODY);

    delete_in(&run.dir()).unwrap();
    assert!(!run.dir().exists());
    delete_in(&run.dir()).unwrap();
}

#[cfg(unix)]
#[test]
fn what_lands_can_be_run() {
    let archive = zipped(&[(ENTRY, BODY)]);
    let run = run(
        archive.clone(),
        &build(&archive),
        &Progress::new(),
        |path| super::super::version(&path.to_string_lossy()).map(drop),
    );

    assert_eq!(run.outcome, Ok(()));
    assert_eq!(
        super::super::version(&run.dir().join(FILE).to_string_lossy()).as_deref(),
        Ok("ffmpeg version test")
    );
}

#[test]
fn another_archive_of_the_same_size_is_refused() {
    let expected = build(&zipped(&[(ENTRY, BODY)]));
    let mut other = BODY.to_vec();
    other[20] ^= 1;
    let run = run(
        zipped(&[(ENTRY, &other)]),
        &expected,
        &Progress::new(),
        never,
    );

    assert_eq!(run.outcome, Err(Failed::WrongFile));
    assert!(!run.dir().exists());
}

#[test]
fn an_archive_without_the_entry_is_refused() {
    let archive = zipped(&[("tool/binaries/ffprobe", BODY)]);
    let run = run(archive.clone(), &build(&archive), &Progress::new(), never);

    assert_eq!(run.outcome, Err(Failed::WrongFile));
    assert!(!run.dir().exists());
}

#[test]
fn a_file_that_is_no_archive_is_refused() {
    let page = b"<html>not found</html>".to_vec();
    let run = run(page.clone(), &build(&page), &Progress::new(), never);

    assert_eq!(run.outcome, Err(Failed::WrongFile));
    assert!(!run.dir().exists());
}

#[test]
fn a_path_in_an_entry_name_places_nothing() {
    let climbs = "../../escaped";
    let archive = zipped(&[(climbs, BODY), ("/escaped", BODY)]);
    let build = Build {
        entry: climbs,
        ..build(&archive)
    };
    let run = run(archive, &build, &Progress::new(), starts);

    assert_eq!(run.outcome, Ok(()));
    assert_eq!(run.left(), [FILE], "under rox's own name");
    assert_eq!(std::fs::read_dir(run.data.path()).unwrap().count(), 1);
}

#[test]
fn an_entry_of_another_size_is_refused() {
    let long = [BODY, &[b'#'; 600 * 1024]].concat();
    for body in [long.as_slice(), &BODY[..10]] {
        let archive = zipped(&[(ENTRY, body)]);
        let run = run(archive.clone(), &build(&archive), &Progress::new(), never);

        assert_eq!(run.outcome, Err(Failed::WrongFile), "{} bytes", body.len());
        assert!(!run.dir().exists());
    }
}

#[test]
fn an_ffmpeg_that_will_not_start_is_deleted() {
    let archive = zipped(&[(ENTRY, BODY)]);
    let run = run(
        archive.clone(),
        &build(&archive),
        &Progress::new(),
        |path| {
            assert!(path.is_file());
            Err("no such loader".into())
        },
    );

    assert_eq!(run.outcome, Err(Failed::WontRun("no such loader".into())));
    assert!(!run.dir().exists());
}

#[test]
fn stopping_leaves_nothing_whenever_it_lands() {
    let archive = zipped(&[(ENTRY, BODY)]);
    let build = build(&archive);

    // Before the first byte, and once ffmpeg is unpacked and being started.
    let data = tempfile::tempdir().unwrap();
    let progress = Progress::new();
    progress.cancel();
    assert_eq!(
        install_from(
            "http://127.0.0.1:9/",
            &build,
            &dir_in(data.path()),
            &progress,
            never
        ),
        Err(Failed::Cancelled)
    );
    assert!(!dir_in(data.path()).exists());

    let progress = Progress::new();
    let run = run(archive, &build, &progress, |_| {
        progress.cancel();
        Ok(())
    });
    assert_eq!(run.outcome, Err(Failed::Cancelled));
    assert!(!run.dir().exists());
}

#[test]
fn a_failed_run_leaves_other_files_alone() {
    let archive = zipped(&[(ENTRY, BODY)]);
    let data = tempfile::tempdir().unwrap();
    let dir = dir_in(data.path());
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), b"mine").unwrap();

    let url = serve(archive.clone());
    let outcome = install_from(&url, &build(&archive), &dir, &Progress::new(), |_| {
        Err("no".into())
    });

    assert!(outcome.is_err());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    delete_in(&dir).unwrap();
    assert!(dir.join("notes.txt").is_file());
}

#[test]
fn every_build_is_pinned() {
    for build in &BUILDS {
        assert!(download::is_sha256(build.sha256), "{}", build.path);
        assert!(build.bytes < build.unpacked, "{}", build.path);
        assert!(build.entry.contains(build.version) || build.path.contains(build.version));
        assert!(std::ptr::eq(
            Build::for_system(build.os, build.arch).unwrap(),
            build
        ));
    }

    assert!(Build::for_system("freebsd", "x86_64").is_none());
}
