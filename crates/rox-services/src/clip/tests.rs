use std::path::{Path, PathBuf};
use std::time::Instant;

use rox_library::art::{Moving, animated_cover};

use super::*;

const PATIENCE: Duration = Duration::from_secs(30);

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn whole() -> Want {
    Want {
        side: 1080,
        fps: None,
        from: Duration::ZERO,
    }
}

/// Takes one frame, or fails the test instead of hanging it.
fn take(clip: &Clip) -> Result<Frame, String> {
    let asked = Instant::now();
    loop {
        match clip.frames.try_recv() {
            Ok(frame) => return frame,
            Err(async_channel::TryRecvError::Closed) => return Err("the decoder ended".into()),
            Err(async_channel::TryRecvError::Empty) => {}
        }

        assert!(asked.elapsed() < PATIENCE, "no frame came");
        std::thread::sleep(ms(2));
    }
}

fn frame(clip: &Clip) -> Frame {
    take(clip).unwrap_or_else(|e| panic!("a frame: {e}"))
}

/// Waits until the clip has filled up as far ahead as it goes.
fn settle(clip: &Clip) {
    let asked = Instant::now();
    while clip.frames.len() < AHEAD {
        assert!(asked.elapsed() < PATIENCE, "the clip never got ahead");
        std::thread::sleep(ms(2));
    }
}

fn found(dir: &Path) -> AnimatedCover {
    animated_cover(&dir.join("1.mp3")).expect("a moving cover")
}

// ── Pictures ──

/// Frames of one shade each, `delays` long.
fn gif(dir: &Path, width: u32, height: u32, delays: &[u32]) -> AnimatedCover {
    let mut out = Vec::new();
    let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
    let frames = delays.iter().enumerate().map(|(ix, delay)| {
        let shade = image::Rgba([(ix * 60 % 256) as u8, 0, 0, 255]);
        let picture = image::RgbaImage::from_pixel(width, height, shade);
        let delay = image::Delay::from_numer_denom_ms(*delay, 1);
        image::Frame::from_parts(picture, 0, 0, delay)
    });
    encoder.encode_frames(frames).unwrap();
    drop(encoder);

    std::fs::write(dir.join("cover.gif"), out).unwrap();
    found(dir)
}

#[test]
fn a_picture_past_the_caps_is_refused_by_its_size() {
    assert!(fits(4096, 4096).is_ok());
    assert!(fits(4097, 4096).is_err());
    assert!(fits(MAX_SIDE, 2).is_ok());
    assert!(fits(MAX_SIDE + 1, 1).is_err());
    assert!(fits(0, 10).is_err());
}

#[test]
fn a_frame_that_says_next_to_nothing_lasts_a_tenth_of_a_second() {
    let delay = |ms| frame_delay(image::Delay::from_numer_denom_ms(ms, 1));

    assert_eq!(delay(0), ms(100));
    assert_eq!(delay(10), ms(100));
    assert_eq!(delay(20), ms(20));
    assert_eq!(delay(40), ms(40));
}

#[test]
fn a_picture_plays_in_order_and_loops() {
    let tmp = tempfile::tempdir().unwrap();
    let clip = Clip::open(&gif(tmp.path(), 6, 4, &[100, 50, 200]), whole());

    let seen: Vec<_> = (0..7)
        .map(|_| {
            let frame = frame(&clip);
            assert_eq!((frame.width, frame.height), (6, 4));
            assert_eq!(frame.bgra.len(), 6 * 4 * 4);
            (frame.bgra[2], frame.at, frame.lasts)
        })
        .collect();

    let run = [
        (0, ms(0), ms(100)),
        (60, ms(100), ms(50)),
        (120, ms(150), ms(200)),
    ];
    assert_eq!(seen[..3], run);
    assert_eq!(seen[3..6], run);
    assert_eq!(seen[6], run[0]);
}

#[test]
fn a_clip_decodes_only_a_few_frames_ahead() {
    let tmp = tempfile::tempdir().unwrap();
    let clip = Clip::open(&gif(tmp.path(), 4, 4, &[100; 30]), whole());

    settle(&clip);
    std::thread::sleep(ms(50));
    assert_eq!(clip.frames.len(), AHEAD);
    assert!(clip.ready());
}

#[test]
fn a_clip_picks_up_where_it_was_left() {
    let tmp = tempfile::tempdir().unwrap();
    let cover = gif(tmp.path(), 4, 4, &[100, 100, 100]);
    let from = |from| Clip::open(&cover, Want { from, ..whole() });

    let clip = from(ms(200));
    assert_eq!(frame(&clip).at, ms(200));
    assert_eq!(frame(&clip).at, ms(0), "and loops from the start");

    let past = from(ms(5000));
    assert_eq!(frame(&past).at, ms(0), "a place past the end is the start");
}

