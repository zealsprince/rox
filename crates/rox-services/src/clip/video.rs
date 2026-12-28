use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{ChildStdout, Stdio};
use std::time::{Duration, Instant};

use rox_library::art::{AnimatedCover, Moving};

use super::pictures::{MAX_PIXELS, fits, scaled};
use super::{Frame, Running, Sink, Want};

/// Past this a picture gains nothing, and every frame costs an upload.
const MAX_FPS: f64 = 60.0;

/// The longest first line that can still be the size and rate ffmpeg was asked for.
const HEAD_LIMIT: u64 = 1024;

/// How long ffmpeg gets to leave once its output is closed.
const LEAVES_WITHIN: Duration = Duration::from_secs(2);

const POLL: Duration = Duration::from_millis(5);

/// What the moving kinds are made with. Anything else inside a container stays unopened.
const CODECS: &str = "h264,hevc,av1,libdav1d,libaom-av1,vp8,vp9,libvpx,libvpx-vp9,mpeg4";

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shape {
    width: u32,
    height: u32,
    /// Frames a second.
    rate: f64,
}

pub(super) fn play(
    cover: &AnimatedCover,
    want: Want,
    running: &Running,
    sink: &mut Sink,
) -> Result<(), String> {
    let binary = crate::ffmpeg::binary();

    let Some(shape) = look(&binary, cover, running, sink)? else {
        return Ok(());
    };
    let (width, height) = scaled(shape.width, shape.height, want.side);
    let rate = [want.fps.map(f64::from), Some(MAX_FPS)]
        .into_iter()
        .flatten()
        .fold(shape.rate, f64::min);

    // The first run ends at the end of the file, which says how long it is. After that ffmpeg
    // does the looping, so a short clip doesn't start a process every second.
    let mut first = (want.from.as_secs_f64() * rate).round() as u64;
    let mut length = None;
    loop {
        let from = Duration::from_secs_f64(first as f64 / rate);
        let args = stream_args(
            cover,
            Shape {
                width,
                height,
                rate,
            },
            from,
            length.is_some(),
        );
        let Some(mut pixels) = start(&binary, args, running, sink)? else {
            return Ok(());
        };

        let mut index = first;
        loop {
            let mut bgra = vec![0; width as usize * height as usize * 4];
            if pixels.read_exact(&mut bgra).is_err() {
                break;
            }

            let place = length.map_or(index, |length| index % length);
            let frame = Frame {
                width,
                height,
                bgra,
                at: Duration::from_secs_f64(place as f64 / rate),
                lasts: Duration::from_secs_f64(1.0 / rate),
            };
            index += 1;
            if sink.put(frame).is_err() {
                break;
            }
        }

        drop(pixels);
        let ended = finish(running);
        if sink.gone() {
            return Ok(());
        }
        ended?;

        // A place held past the end of a file gives nothing, and the start is still to come.
        if first == 0 || sink.passed > 0 {
            sink.turn_over()?;
            length = Some(index.max(1));
        }
        first = 0;
    }
}

/// Asks ffmpeg for the picture's size and rate, as the header of the one format it writes that
/// has both. Its report on stderr is for people and changes between versions.
fn look(
    binary: &str,
    cover: &AnimatedCover,
    running: &Running,
    sink: &Sink,
) -> Result<Option<Shape>, String> {
    let Some(out) = start(binary, look_args(cover), running, sink)? else {
        return Ok(None);
    };

    let mut line = Vec::new();
    let read = BufReader::new(out)
        .take(HEAD_LIMIT)
        .read_until(b'\n', &mut line);
    running.kill();
    let _ = finish(running);
    if sink.gone() {
        return Ok(None);
    }

    read.map_err(|e| e.to_string())?;
    let shape = parse_head(&line).ok_or("ffmpeg found no picture in it")?;
    fits(shape.width, shape.height)?;
    Ok(Some(shape))
}

fn parse_head(line: &[u8]) -> Option<Shape> {
    let line = std::str::from_utf8(line).ok()?;
    let mut fields = line.trim_end().split(' ');
    if fields.next() != Some("YUV4MPEG2") {
        return None;
    }

    let (mut width, mut height, mut rate) = (None, None, None);
    for field in fields {
        if let Some(value) = field.strip_prefix('W') {
            width = value.parse().ok();
        } else if let Some(value) = field.strip_prefix('H') {
            height = value.parse().ok();
        } else if let Some(value) = field.strip_prefix('F') {
            let (over, under) = value.split_once(':')?;
            rate = Some(over.parse::<f64>().ok()? / under.parse::<f64>().ok()?);
        }
    }

    Some(Shape {
        width: width?,
        height: height?,
        rate: rate.filter(|rate| rate.is_finite() && *rate > 0.0)?,
    })
}

