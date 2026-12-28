use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc;

use rox_net::providers;

use super::*;

const NO_WAIT: [Duration; 3] = [Duration::ZERO; 3];

/// A library of tracks by one artist, each titled as its file is named, with a server standing in
/// for the provider.
struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    sheets: PathBuf,
    db: PathBuf,
}

impl Fixture {
    fn new(titles: &[&str]) -> Fixture {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("music");
        std::fs::create_dir_all(&root).unwrap();
        let db = tmp.path().join("library.db");
        let conn = store::open(&db).unwrap();
        store::init_schema(&conn).unwrap();

        for title in titles {
            let path = root.join(format!("{title}.flac"));
            std::fs::write(&path, b"").unwrap();
            conn.execute(
                "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                                     disc_no, track_no, duration_ms, codec, bitrate,
                                     sample_rate, bit_depth, size, mtime)
                 VALUES (?1, ?2, 'Artist', '', 'Album', '', 0, 0, 1, 200000, 'flac', 0, 0, 0,
                         1, 1)",
                (path.to_str().unwrap(), title),
            )
            .unwrap();
        }

        Fixture {
            root,
            sheets: tmp.path().join("lyrics"),
            db,
            _tmp: tmp,
        }
    }

    fn subject(&self, title: &str) -> Subject {
        Subject::File(self.root.join(format!("{title}.flac")))
    }

    fn sheet(&self, title: &str) -> Option<String> {
        rox_library::lyrics::load(&self.subject(title), Some(&self.sheets)).map(|sheet| sheet.text)
    }

    fn run(&self, server: &Server, progress: &Progress) -> Result<Vec<Subject>, Halt> {
        self.run_with(server, progress, NO_WAIT, &|_| {})
    }

    fn run_with(
        &self,
        server: &Server,
        progress: &Progress,
        backoff: [Duration; 3],
        after: &dyn Fn(&TrackQuery),
    ) -> Result<Vec<Subject>, Halt> {
        let saved = RefCell::new(Vec::new());
        let desk = Desk {
            dir: &self.sheets,
            interval: Duration::ZERO,
            gap: Duration::ZERO,
            pacer: &Mutex::default(),
            backoff,
            providers: &|| vec!["lrclib".into()],
            ask: &|query| {
                let answer = providers::sweep_lyrics(query, Some(&server.url), &[]);
                after(query);
                answer
            },
            target: &|subject| {
                Source::Store(rox_library::lyrics::store_file(&self.sheets, subject))
            },
            saved: &|subject| saved.borrow_mut().push(subject),
        };

        run(&self.db, &desk, progress).map(|()| saved.take())
    }
}

/// Answers each request with the next of `answers` and reports the title it asked for.
struct Server {
    url: String,
    titles: mpsc::Receiver<String>,
}

impl Server {
    fn new(answers: Vec<String>) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/api/search", listener.local_addr().unwrap());
        let (asked, titles) = mpsc::channel();

        std::thread::spawn(move || {
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0u8; 4096];
                let read = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..read]).into_owned();
                let title = request
                    .split_once("track_name=")
                    .and_then(|(_, rest)| rest.split([' ', '&']).next())
                    .unwrap_or_default();

                asked.send(title.to_string()).ok();
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });

        Server { url, titles }
    }

    fn asked(&self) -> Vec<String> {
        self.titles.try_iter().collect()
    }
}

fn response(status: &str, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{headers}Connection: close\r\n\r\n{body}",
        body.len()
    )
}

fn hit(title: &str) -> String {
    let body = serde_json::json!([{
        "trackName": title, "artistName": "Artist", "albumName": "Album", "duration": 200,
        "syncedLyrics": format!("[00:01.00]{title} sung"),
    }]);

    response("200 OK", "", &body.to_string())
}

fn miss() -> String {
    response("200 OK", "", "[]")
}

