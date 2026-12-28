//! A silent moving picture, decoded as it plays: GIF, animated PNG and animated WebP here, MP4
//! and WebM by the user's ffmpeg. A clip loops for as long as somebody takes its frames, and
//! holds only a few of them ahead, so it costs the same memory however long it runs.
//!
//! The file is untrusted. It's refused past a size, and a video only ever reaches ffmpeg as the
//! one container its content says it is.

mod pictures;
mod video;

use std::collections::HashMap;
use std::process::Child;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use async_channel::{Receiver, Sender};
use rox_library::art::AnimatedCover;

pub use pictures::{MAX_PIXELS, MAX_SIDE, fits, frame_delay, frames, limits};

/// Frames decoded ahead of the one on show. At 30 a second these cover the moment ffmpeg takes
/// to start its second pass.
const AHEAD: usize = 3;

/// One frame, straight BGRA, already at the size it was asked for.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    /// How far into the clip it starts.
    pub at: Duration,
    pub lasts: Duration,
}

/// What to decode a clip as.
#[derive(Clone, Copy, Debug)]
pub struct Want {
    /// The longest side of a frame. A clip that's smaller keeps its own size.
    pub side: u32,
    /// The most frames a second worth having. Only a video is thinned to it.
    pub fps: Option<u32>,
    /// How far in the first frame should be.
    pub from: Duration,
}

/// Dropping it ends the decoding, and ffmpeg with it.
pub struct Clip {
    frames: Receiver<Result<Frame, String>>,
    child: Arc<Running>,
}

impl Clip {
    pub fn open(cover: &AnimatedCover, want: Want) -> Clip {
        let (out, frames) = async_channel::bounded(AHEAD);
        let child = Arc::new(Running::default());

        let cover = cover.clone();
        let running = child.clone();
        let started = std::thread::Builder::new()
            .name("rox-clip".into())
            .spawn(move || {
                let mut sink = Sink::new(out.clone(), want);
                let ended = match cover.kind.is_video() {
                    true => video::play(&cover, want, &running, &mut sink),
                    false => pictures::play(&cover, want, &mut sink),
                };
                if let Err(reason) = ended {
                    let _ = out.send_blocking(Err(reason));
                }
            });
        if let Err(e) = started {
            log::warn!("clip: no thread to decode on: {e}");
        }

        Clip { frames, child }
    }

    /// The next frame, or why there won't be one.
    pub async fn next(&self) -> Result<Frame, String> {
        self.frames
            .recv()
            .await
            .unwrap_or_else(|_| Err("the decoder ended".into()))
    }

    /// Whether a frame is waiting to be taken.
    pub fn ready(&self) -> bool {
        !self.frames.is_empty()
    }
}

impl Drop for Clip {
    fn drop(&mut self) {
        // Closed first: a decoder about to start a process looks at this under the same lock
        // the kill takes, so none can start after it.
        self.frames.close();
        self.child.kill();
    }
}

/// The process a clip decodes with, while it has one.
#[derive(Default)]
struct Running(Mutex<Option<Child>>);

impl Running {
    fn lock(&self) -> MutexGuard<'_, Option<Child>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn kill(&self) {
        if let Some(child) = self.lock().as_mut() {
            let _ = child.kill();
        }
    }
}

/// Where a decoder puts its frames. It waits while the clip is as far ahead as it goes.
struct Sink {
    out: Sender<Result<Frame, String>>,
    /// The first frame of a clip played from its start, until a second one shows that it moves.
    first: Option<Frame>,
    proven: bool,
    passed: usize,
}

/// The clip was dropped, so there's nobody left to decode for.
struct Gone;

impl Sink {
    fn new(out: Sender<Result<Frame, String>>, want: Want) -> Sink {
        Sink {
            out,
            first: None,
            proven: !want.from.is_zero(),
            passed: 0,
        }
    }

    fn gone(&self) -> bool {
        self.out.is_closed()
    }

    fn put(&mut self, frame: Frame) -> Result<(), Gone> {
        self.passed += 1;
        if self.proven {
            return self.send(frame);
        }

        let Some(first) = self.first.take() else {
            self.first = Some(frame);
            return Ok(());
        };
        self.proven = true;
        self.send(first)?;
        self.send(frame)
    }

    fn send(&self, frame: Frame) -> Result<(), Gone> {
        self.out.send_blocking(Ok(frame)).map_err(|_| Gone)
    }

    /// Called at the end of each run through the clip. Without it a clip with no frames, or one
    /// a decoder can't get past, would be started over as fast as the machine can.
    fn turn_over(&mut self) -> Result<(), String> {
        if !self.proven {
            return Err("it has fewer than two frames".into());
        }
        if std::mem::take(&mut self.passed) == 0 {
            return Err("a run through it gave no frames".into());
        }

        Ok(())
    }
}

/// A clip that can't be played, and the ffmpeg it failed with. An unchanged file isn't tried
/// again until rox restarts, unless another ffmpeg is there to try.
static FAILED: OnceLock<Mutex<HashMap<AnimatedCover, Option<String>>>> = OnceLock::new();

fn failures() -> MutexGuard<'static, HashMap<AnimatedCover, Option<String>>> {
    FAILED
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn decoder(cover: &AnimatedCover) -> Option<String> {
    cover.kind.is_video().then(crate::ffmpeg::binary)
}

pub fn note_failure(cover: &AnimatedCover, reason: &str) {
    log::warn!("clip: {} won't play: {reason}", cover.file.display());
    failures().insert(cover.clone(), decoder(cover));
}

pub fn failed(cover: &AnimatedCover) -> bool {
    let known = failures().get(cover).cloned();
    known.is_some_and(|with| with == decoder(cover))
}

#[cfg(test)]
mod tests;