/// Everything ffmpeg is told about the file it reads. The protocol list leaves it nothing but
/// local files to open, and naming the container means a playlist or a concat script under a
/// cover's name is read as a broken video, never as a list of other files.
fn input_args(cover: &AnimatedCover) -> Vec<OsString> {
    let container = match cover.kind {
        Moving::Webm => "matroska",
        _ => "mov",
    };

    let mut args: Vec<OsString> = [
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "quiet",
        "-protocol_whitelist",
        "file",
        "-format_whitelist",
        container,
        "-codec_whitelist",
        CODECS,
        "-max_pixels",
    ]
    .map(OsString::from)
    .to_vec();
    args.push(MAX_PIXELS.to_string().into());

    // An MP4 can name another file as the place its samples are.
    if container == "mov" {
        args.extend(["-enable_drefs", "0"].map(OsString::from));
    }

    args.extend(["-threads", "2", "-f", container, "-i"].map(OsString::from));
    args.push(url(&cover.file));
    args.extend(["-map", "0:v:0", "-an", "-sn", "-dn"].map(OsString::from));
    args
}

/// With the protocol written out, a name with a colon isn't taken for one, and a name that
/// starts with a dash isn't taken for an option.
fn url(file: &Path) -> OsString {
    let mut url = OsString::from("file:");
    url.push(file.as_os_str());
    url
}

fn look_args(cover: &AnimatedCover) -> Vec<OsString> {
    let mut args = input_args(cover);
    args.extend(
        [
            "-frames:v",
            "1",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "yuv4mpegpipe",
            "pipe:1",
        ]
        .map(OsString::from),
    );
    args
}

fn stream_args(
    cover: &AnimatedCover,
    shape: Shape,
    from: Duration,
    looping: bool,
) -> Vec<OsString> {
    let Shape {
        width,
        height,
        rate,
    } = shape;

    let mut args = input_args(cover);
    let input = args.iter().position(|arg| arg == OsStr::new("-i"));
    let input = input.unwrap_or(args.len());
    if looping {
        args.splice(input..input, ["-stream_loop", "-1"].map(OsString::from));
    } else if !from.is_zero() {
        let from = format!("{:.3}", from.as_secs_f64());
        args.splice(input..input, [OsString::from("-ss"), from.into()]);
    }

    args.extend(
        [
            "-filter_threads",
            "1",
            "-vf",
            &format!("fps={rate:.5},scale={width}:{height}:flags=bilinear"),
            "-pix_fmt",
            "bgra",
            "-f",
            "rawvideo",
            "pipe:1",
        ]
        .map(OsString::from),
    );
    args
}

/// None when the clip is already gone, so its process was never started.
fn start(
    binary: &str,
    args: Vec<OsString>,
    running: &Running,
    sink: &Sink,
) -> Result<Option<ChildStdout>, String> {
    let mut slot = running.lock();
    if sink.gone() {
        return Ok(None);
    }

    let mut child = crate::ffmpeg::command(binary)
        .args(args)
        .stdout(Stdio::piped())
        // Never read, and ffmpeg stops once a pipe nobody reads is full.
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{binary}: {e}"))?;
    let out = child.stdout.take();
    *slot = Some(child);

    Ok(out)
}

/// Waits for the process to end and reaps it. It stays in the slot meanwhile, so a dropped clip
/// can still kill one that closed its output and then hung.
fn finish(running: &Running) -> Result<(), String> {
    let asked = Instant::now();
    loop {
        let mut slot = running.lock();
        let Some(child) = slot.as_mut() else {
            return Ok(());
        };

        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            *slot = None;
            return match status.success() {
                true => Ok(()),
                false => Err(format!("ffmpeg ended with {status}")),
            };
        }

        if asked.elapsed() > LEAVES_WITHIN {
            let _ = child.kill();
        }
        drop(slot);
        std::thread::sleep(POLL);
    }
}