#[test]
fn only_tracks_without_lyrics_are_asked_about() {
    let library = Fixture::new(&["bare", "beside", "marked"]);
    std::fs::write(library.root.join("beside.lrc"), "Mine").unwrap();
    rox_library::lyrics::set_marked_none(&library.subject("marked"), &library.sheets, true)
        .unwrap();

    let server = Server::new(vec![hit("bare")]);
    let progress = Progress::default();
    let saved = library.run(&server, &progress).unwrap();

    assert_eq!(server.asked(), ["bare"]);
    assert_eq!(saved, [library.subject("bare")]);
    assert_eq!(library.sheet("bare").unwrap(), "[00:01.00]bare sung");
    assert_eq!(library.sheet("beside").unwrap(), "Mine");
    assert!(library.sheet("marked").is_none());
    assert_eq!((progress.done(), progress.found()), (3, 1));

    let again = Progress::default();
    library.run(&Server::new(Vec::new()), &again).unwrap();
    assert_eq!(again.total(), 0, "the library knows of all three");
}

#[test]
fn an_unsure_match_isnt_saved_and_neither_it_nor_a_miss_is_asked_again() {
    let library = Fixture::new(&["one", "two"]);
    let server = Server::new(vec![hit("Another Song Entirely"), miss()]);
    let saved = library.run(&server, &Progress::default()).unwrap();

    assert_eq!(server.asked(), ["one", "two"]);
    assert!(saved.is_empty());
    assert!(library.sheet("one").is_none());

    let again = Progress::default();
    library.run(&Server::new(Vec::new()), &again).unwrap();
    assert_eq!(again.total(), 0);
}