#[test]
fn a_frame_is_shrunk_to_the_side_asked_for_and_never_grown() {
    assert_eq!(pictures::scaled(3840, 2160, 1080), (1080, 607));
    assert_eq!(pictures::scaled(100, 4000, 400), (10, 400));
    assert_eq!(pictures::scaled(8000, 2, 100), (100, 1));
    assert_eq!(pictures::scaled(300, 200, 1080), (300, 200));

    let tmp = tempfile::tempdir().unwrap();
    let cover = gif(tmp.path(), 40, 20, &[100, 100]);
    let clip = Clip::open(
        &cover,
        Want {
            side: 10,
            ..whole()
        },
    );
    let frame = frame(&clip);
    assert_eq!((frame.width, frame.height), (10, 5));
    assert_eq!(frame.bgra.len(), 10 * 5 * 4);
}

#[test]
fn a_picture_cut_off_partway_ends_the_clip() {
    let tmp = tempfile::tempdir().unwrap();
    let cover = gif(tmp.path(), 64, 64, &[100; 8]);
    let bytes = std::fs::read(&cover.file).unwrap();
    std::fs::write(&cover.file, &bytes[..bytes.len() * 2 / 3]).unwrap();

    let clip = Clip::open(&cover, whole());
    let ended = (0..100).find_map(|_| take(&clip).err());
    assert!(ended.is_some(), "it looped as if it were whole");
}

#[test]
fn a_failed_clip_is_left_alone_until_its_file_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let cover = gif(tmp.path(), 4, 4, &[100, 100]);
    assert!(!failed(&cover));

    note_failure(&cover, "a test said so");
    assert!(failed(&cover));

    assert!(!failed(&gif(tmp.path(), 4, 4, &[100, 100, 100])));
}

// ── Videos ──

fn ffmpeg_here(what: &str) -> bool {
    let binary = crate::ffmpeg::binary();
    if crate::ffmpeg::probe(&binary) {
        return true;
    }

    eprintln!("clip: skipping {what}, no ffmpeg on this machine");
    false
}

/// Makes a cover with ffmpeg's test picture. None where this build lacks the encoder.
fn video(dir: &Path, name: &str, source: &str, codec: &[&str]) -> Option<AnimatedCover> {
    let made = crate::ffmpeg::command(&crate::ffmpeg::binary())
        .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", source])
        .args(codec)
        .arg(dir.join(name))
        .output()
        .unwrap();
    if !made.status.success() {
        let said = String::from_utf8_lossy(&made.stderr);
        eprintln!("clip: skipping {name}, this ffmpeg can't make it: {said}");
        return None;
    }

    Some(found(dir))
}

fn mpeg4(dir: &Path, source: &str) -> Option<AnimatedCover> {
    video(dir, "cover.mp4", source, &["-c:v", "mpeg4", "-q:v", "5"])
}

/// The processes whose command line names this folder.
#[cfg(target_os = "linux")]
fn running_on(dir: &Path) -> usize {
    let dir = dir.to_string_lossy().into_owned();
    std::fs::read_dir("/proc")
        .unwrap()
        .flatten()
        .filter_map(|entry| std::fs::read(entry.path().join("cmdline")).ok())
        .filter(|line| String::from_utf8_lossy(line).contains(&dir))
        .count()
}

#[test]
fn a_video_plays_at_its_own_rate_and_loops() {
    if !ffmpeg_here("a looping video") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();

    for (name, codec) in [
        ("cover.mp4", &["-c:v", "mpeg4"][..]),
        (
            "cover.webm",
            &["-c:v", "libvpx-vp9", "-deadline", "realtime"],
        ),
    ] {
        let source = "testsrc=size=64x48:rate=10:duration=0.5";
        let Some(cover) = video(tmp.path(), name, source, codec) else {
            continue;
        };
        assert_eq!(cover.file, tmp.path().join(name));

        let clip = Clip::open(&cover, whole());
        for step in 0..23 {
            let frame = frame(&clip);
            assert_eq!((frame.width, frame.height), (64, 48));
            assert_eq!(frame.bgra.len(), 64 * 48 * 4);
            assert_eq!(frame.lasts, ms(100));
            assert_eq!(frame.at, ms(step % 5 * 100), "{name}, frame {step}");
        }

        drop(clip);
        std::fs::remove_file(&cover.file).unwrap();
    }
}

#[test]
fn a_video_picks_up_where_it_was_left_and_keeps_to_the_rate_asked_for() {
    if !ffmpeg_here("a resumed video") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let source = "testsrc=size=64x48:rate=20:duration=1";
    let Some(cover) = mpeg4(tmp.path(), source) else {
        return;
    };

    let resumed = Clip::open(
        &cover,
        Want {
            from: ms(900),
            ..whole()
        },
    );
    let places: Vec<_> = (0..4).map(|_| frame(&resumed).at).collect();
    assert_eq!(places, [ms(900), ms(950), ms(0), ms(50)]);

    let thinned = Clip::open(
        &cover,
        Want {
            side: 32,
            fps: Some(10),
            ..whole()
        },
    );
    let first = frame(&thinned);
    assert_eq!((first.width, first.height), (32, 24));
    assert_eq!(first.lasts, ms(100));
}

