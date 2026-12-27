//! The hard line is [`fill`], which every backend calls: no allocation, no lock, no logging, no I/O.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::scratch::Scratch;
use crate::shared::Shared;

#[cfg(target_os = "linux")]
mod alsa;
#[cfg(target_os = "macos")]
mod coreaudio;

mod owned;
mod rest;
mod wasapi;

pub use owned::{Hold, Opened, Opening, Released, open_owned, owned};
pub use rest::Rest;

/// Room for the longest preview, the deepest the ring is ever filled. How full it gets is the
/// decode thread's call (`latency::fill_limit`), so the allocation alone changes nothing that's
/// heard.
const RING_SECS: f64 = crate::latency::AUDITION_MS as f64 / 1000.0;
/// Right after exclusive releases a device, CoreAudio refuses queries while it relocks the clock
/// (OSStatus 56), so a shared open retries for a second instead of failing on a transient.
const OPEN_TRIES: u32 = 20;
const OPEN_STEP: Duration = Duration::from_millis(50);

const TAP_SAMPLES: usize = 16384;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
const NO_EXCLUSIVE: &str = "exclusive output isn't built for this platform yet";

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Mode {
    #[default]
    Shared,
    Exclusive,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Request {
    pub mode: Mode,
    pub device: Option<String>,
    pub rate: Option<u32>,
    pub format: Option<String>,
    pub period_ms: Option<f64>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Negotiated {
    pub mode: Mode,
    pub device: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub format: String,
    pub fallback: Option<String>,
}

pub trait OutputStream {
    /// Stops the device's clock with the stream still open. An error means this stream has to
    /// keep running.
    fn rest(&self) -> Result<(), String> {
        Err("this output can't rest".into())
    }

    fn wake(&self) -> Result<(), String> {
        Ok(())
    }
}

/// WASAPI stops its client, CoreAudio its unit, and both hold what was written. ALSA pauses
/// where the device can and says so where it can't.
impl OutputStream for Stream {
    fn rest(&self) -> Result<(), String> {
        self.pause().map_err(|e| e.to_string())
    }

    fn wake(&self) -> Result<(), String> {
        self.play().map_err(|e| e.to_string())
    }
}

pub struct OpenOutput {
    pub stream: Box<dyn OutputStream>,
    pub negotiated: Negotiated,
    pub sample_rate: u32,
    pub ring_frames: usize,
    pub producer: Producer<f32>,
    pub tap: Consumer<f32>,
}

pub fn devices(mode: Mode) -> Vec<Device> {
    match mode {
        Mode::Shared => shared_devices(),
        Mode::Exclusive => exclusive_devices(),
    }
}

pub fn open(request: &Request, shared: &Arc<Shared>) -> Result<OpenOutput, String> {
    if request.mode == Mode::Exclusive {
        match open_exclusive(request, shared) {
            Ok(out) => return Ok(out),
            Err(e) => {
                log::warn!("exclusive output: {e}; falling back to shared");
                let mut out = open_shared_settled(request, shared)?;
                out.negotiated.fallback = Some(e);
                return Ok(out);
            }
        }
    }
    open_shared_settled(request, shared)
}

fn open_shared_settled(request: &Request, shared: &Arc<Shared>) -> Result<OpenOutput, String> {
    let mut tries = 0;
    loop {
        match open_shared(request, shared) {
            Ok(out) => return Ok(out),
            Err(e) => {
                tries += 1;
                if tries >= OPEN_TRIES {
                    return Err(e);
                }
                log::warn!("audio output: {e}; retrying");
                std::thread::sleep(OPEN_STEP);
            }
        }
    }
}

fn rings(
    rate: u32,
) -> (
    usize,
    Producer<f32>,
    Consumer<f32>,
    Producer<f32>,
    Consumer<f32>,
) {
    let ring_frames = (rate as f64 * RING_SECS) as usize;
    let (producer, ring) = RingBuffer::<f32>::new(ring_frames * 2);
    let (tap_tx, tap) = RingBuffer::<f32>::new(TAP_SAMPLES);
    (ring_frames, producer, ring, tap_tx, tap)
}

#[cfg(target_os = "linux")]
fn open_exclusive(request: &Request, shared: &Arc<Shared>) -> Result<OpenOutput, String> {
    alsa::open(request, shared)
}

#[cfg(target_os = "macos")]
fn open_exclusive(request: &Request, shared: &Arc<Shared>) -> Result<OpenOutput, String> {
    coreaudio::open(request, shared)
}

#[cfg(target_os = "windows")]
fn open_exclusive(request: &Request, shared: &Arc<Shared>) -> Result<OpenOutput, String> {
    wasapi::open(request, shared)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn open_exclusive(_request: &Request, _shared: &Arc<Shared>) -> Result<OpenOutput, String> {
    Err(NO_EXCLUSIVE.into())
}

#[cfg(target_os = "linux")]
fn exclusive_devices() -> Vec<Device> {
    alsa::devices()
}

#[cfg(target_os = "macos")]
fn exclusive_devices() -> Vec<Device> {
    coreaudio::devices()
}

#[cfg(target_os = "windows")]
fn exclusive_devices() -> Vec<Device> {
    wasapi::devices()
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn exclusive_devices() -> Vec<Device> {
    Vec::new()
}

pub fn exclusive_supported() -> bool {
    cfg!(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows"
    ))
}

/// Never through Display: cpal 0.18's Display turns a failed query into a `to_string` panic,
/// and on macOS a device mid-transition fails it.
fn device_name(device: &cpal::Device) -> Option<String> {
    device
        .description()
        .ok()
        .map(|desc| desc.name().to_string())
}

fn shared_devices() -> Vec<Device> {
    let host = cpal::default_host();
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for device in devices {
        let Some(name) = device_name(&device) else {
            continue;
        };
        if out.iter().any(|d: &Device| d.id == name) {
            continue;
        }
        out.push(Device {
            id: name.clone(),
            name,
        });
    }
    out
}

fn open_shared(request: &Request, shared: &Arc<Shared>) -> Result<OpenOutput, String> {
    let host = cpal::default_host();

    let picked = request.device.as_deref().and_then(|want| {
        host.output_devices()
            .ok()?
            .find(|d| device_name(d).as_deref() == Some(want))
    });
    let device = picked
        .or_else(|| host.default_output_device())
        .ok_or("no default output device")?;
    let name = device_name(&device).unwrap_or_else(|| "unnamed device".into());
    let supported = device
        .default_output_config()
        .map_err(|e| format!("no default output config: {e}"))?;
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let sample_rate = config.sample_rate;

    let (ring_frames, producer, ring, tap_tx, tap) = rings(sample_rate);

    let stream = match sample_format {
        SampleFormat::F32 => build::<f32>(&device, &config, shared.clone(), ring, tap_tx),
        SampleFormat::I16 => build::<i16>(&device, &config, shared.clone(), ring, tap_tx),
        SampleFormat::U16 => build::<u16>(&device, &config, shared.clone(), ring, tap_tx),
        SampleFormat::I32 => build::<i32>(&device, &config, shared.clone(), ring, tap_tx),
        other => return Err(format!("unsupported device sample format {other}")),
    }?;
    stream.play().map_err(|e| format!("stream play: {e}"))?;

    #[cfg(target_os = "linux")]
    crate::rt::promote_named("cpal_alsa_out");

    Ok(OpenOutput {
        stream: Box::new(stream),
        negotiated: Negotiated {
            mode: Mode::Shared,
            device: name,
            sample_rate,
            channels: config.channels,
            format: sample_format.to_string(),
            fallback: None,
        },
        sample_rate,
        ring_frames,
        producer,
        tap,
    })
}

fn build<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    shared: Arc<Shared>,
    mut ring: Consumer<f32>,
    mut tap: Producer<f32>,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let device_channels = config.channels as usize;

    let err_shared = shared.clone();

    let callback = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
        fill(data, device_channels, &shared, &mut ring, &mut tap);
    };

    let err_fn = move |err: cpal::Error| {
        // The stream is dead. Flag it so the app reopens, or the ring fills and the UI freezes on "playing".
        // Logging is fine: this is the error thread, not the data path.
        log::error!("stream error: {err}");
        err_shared.device_lost.store(true, Ordering::Release);
    };

    device
        .build_output_stream(*config, callback, err_fn, None)
        .map_err(|e| format!("build_output_stream: {e}"))
}

/// Runs on the real-time thread: no allocation, no lock, no logging, no I/O.
/// Every backend calls this, so "bit-perfect" means one thing.
pub(crate) fn fill<T>(
    data: &mut [T],
    device_channels: usize,
    shared: &Shared,
    ring: &mut Consumer<f32>,
    tap: &mut Producer<f32>,
) where
    T: SizedSample + FromSample<f32>,
{
    // A seek or skip is in flight: discard what was queued, play silence, don't advance the clock.
    // Exactly once per epoch; the ack tells the decode thread the ring is clear.
    let seq = shared.flush_seq.load(Ordering::Acquire);
    if seq != shared.flush_ack.load(Ordering::Relaxed) {
        if let Ok(stale) = ring.read_chunk(ring.slots()) {
            stale.commit_all();
        }
        let at = shared.frames_consumed.load(Ordering::Relaxed);
        let wound = shared
            .scratch
            .get()
            .is_some_and(|scratch| scratch.flushed(at));
        shared.flush_ack.store(seq, Ordering::Release);

        // A wind under a held disc: the hand keeps playing what the record has.
        if !wound {
            data.fill(T::from_sample(0.0f32));
            return;
        }
    }

    let playing = shared.playing.load(Ordering::Relaxed);
    let volume = f32::from_bits(shared.volume_bits.load(Ordering::Relaxed));
    let scratch = shared.scratch.get();

    // A hand on the record plays from what was kept, paused or not. The ring gets the rest of
    // the block back once the head has played its way up to it.
    let data = match scratch.filter(|scratch| scratch.engaged()) {
        Some(scratch) => {
            let done = scratched(data, device_channels, shared, scratch, ring, tap, volume);
            &mut data[done..]
        }
        None => data,
    };
    if data.is_empty() {
        return;
    }

    // A preview reads on from the front of the ring and leaves everything in it.
    let len = shared.audition_len.load(Ordering::Acquire);
    let at = shared.audition_at.load(Ordering::Relaxed);
    let auditioning = !playing && at < len;

    if !playing && !auditioning {
        data.fill(T::from_sample(0.0f32));
        return;
    }

    let silence = T::from_sample(0.0f32);

    // Whole frames only, so interleaving can't slip; a dry ring is an underrun, silence and not counted.
    // One chunk off the ring rather than a pop per sample: a fence per callback, not two per frame.
    let mut frames = data.chunks_exact_mut(device_channels);
    let (skip, want) = if auditioning {
        let left = usize::try_from(len - at).unwrap_or(usize::MAX);
        (at as usize, frames.len().min(left))
    } else {
        (0, frames.len())
    };
    let take = want.min((ring.slots() / 2).saturating_sub(skip));
    let skip = if take == 0 { 0 } else { skip };
    let Ok(chunk) = ring.read_chunk((skip + take) * 2) else {
        data.fill(silence);
        return;
    };
    let (head, tail) = chunk.as_slices();
    let in_head = head.len().min(skip * 2);
    let (head, tail) = (&head[in_head..], &tail[skip * 2 - in_head..]);
    let mut samples = head.iter().chain(tail).copied();

    // Lossy tap: drop, never wait. Whole frames, or a single free slot would misalign the tap for good.
    // Pre-volume, so the visualizers read the program, chain DSP included.
    let tapped = take.min(tap.slots() / 2);
    if let Ok(room) = tap.write_chunk_uninit(tapped * 2) {
        room.fill_from_iter(samples.clone().take(tapped * 2));
    }

    if let Some(scratch) = scratch.filter(|_| !auditioning) {
        let from = shared.frames_consumed.load(Ordering::Relaxed);
        scratch.keep(from, samples.clone());
    }

    let mut frames_out: u64 = 0;
    for frame in frames.by_ref().take(take) {
        let (Some(l), Some(r)) = (samples.next(), samples.next()) else {
            break;
        };

        put(frame, l, r, volume);
        frames_out += 1;
    }

    for frame in frames.by_ref() {
        frame.fill(silence);
    }
    frames.into_remainder().fill(silence);

    if auditioning {
        // Lost to a preview that began meanwhile, which counts from zero.
        let _ = shared.audition_at.compare_exchange(
            at,
            at + frames_out,
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
        return;
    }

    chunk.commit_all();
    if frames_out > 0 {
        shared
            .frames_consumed
            .fetch_add(frames_out, Ordering::Relaxed);
    }
}

/// One stereo frame onto the device's channels, at the volume.
fn put<T>(frame: &mut [T], l: f32, r: f32, volume: f32)
where
    T: SizedSample + FromSample<f32>,
{
    let (l, r) = if volume == 1.0 {
        (l, r)
    } else {
        (l * volume, r * volume)
    };

    match frame.len() {
        1 => frame[0] = T::from_sample((l + r) * 0.5),
        _ => {
            frame[0] = T::from_sample(l);
            frame[1] = T::from_sample(r);
            frame[2..].fill(T::from_sample(0.0f32));
        }
    }
}

/// Plays a block from the record under a hand, and says how much of `data` it filled: all of
/// it, unless the head got back to the ring partway through.
fn scratched<T>(
    data: &mut [T],
    device_channels: usize,
    shared: &Shared,
    scratch: &Scratch,
    ring: &mut Consumer<f32>,
    tap: &mut Producer<f32>,
    volume: f32,
) -> usize
where
    T: SizedSample + FromSample<f32>,
{
    const BLOCK: usize = 256;

    let playing = shared.playing.load(Ordering::Relaxed);
    let total = data.len() / device_channels;
    let mut buf = [0.0f32; BLOCK * 2];
    let mut done = 0;

    while done < total {
        let want = (total - done).min(BLOCK);
        let got = scratch.render(&mut buf[..want * 2], ring, &shared.frames_consumed, playing);
        let heard = &buf[..got * 2];

        // The visualizers read what's heard, as they do off the ring.
        let tapped = got.min(tap.slots() / 2);
        if let Ok(room) = tap.write_chunk_uninit(tapped * 2) {
            room.fill_from_iter(heard[..tapped * 2].iter().copied());
        }

        let frames = data[done * device_channels..].chunks_exact_mut(device_channels);
        for (frame, pair) in frames.zip(heard.as_chunks::<2>().0) {
            put(frame, pair[0], pair[1], volume);
        }
        done += got;

        if got < want {
            return done * device_channels;
        }
    }

    data[total * device_channels..].fill(T::from_sample(0.0f32));
    data.len()
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    fn primed(frames: usize) -> (Arc<Shared>, Consumer<f32>, Producer<f32>, Consumer<f32>) {
        let shared = Arc::new(Shared::new(1));
        let (mut producer, ring) = RingBuffer::<f32>::new(frames * 2);
        let (tap_tx, tap) = RingBuffer::<f32>::new(frames * 2);
        for i in 0..frames {
            producer.push(i as f32 + 1.0).unwrap();
            producer.push(-(i as f32) - 1.0).unwrap();
        }
        (shared, ring, tap_tx, tap)
    }

    fn drain(tap: &mut Consumer<f32>) -> Vec<f32> {
        let mut out = Vec::new();
        while let Ok(s) = tap.pop() {
            out.push(s);
        }
        out
    }

    /// A second of ring at 48 kHz, frame `n` holding `n + 1`, with the record a hand turns.
    fn on_the_deck() -> (Arc<Shared>, Consumer<f32>, Producer<f32>, Consumer<f32>) {
        let (shared, ring, tap_tx, tap) = primed(48_000);
        shared.scratch.get_or_init(|| Scratch::new(48_000));
        shared
            .segments
            .lock()
            .unwrap()
            .push(crate::shared::Segment {
                at_frame: 0,
                track: 0,
                track_frame: 0,
                speed: 1.0,
            });
        (shared, ring, tap_tx, tap)
    }

    #[test]
    fn a_hand_on_the_disc_plays_the_record_backwards_and_the_clock_goes_with_it() {
        let (shared, mut ring, mut tap_tx, mut tap) = on_the_deck();
        let scratch = shared.scratch.get().unwrap();
        let mut data = [0.0f32; 512];

        // Half a second plays, and is kept as it goes.
        for _ in 0..94 {
            fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        }
        drain(&mut tap);
        let (_, before) = shared.position(48_000).unwrap();
        assert!((before - 0.501).abs() < 0.001, "{before}");

        // The disc is taken and turned back a quarter of a second.
        scratch.take();
        let mut heard = Vec::new();
        for _ in 0..94 {
            scratch.turn(-12_000.0, 0.0);
            fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
            heard.extend(data.iter().step_by(2).copied());
        }

        let (_, held) = shared.position(48_000).unwrap();
        assert!((held - 0.251).abs() < 0.005, "the clock reads {held}");
        assert!(heard[2_000..6_000].windows(2).all(|pair| pair[1] < pair[0]));
        assert_eq!(
            drain(&mut tap).len(),
            heard.len() * 2,
            "the visualizers hear it"
        );

        // Let go, it plays back up to the ring and on, with no frame lost or played twice.
        scratch.let_go();
        heard.clear();
        for _ in 0..80 {
            fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
            heard.extend(data.iter().step_by(2).copied());
        }

        let settled = &heard[12_000..];
        assert!(settled.windows(2).all(|pair| pair[1] - pair[0] == 1.0));
        assert!(settled[0] < 24_064.0 && *settled.last().unwrap() > 24_064.0);
        assert_eq!(
            shared.heard_frame(),
            shared.frames_consumed.load(Ordering::Relaxed)
        );
    }

    #[test]
    fn a_flush_under_a_hand_puts_the_head_back_on_the_ring() {
        let (shared, mut ring, mut tap_tx, _tap) = on_the_deck();
        let scratch = shared.scratch.get().unwrap();
        let mut data = [0.0f32; 512];

        for _ in 0..40 {
            fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        }
        scratch.take();
        for _ in 0..40 {
            scratch.turn(-4_800.0, 0.0);
            fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        }
        assert!(scratch.behind() > 4_000);
        scratch.let_go();

        shared.flush_seq.fetch_add(1, Ordering::Release);
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(scratch.behind(), 0);
        assert!(data.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn unity_volume_passes_samples_through() {
        let (shared, mut ring, mut tap_tx, _tap) = primed(2);
        let mut data = [0.0f32; 4];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [1.0, -1.0, 2.0, -2.0]);
        assert_eq!(shared.frames_consumed.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn volume_scales_below_unity() {
        let (shared, mut ring, mut tap_tx, _tap) = primed(1);
        shared
            .volume_bits
            .store(0.5f32.to_bits(), Ordering::Relaxed);
        let mut data = [0.0f32; 2];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [0.5, -0.5]);
    }

    #[test]
    fn paused_emits_silence_and_keeps_the_ring() {
        let (shared, mut ring, mut tap_tx, _tap) = primed(1);
        shared.playing.store(false, Ordering::Relaxed);
        let mut data = [9.0f32; 2];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [0.0, 0.0]);
        assert_eq!(ring.slots(), 2);
        assert_eq!(shared.frames_consumed.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn an_audition_plays_its_length_through_the_pause_and_leaves_the_ring() {
        let (shared, mut ring, mut tap_tx, mut tap) = primed(4);
        shared.playing.store(false, Ordering::Relaxed);
        shared.audition_len.store(2, Ordering::Relaxed);

        let mut data = [9.0f32; 8];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [1.0, -1.0, 2.0, -2.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(drain(&mut tap), vec![1.0, -1.0, 2.0, -2.0]);
        assert!(!shared.playing.load(Ordering::Relaxed), "still paused");

        let mut data = [9.0f32; 2];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [0.0, 0.0], "it plays once");
        assert_eq!(ring.slots(), 8);
        assert_eq!(shared.frames_consumed.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_long_audition_carries_across_callbacks_and_the_rings_seam() {
        let (shared, mut ring, mut tap_tx, _tap) = primed(4);
        let (mut feed, mut wrapped) = RingBuffer::<f32>::new(8);
        for _ in 0..6 {
            feed.push(0.0).unwrap();
        }
        wrapped.read_chunk(6).unwrap().commit_all();
        while let Ok(sample) = ring.pop() {
            feed.push(sample).unwrap();
        }

        shared.playing.store(false, Ordering::Relaxed);
        shared.audition_len.store(3, Ordering::Relaxed);
        let mut data = [9.0f32; 4];
        fill(&mut data, 2, &shared, &mut wrapped, &mut tap_tx);
        assert_eq!(data, [1.0, -1.0, 2.0, -2.0]);

        fill(&mut data, 2, &shared, &mut wrapped, &mut tap_tx);
        assert_eq!(data, [3.0, -3.0, 0.0, 0.0]);
        assert_eq!(shared.frames_consumed.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn play_during_an_audition_starts_at_the_front_of_the_ring() {
        let (shared, mut ring, mut tap_tx, _tap) = primed(4);
        shared.playing.store(false, Ordering::Relaxed);
        shared.audition_len.store(4, Ordering::Relaxed);
        let mut data = [9.0f32; 4];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);

        shared.playing.store(true, Ordering::Relaxed);
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [1.0, -1.0, 2.0, -2.0]);
        assert_eq!(shared.frames_consumed.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn an_underrun_doesnt_spend_the_audition() {
        let (shared, mut ring, mut tap_tx, _tap) = primed(1);
        shared.playing.store(false, Ordering::Relaxed);
        shared.audition_len.store(2, Ordering::Relaxed);
        let mut data = [9.0f32; 4];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [1.0, -1.0, 0.0, 0.0]);

        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(shared.audition_at.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn flush_discards_the_whole_ring_and_acks() {
        let (shared, mut ring, mut tap_tx, _tap) = primed(8);
        shared.flush_seq.store(1, Ordering::Release);
        let mut data = [9.0f32; 2];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [0.0, 0.0]);
        assert_eq!(ring.slots(), 0);
        assert_eq!(shared.frames_consumed.load(Ordering::Relaxed), 0);
        assert_eq!(shared.flush_ack.load(Ordering::Acquire), 1);
    }

    #[test]
    fn an_acked_flush_never_discards_twice() {
        let (shared, mut ring, mut tap_tx, _tap) = primed(8);
        shared.flush_seq.store(1, Ordering::Release);
        let mut data = [9.0f32; 2];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);

        let (mut producer, mut ring) = RingBuffer::<f32>::new(4);
        producer.push(0.25).unwrap();
        producer.push(-0.25).unwrap();
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [0.25, -0.25]);
        assert_eq!(shared.frames_consumed.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn dry_ring_emits_silence_and_counts_nothing() {
        let (shared, mut ring, mut tap_tx, _tap) = primed(1);
        let mut data = [9.0f32; 6];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [1.0, -1.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(shared.frames_consumed.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn mono_device_folds_and_wider_devices_get_silence() {
        let (shared, mut ring, mut tap_tx, _tap) = primed(1);
        let mut mono = [9.0f32; 1];
        fill(&mut mono, 1, &shared, &mut ring, &mut tap_tx);
        assert_eq!(mono, [0.0]);

        let (shared, mut ring, mut tap_tx, _tap) = primed(1);
        let mut wide = [9.0f32; 4];
        fill(&mut wide, 4, &shared, &mut ring, &mut tap_tx);
        assert_eq!(wide, [1.0, -1.0, 0.0, 0.0]);
    }

    #[test]
    fn tap_takes_a_pre_volume_copy_of_every_frame() {
        let (shared, mut ring, mut tap_tx, mut tap) = primed(2);
        shared
            .volume_bits
            .store(0.5f32.to_bits(), Ordering::Relaxed);
        let mut data = [0.0f32; 4];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(data, [0.5, -0.5, 1.0, -1.0]);
        assert_eq!(drain(&mut tap), vec![1.0, -1.0, 2.0, -2.0]);
    }

    #[test]
    fn a_full_tap_drops_frames_without_slipping_interleave() {
        let (shared, mut ring, _wide, _unused) = primed(4);

        let (mut tap_tx, mut tap) = RingBuffer::<f32>::new(3);
        let mut data = [0.0f32; 8];
        fill(&mut data, 2, &shared, &mut ring, &mut tap_tx);
        assert_eq!(drain(&mut tap), vec![1.0, -1.0]);
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    #[test]
    fn exclusive_where_it_is_not_built_says_so() {
        let shared = Arc::new(Shared::new(1));
        let request = Request {
            mode: Mode::Exclusive,
            ..Request::default()
        };
        assert!(!exclusive_supported());
        assert!(devices(Mode::Exclusive).is_empty());
        assert_eq!(
            open_exclusive(&request, &shared).map(|_| ()).unwrap_err(),
            NO_EXCLUSIVE
        );
    }

    static HARDWARE: Mutex<()> = Mutex::new(());

    #[test]
    #[ignore = "claims a real audio device"]
    fn exclusive_claims_a_device_and_runs_its_clock() {
        let _hardware = HARDWARE.lock().unwrap_or_else(|e| e.into_inner());
        let list = devices(Mode::Exclusive);
        assert!(!list.is_empty(), "no exclusive device on this machine");
        let shared = Arc::new(Shared::new(1));
        let request = Request {
            mode: Mode::Exclusive,
            device: Some(list[0].id.clone()),
            rate: Some(44100),
            format: Some("f32".into()),
            period_ms: Some(5.0),
        };
        let mut out = open(&request, &shared).expect("claiming the device");
        println!("negotiated {:?}", out.negotiated);
        assert_eq!(out.negotiated.mode, Mode::Exclusive);
        assert!(out.negotiated.fallback.is_none());
        assert_eq!(out.sample_rate, out.negotiated.sample_rate);

        while out.producer.push(0.0).is_ok() {}
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!shared.device_lost(), "the writer thread faulted");
        assert!(
            shared.frames_consumed.load(Ordering::Relaxed) > 0,
            "the device never took a frame"
        );
        drop(out.stream);
    }

    #[test]
    #[ignore = "claims a real audio device"]
    fn a_device_that_is_busy_falls_back_to_shared() {
        let _hardware = HARDWARE.lock().unwrap_or_else(|e| e.into_inner());
        let list = devices(Mode::Exclusive);
        assert!(!list.is_empty(), "no exclusive device on this machine");
        let request = Request {
            mode: Mode::Exclusive,
            device: Some(list[0].id.clone()),
            rate: None,
            format: None,
            period_ms: None,
        };
        let first = Arc::new(Shared::new(1));
        let held = open(&request, &first).expect("claiming the device");
        assert_eq!(held.negotiated.mode, Mode::Exclusive);

        let second = Arc::new(Shared::new(1));
        let out = open(&request, &second).expect("falling back rather than failing");
        println!("fell back: {:?}", out.negotiated);
        assert_eq!(out.negotiated.mode, Mode::Shared);
        assert!(out.negotiated.fallback.is_some());
    }
}
