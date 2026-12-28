use std::fs::File;
use std::io::{BufRead, BufReader, Seek};
use std::time::Duration;

use image::{AnimationDecoder, ImageDecoder, ImageFormat, Limits, RgbaImage};
use rox_library::art::{AnimatedCover, Moving};

use super::{Frame, Gone, Sink, Want};

pub const MAX_PIXELS: u64 = 4096 * 4096;

pub const MAX_SIDE: u32 = 8192;

/// Browsers play a GIF frame that says 0 or 10 ms this way too.
const SHORT_FRAME: Duration = Duration::from_millis(20);
const SHORT_FRAME_AS: Duration = Duration::from_millis(100);

pub fn frame_delay(delay: image::Delay) -> Duration {
    let delay = Duration::from(delay);
    if delay < SHORT_FRAME {
        SHORT_FRAME_AS
    } else {
        delay
    }
}

pub fn fits(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("it has no pixels".into());
    }

    if width > MAX_SIDE || height > MAX_SIDE || width as u64 * height as u64 > MAX_PIXELS {
        return Err(format!("{width} by {height} is past the image cap"));
    }

    Ok(())
}

/// The sides a decoder is held to, since a header that passed [`fits`] could lie.
pub fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits
}

/// A picture's frames, decoded one at a time as they're asked for. None for a format that never
/// moves, and for a still in one that can.
pub fn frames<'a, R: BufRead + Seek + 'a>(
    source: R,
    format: Option<ImageFormat>,
    limits: Limits,
) -> Result<Option<image::Frames<'a>>, String> {
    let fail = |e: image::ImageError| e.to_string();

    let frames = match format {
        Some(ImageFormat::Gif) => {
            let mut decoder = image::codecs::gif::GifDecoder::new(source).map_err(fail)?;
            decoder.set_limits(limits).map_err(fail)?;
            decoder.into_frames()
        }

        Some(ImageFormat::Png) => {
            let mut decoder = image::codecs::png::PngDecoder::new(source).map_err(fail)?;
            decoder.set_limits(limits).map_err(fail)?;
            if !decoder.is_apng().map_err(fail)? {
                return Ok(None);
            }
            decoder.apng().map_err(fail)?.into_frames()
        }

        Some(ImageFormat::WebP) => {
            let mut decoder = image::codecs::webp::WebPDecoder::new(source).map_err(fail)?;
            if !decoder.has_animation() {
                return Ok(None);
            }
            decoder.set_limits(limits).map_err(fail)?;
            decoder.into_frames()
        }

        _ => return Ok(None),
    };

    Ok(Some(frames))
}

pub(super) fn play(cover: &AnimatedCover, want: Want, sink: &mut Sink) -> Result<(), String> {
    let format = match cover.kind {
        Moving::Gif => ImageFormat::Gif,
        Moving::Png => ImageFormat::Png,
        Moving::Webp => ImageFormat::WebP,
        Moving::Mp4 | Moving::Webm => return Err("it's a video".into()),
    };

    let mut from = want.from;
    loop {
        if run(cover, format, want.side, from, sink)?.is_err() {
            return Ok(());
        }
        // The held place can be past the end of a file that was swapped for a shorter one.
        if from.is_zero() || sink.passed > 0 {
            sink.turn_over()?;
        }
        from = Duration::ZERO;
    }
}

/// One run through the clip, read from the file again each time.
fn run(
    cover: &AnimatedCover,
    format: ImageFormat,
    side: u32,
    from: Duration,
    sink: &mut Sink,
) -> Result<Result<(), Gone>, String> {
    let open = || {
        File::open(&cover.file)
            .map(BufReader::new)
            .map_err(|e| e.to_string())
    };

    let (width, height) = image::ImageReader::with_format(open()?, format)
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    fits(width, height)?;

    let Some(frames) = frames(open()?, Some(format), limits())? else {
        return Err("it doesn't move".into());
    };

    let mut at = Duration::ZERO;
    for frame in frames {
        let frame = frame.map_err(|e| e.to_string())?;
        if sink.gone() {
            return Ok(Err(Gone));
        }

        let start = at;
        let lasts = frame_delay(frame.delay());
        at += lasts;
        if at <= from {
            continue;
        }

        let (width, height, bgra) = shrunk(frame.into_buffer(), side);
        let frame = Frame {
            width,
            height,
            bgra,
            at: start,
            lasts,
        };
        if sink.put(frame).is_err() {
            return Ok(Err(Gone));
        }
    }

    Ok(Ok(()))
}

fn shrunk(picture: RgbaImage, side: u32) -> (u32, u32, Vec<u8>) {
    let (width, height) = scaled(picture.width(), picture.height(), side);

    let mut picture = match (width, height) == picture.dimensions() {
        true => picture,
        false => image::imageops::thumbnail(&picture, width, height),
    };
    for pixel in picture.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }

    (width, height, picture.into_raw())
}

/// A size shrunk until its longest side is `side`. Never a larger one.
pub(super) fn scaled(width: u32, height: u32, side: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= side {
        return (width, height);
    }

    let shrink = |length: u32| {
        let scaled = u64::from(length) * u64::from(side) / u64::from(longest);
        (scaled as u32).max(1)
    };
    (shrink(width), shrink(height))
}