#[cfg(target_os = "linux")]
#[test]
fn ffmpeg_goes_with_the_clip() {
    if !ffmpeg_here("the end of a clip") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let source = "testsrc=size=320x240:rate=25:duration=4";
    let Some(cover) = mpeg4(tmp.path(), source) else {
        return;
    };

    let clip = Clip::open(&cover, whole());
    settle(&clip);
    assert_eq!(running_on(tmp.path()), 1);

    drop(clip);
    let asked = Instant::now();
    while running_on(tmp.path()) > 0 {
        assert!(asked.elapsed() < PATIENCE, "ffmpeg outlived its clip");
        std::thread::sleep(ms(5));
    }
}

/// Dropped at any point of its start, a clip leaves nothing running.
#[cfg(target_os = "linux")]
#[test]
fn a_clip_dropped_while_it_starts_leaves_nothing_behind() {
    if !ffmpeg_here("a clip dropped early") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let Some(cover) = mpeg4(tmp.path(), "testsrc=size=64x48:rate=25:duration=1") else {
        return;
    };

    for wait in 0..40 {
        let clip = Clip::open(&cover, whole());
        std::thread::sleep(ms(wait * 5));
        drop(clip);
    }

    let asked = Instant::now();
    while running_on(tmp.path()) > 0 {
        assert!(asked.elapsed() < PATIENCE, "an ffmpeg was left behind");
        std::thread::sleep(ms(5));
    }
}

/// A script under a cover's name must not get ffmpeg to open what it lists. The library refuses
/// it by its content, so this hands it over as if that had been fooled.
#[test]
fn a_script_named_like_a_video_opens_nothing() {
    if !ffmpeg_here("a playlist named cover.mp4") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let Some(real) = mpeg4(tmp.path(), "testsrc=size=64x48:rate=10:duration=1") else {
        return;
    };
    let target = tmp.path().join("target.mp4");
    std::fs::rename(&real.file, &target).unwrap();

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let remote = format!("http://{}/a.ts", listener.local_addr().unwrap());

    for script in [
        "ffconcat version 1.0\nfile target.mp4\n".to_string(),
        format!("ffconcat version 1.0\nfile '{remote}'\n"),
        format!("#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\n{remote}\n#EXT-X-ENDLIST\n"),
        format!(
            "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\n{}\n",
            target.display()
        ),
    ] {
        let file = tmp.path().join("cover.mp4");
        std::fs::write(&file, &script).unwrap();
        assert_eq!(animated_cover(&tmp.path().join("1.mp3")), None);

        for kind in [Moving::Mp4, Moving::Webm] {
            let cover = AnimatedCover {
                file: file.clone(),
                kind,
                mtime: 0,
                size: 0,
            };
            assert!(take(&Clip::open(&cover, whole())).is_err(), "{script}");
        }
    }

    assert!(listener.accept().is_err(), "something was asked for");
}

#[test]
fn what_cannot_be_played_says_so() {
    if !ffmpeg_here("broken videos") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();

    let Some(cover) = mpeg4(dir, "testsrc=size=64x48:rate=10:duration=0.1") else {
        return;
    };
    assert!(take(&Clip::open(&cover, whole())).is_err(), "one frame");

    let cover = mpeg4(dir, "testsrc=size=64x48:rate=10:duration=2").unwrap();
    let bytes = std::fs::read(&cover.file).unwrap();
    std::fs::write(&cover.file, &bytes[..bytes.len() / 2]).unwrap();
    assert!(take(&Clip::open(&cover, whole())).is_err(), "half a file");

    let cover = mpeg4(dir, "color=size=8000x4000:rate=10:duration=0.3").unwrap();
    let refused = take(&Clip::open(&cover, whole()));
    assert!(refused.is_err(), "32 megapixels");

    std::fs::remove_file(&cover.file).unwrap();
    assert!(take(&Clip::open(&cover, whole())).is_err(), "no file");
}

#[test]
fn an_awkward_file_name_is_only_ever_a_file_name() {
    if !ffmpeg_here("an awkward file name") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("-i concat;$(x) 100%d");
    std::fs::create_dir(&dir).unwrap();

    let Some(cover) = mpeg4(tmp.path(), "testsrc=size=64x48:rate=10:duration=1") else {
        return;
    };
    let file: PathBuf = dir.join("cover.mp4");
    std::fs::rename(&cover.file, &file).unwrap();

    assert!(take(&Clip::open(&found(&dir), whole())).is_ok());
}