#[test]
fn a_stopped_run_goes_on_with_what_it_left() {
    let library = Fixture::new(&["one", "three", "two"]);
    let progress = Progress::default();
    let server = Server::new(vec![miss(), hit("three")]);
    library
        .run_with(&server, &progress, NO_WAIT, &|query| {
            if query.title == "three" {
                progress.cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap();
    assert_eq!(server.asked(), ["one", "three"]);
    assert!(
        library.sheet("three").is_some(),
        "the answer in hand is kept"
    );

    let rest = Progress::default();
    let server = Server::new(vec![hit("two")]);
    library.run(&server, &rest).unwrap();
    assert_eq!(server.asked(), ["two"]);
    assert_eq!(rest.total(), 1);
}

#[test]
fn a_429_waits_as_long_as_it_says_and_asks_again() {
    let library = Fixture::new(&["one"]);
    let busy = response("429 Too Many Requests", "Retry-After: 1\r\n", "{}");
    let server = Server::new(vec![busy, hit("one")]);

    let started = Instant::now();
    library.run(&server, &Progress::default()).unwrap();

    assert!(started.elapsed() >= Duration::from_secs(1));
    assert_eq!(server.asked(), ["one", "one"]);
    assert!(library.sheet("one").is_some());
}

#[test]
fn a_provider_that_stays_busy_or_asks_for_too_long_ends_the_run() {
    let library = Fixture::new(&["one", "two"]);
    let busy = response("503 Service Unavailable", "", "");
    let server = Server::new(vec![busy; 4]);
    let ended = library.run(&server, &Progress::default());
    assert_eq!(ended, Err(Halt::Provider("service returned 503".into())));
    assert_eq!(server.asked(), ["one"; 4]);

    let long = response("429 Too Many Requests", "Retry-After: 86400\r\n", "");
    let server = Server::new(vec![long]);
    let ended = library.run(&server, &Progress::default());
    assert_eq!(ended, Err(Halt::Provider("service returned 429".into())));
}

#[test]
fn a_provider_thats_down_ends_the_run_and_costs_no_track_its_turn() {
    let library = Fixture::new(&["a", "b", "c", "d", "e"]);
    let down = response("500 Internal Server Error", "", "");
    let server = Server::new(vec![down.clone(); 4]);
    let progress = Progress::default();
    let ended = library.run(&server, &progress);

    assert_eq!(ended, Err(Halt::Provider("service returned 500".into())));
    assert_eq!(server.asked(), ["a", "b", "c", "d"]);
    assert_eq!((progress.done(), progress.failed()), (4, 4));

    // One track the provider trips over doesn't end a run.
    let server = Server::new(vec![down, miss(), miss(), miss(), miss()]);
    let progress = Progress::default();
    library.run(&server, &progress).unwrap();
    assert_eq!((progress.total(), progress.done()), (5, 5));
    assert_eq!(progress.failed(), 1);
}

#[test]
fn a_stop_cuts_a_wait_short() {
    let library = Fixture::new(&["one", "two"]);
    let down = response("500 Internal Server Error", "", "");
    let server = Server::new(vec![down]);
    let progress = Arc::new(Progress::default());
    std::thread::spawn({
        let progress = progress.clone();
        move || {
            std::thread::sleep(Duration::from_millis(200));
            progress.cancel.store(true, Ordering::Relaxed);
        }
    });

    let started = Instant::now();
    library
        .run_with(&server, &progress, BACKOFF, &|_| {})
        .unwrap();
    assert!(started.elapsed() < BACKOFF[0]);
}

#[test]
fn a_track_whose_file_isnt_there_is_left_for_another_time() {
    let library = Fixture::new(&["gone", "here"]);
    std::fs::remove_file(library.root.join("gone.flac")).unwrap();
    let server = Server::new(vec![miss()]);
    let progress = Progress::default();
    library.run(&server, &progress).unwrap();

    assert_eq!(server.asked(), ["here"]);
    assert_eq!(progress.failed(), 1);
}

#[test]
fn a_provider_switched_off_ends_the_run_without_marking_the_track() {
    let library = Fixture::new(&["one"]);
    let on = std::cell::Cell::new(true);
    let desk = Desk {
        dir: &library.sheets,
        interval: Duration::ZERO,
        gap: Duration::ZERO,
        pacer: &Mutex::default(),
        backoff: NO_WAIT,
        providers: &|| match on.replace(false) {
            true => vec!["lrclib".into()],
            false => Vec::new(),
        },
        ask: &|_| panic!("nobody is left to ask"),
        target: &|_| Source::Tag,
        saved: &|_| {},
    };

    assert_eq!(
        run(&library.db, &desk, &Progress::default()),
        Err(Halt::Off)
    );
    assert!(!library.sheets.join("no-match.txt").exists());
}

#[test]
fn a_tag_save_passes_over_formats_with_no_lyrics_tag() {
    assert!(takes(Path::new("/m/a.flac"), &Source::Tag));
    assert!(!takes(Path::new("/m/a.wav"), &Source::Tag));
    assert!(takes(
        Path::new("/m/a.wav"),
        &Source::Sidecar("/m/a.lrc".into())
    ));
}

#[test]
fn requests_keep_their_distance() {
    let library = Fixture::new(&["a", "b", "c"]);
    let desk = Desk {
        dir: &library.sheets,
        interval: Duration::from_millis(60),
        gap: Duration::from_millis(20),
        pacer: &Mutex::default(),
        backoff: NO_WAIT,
        providers: &|| vec!["lrclib".into()],
        ask: &|_| {
            Ok(LyricsAnswer {
                found: Vec::new(),
                failed: None,
            })
        },
        target: &|_| Source::Tag,
        saved: &|_| {},
    };

    let started = Instant::now();
    run(&library.db, &desk, &Progress::default()).unwrap();
    assert!(started.elapsed() >= Duration::from_millis(120));
}

#[test]
fn a_lookup_of_one_track_takes_turns_with_a_run() {
    let pacer = Mutex::default();
    let ask_twice = || {
        let desk = Desk {
            dir: Path::new(""),
            interval: Duration::from_millis(60),
            gap: Duration::ZERO,
            pacer: &pacer,
            backoff: NO_WAIT,
            providers: &Vec::new,
            ask: &|_| panic!("only the turns are taken here"),
            target: &|_| Source::Tag,
            saved: &|_| {},
        };
        assert!((0..2).all(|_| wait_turn(&desk, &Progress::default())));
    };

    let started = Instant::now();
    std::thread::scope(|scope| {
        scope.spawn(ask_twice);
        scope.spawn(ask_twice);
    });
    assert!(started.elapsed() >= Duration::from_millis(180));
}

/// A lookup of one track, by the words a caller gets.
fn look_up(library: &Fixture, title: &str, server: &Server, pacer: &Mutex<Pacer>) -> String {
    let target = LyricsTarget {
        subject: library.subject(title),
        query: TrackQuery {
            artist: "Artist".into(),
            title: title.into(),
            album: "Album".into(),
            duration_secs: Some(200.0),
        },
        plugin: None,
    };
    let desk = Desk {
        dir: &library.sheets,
        interval: Duration::ZERO,
        gap: Duration::ZERO,
        pacer,
        backoff: NO_WAIT,
        providers: &|| vec!["lrclib".into()],
        ask: &|query| providers::sweep_lyrics(query, Some(&server.url), &[]),
        target: &|subject| match title {
            "unsaveable" => Source::Sidecar(library.root.join("gone/unsaveable.lrc")),
            _ => Source::Store(rox_library::lyrics::store_file(&library.sheets, subject)),
        },
        saved: &|_| {},
    };

    use single::Outcome;
    match single::look_up(&target, &[], &desk) {
        Ok(Outcome::Held { sheet, saved }) => format!("held {saved} {}", sheet.plain()),
        Ok(Outcome::Unsaved { sheet, .. }) => format!("unsaved {}", sheet.plain()),
        Ok(Outcome::Marked) => "marked".into(),
        Ok(Outcome::Unsure(count)) => format!("unsure {count}"),
        Ok(Outcome::NoMatch) => "no match".into(),
        Err(reason) => reason,
    }
}

#[test]
fn one_track_is_looked_up_saved_and_then_held() {
    let library = Fixture::new(&["one"]);
    let pacer = Mutex::default();
    let server = Server::new(vec![hit("one")]);
    assert_eq!(
        look_up(&library, "one", &server, &pacer),
        "held true one sung"
    );
    assert_eq!(library.sheet("one").unwrap(), "[00:01.00]one sung");

    assert_eq!(
        look_up(&library, "one", &server, &pacer),
        "held false one sung"
    );
    assert_eq!(server.asked(), ["one"], "a sheet that's there asks nobody");
}

#[test]
fn a_lookup_of_one_track_says_why_it_saved_nothing() {
    let library = Fixture::new(&["one", "marked", "unsaveable", "gone"]);
    let pacer = Mutex::default();
    let server = Server::new(vec![
        hit("Another Song Entirely"),
        miss(),
        response("500 Internal Server Error", "", ""),
        hit("unsaveable"),
        response("429 Too Many Requests", "Retry-After: 60\r\n", ""),
    ]);

    assert_eq!(look_up(&library, "one", &server, &pacer), "unsure 1");
    assert_eq!(look_up(&library, "one", &server, &pacer), "no match");
    assert_eq!(
        look_up(&library, "one", &server, &pacer),
        "the lookup failed: service returned 500"
    );
    assert!(library.sheet("one").is_none());

    assert_eq!(
        look_up(&library, "unsaveable", &server, &pacer),
        "unsaved unsaveable sung"
    );

    rox_library::lyrics::set_marked_none(&library.subject("marked"), &library.sheets, true)
        .unwrap();
    assert_eq!(look_up(&library, "marked", &server, &pacer), "marked");

    std::fs::remove_file(library.root.join("gone.flac")).unwrap();
    let gone = look_up(&library, "gone", &server, &pacer);
    assert!(gone.contains("isn't there"), "{gone}");

    let busy = look_up(&library, "one", &server, &pacer);
    assert_eq!(busy, "the lookup failed: service returned 429");
    let held_off = look_up(&library, "one", &server, &pacer);
    assert!(held_off.contains("asked rox to wait"), "{held_off}");
    assert_eq!(
        server.asked().len(),
        5,
        "nothing goes out until the wait ends"
    );
}
