//! The speed the mix plays at. At 1 it's a bit-exact passthrough. Away from 1 the pitch either
//! follows the speed, through a resampling filter, or stays where it was, through a stretch.
//!
//! A change of speed mid-stream builds a new filter and hands over to it with no flush: the old
//! one is dropped where its output ends, and the new one is fed the frames just behind that
//! point first, so neither side of the seam is computed against silence. A stretch takes a new
//! speed as it goes, and fades into whatever follows it.

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{
    Async, FixedAsync, Indexing, Resampler as RubatoResampler, SincInterpolationParameters,
    SincInterpolationType, WindowFunction,
};

use crate::stretch::{self, Stretch};

pub const SPEED_MIN: f64 = 0.5;
pub const SPEED_MAX: f64 = 2.0;

const SPEED_STEP: f64 = 0.05;

const GLIDE_STEPS: u32 = 10;

/// Closer to 1 than this is 1: the passthrough, and nothing to hear.
const UNITY_SLACK: f64 = 1e-4;

const CHUNK: usize = 1024;
const SINC_LEN: usize = 128;

/// Frames of the real past a new filter is fed before the seam, a full filter length and more.
const PRIME: usize = 256;
/// How many starts are tried for the one that lines up best.
const PRIME_TRIES: u64 = 64;
/// Frames kept behind the cursor: the priming run, the starts tried, the old filter's delay,
/// and slack.
const PAST: usize = 512;

const FINISH_CHUNK_LIMIT: usize = 64;

pub fn clamp_speed(speed: f64) -> f64 {
    if !speed.is_finite() {
        return 1.0;
    }

    let speed = speed.clamp(SPEED_MIN, SPEED_MAX);
    match (speed - 1.0).abs() < UNITY_SLACK {
        true => 1.0,
        false => speed,
    }
}

/// The speed a number of steps away. It lands on hundredths, so stepping back to 1 is exactly 1.
pub fn step_speed(speed: f64, steps: f64) -> f64 {
    clamp_speed(hundredths(speed + steps * SPEED_STEP))
}

/// The speeds a glide passes through on its way, evenly spaced, the last one `to` itself.
pub fn glide(from: f64, to: f64) -> Vec<f64> {
    (1..=GLIDE_STEPS)
        .map(|step| match step == GLIDE_STEPS {
            true => to,
            false => hundredths(from + (to - from) * f64::from(step) / f64::from(GLIDE_STEPS)),
        })
        .collect()
}

fn hundredths(speed: f64) -> f64 {
    (speed * 100.0).round() / 100.0
}

/// Whether two speeds read as the same one.
pub fn is_speed(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.005
}

pub struct Pace {
    rate: u32,
    speed: f64,
    keep_pitch: bool,
    stage: Stage,
    /// Frames taken in and not yet through: `[cursor, fed)`.
    held: Vec<f32>,
    /// The frames just behind the cursor, at most [`PAST`] of them.
    past: Vec<f32>,
    fed: u64,
    cursor: u64,
    emitted: u64,
    /// Where the current run of output began: the program time of its first frame, and how many
    /// frames had been emitted before it.
    epoch_in: f64,
    epoch_out: u64,
    /// The end of a stretch, fading out under the first frames of what took over from it.
    fade: Vec<f32>,
    fade_len: usize,
}

enum Stage {
    Through,
    Resample(Box<Filter>),
    Stretch(Box<Stretch>),
}

struct Filter {
    rs: Async<f32>,
    scratch: Vec<f32>,
    /// Output frames still to drop: the filter's own delay, and the priming run's output.
    skip: usize,
}

impl Pace {
    /// `rate` is the output's, which a stretch sizes its blocks by.
    pub fn new(rate: u32) -> Self {
        Pace {
            rate,
            speed: 1.0,
            keep_pitch: false,
            stage: Stage::Through,
            held: Vec::new(),
            past: Vec::new(),
            fed: 0,
            cursor: 0,
            emitted: 0,
            epoch_in: 0.0,
            epoch_out: 0,
            fade: Vec::new(),
            fade_len: 0,
        }
    }

    /// Program frames per output frame.
    pub fn speed(&self) -> f64 {
        self.speed
    }

    fn ratio(&self) -> f64 {
        1.0 / self.speed
    }

    pub fn keeps_pitch(&self) -> bool {
        self.keep_pitch
    }

    /// Changes the speed from where the output so far ends. False when the filter for it
    /// couldn't be built, and the speed stands.
    pub fn set_speed(&mut self, speed: f64) -> bool {
        self.retune(clamp_speed(speed), self.keep_pitch)
    }

    /// Whether a speed away from 1 leaves the pitch alone. False as for [`Self::set_speed`].
    pub fn set_keep_pitch(&mut self, keep: bool) -> bool {
        self.retune(self.speed, keep)
    }

    fn retune(&mut self, speed: f64, keep_pitch: bool) -> bool {
        if speed == self.speed && keep_pitch == self.keep_pitch {
            return true;
        }

        // Where the output ends, in program frames. A stage runs its delay behind the cursor.
        let at = match self.stage {
            Stage::Through => self.cursor as f64,
            _ => self.epoch_in + (self.emitted - self.epoch_out) as f64 * self.speed,
        };

        // A stretch already running looks for its next block further along, and that's all.
        if let Stage::Stretch(stretch) = &mut self.stage
            && keep_pitch
            && speed != 1.0
        {
            stretch.set_speed(speed);
            self.speed = speed;
            self.epoch_in = at;
            self.epoch_out = self.emitted;
            return true;
        }

        let stage = match (speed == 1.0, keep_pitch) {
            (true, _) => Stage::Through,
            (false, true) => Stage::Stretch(Box::new(Stretch::new(self.rate, speed))),
            (false, false) => match Filter::build(1.0 / speed) {
                Some(filter) => Stage::Resample(Box::new(filter)),
                None => return false,
            },
        };

        // A stretch gives back the frames it held, and its last half block to fade out under
        // whatever plays next.
        let mut resume = None;
        if let Stage::Stretch(stretch) = &mut self.stage {
            let handed = stretch.hand_back();

            self.past = handed.frames;
            self.fade = handed.fading;
            self.fade_len = self.fade.len();
            resume = handed.resume;
        }

        // After a stretch the output picks up where its last block ran on to, which is within
        // the stretch's search of `at`, so the fade joins two copies of the same waveform.
        let oldest = self.cursor - (self.past.len() / 2) as u64;
        let at = resume
            .map_or(at, |frame| frame as f64)
            .clamp(oldest as f64, self.cursor as f64);

        let from = match stage {
            Stage::Resample(_) => prime_from(at, 1.0 / speed, oldest),
            _ => at.ceil() as u64,
        };
        self.rewind(from);

        self.speed = speed;
        self.keep_pitch = keep_pitch;
        self.stage = stage;
        self.epoch_out = self.emitted;
        self.epoch_in = from as f64;

        match &mut self.stage {
            Stage::Through => {}

            Stage::Resample(filter) => {
                let primed = ((at - from as f64) * (1.0 / speed)).ceil() as usize;
                filter.skip += primed;
                self.epoch_in += primed as f64 * speed;
            }

            // It keeps its own frames: the past to look back into, and all that's waiting.
            Stage::Stretch(stretch) => {
                let mut frames = std::mem::take(&mut self.past);
                frames.append(&mut self.held);

                stretch.begin(oldest, &frames, from);
                self.cursor = self.fed;
            }
        }

        true
    }

    /// Moves the cursor back to `from`, which the past still holds, so those frames go through
    /// again.
    fn rewind(&mut self, from: u64) {
        let back = ((self.cursor - from) as usize * 2).min(self.past.len());
        let keep = self.past.len() - back;

        let mut held = self.past.split_off(keep);
        held.append(&mut self.held);
        self.held = held;
        self.cursor = from;
    }

    /// Runs program frames through, leaving in `buf` what comes out. A filter holds back its
    /// delay and whatever doesn't fill a chunk, and a stretch the reach of its next block.
    pub fn run(&mut self, buf: &mut Vec<f32>) {
        self.fed += (buf.len() / 2) as u64;

        match &mut self.stage {
            Stage::Through => {
                if !self.held.is_empty() {
                    let mut all = std::mem::take(&mut self.held);
                    all.append(buf);
                    *buf = all;
                }
                self.passed(buf);
            }

            Stage::Resample(_) => {
                self.held.append(buf);
                self.drain_chunks(buf);
            }

            Stage::Stretch(stretch) => {
                stretch.take(buf);
                buf.clear();

                self.cursor = self.fed;
                self.emitted += stretch.give(buf);
            }
        }

        self.blend(buf);
    }

    /// Fades the end of a stretch out under `fresh`, the first frames to come out after it.
    fn blend(&mut self, fresh: &mut [f32]) {
        if self.fade.is_empty() {
            return;
        }

        let len = self.fade_len / 2;
        let done = (self.fade_len - self.fade.len()) / 2;
        let frames = fresh.as_chunks_mut::<2>().0;
        let fading = self.fade.as_chunks::<2>().0;
        let count = frames.len().min(fading.len());

        for (n, (frame, was)) in frames.iter_mut().zip(fading).enumerate() {
            let up = stretch::rise(done + n, len);
            frame[0] = frame[0] * up + was[0];
            frame[1] = frame[1] * up + was[1];
        }
        self.fade.drain(..count * 2);
    }

    /// Counts `frames` as through the passthrough and remembers their tail.
    fn passed(&mut self, frames: &[f32]) {
        let count = (frames.len() / 2) as u64;

        self.cursor += count;
        self.emitted += count;
        remember(&mut self.past, frames);
    }

    fn drain_chunks(&mut self, out: &mut Vec<f32>) {
        let Stage::Resample(filter) = &mut self.stage else {
            return;
        };

        let mut done = 0;
        while self.held.len() - done >= CHUNK * 2 {
            let chunk = &self.held[done..done + CHUNK * 2];

            self.emitted += filter.feed(chunk, None, out);
            remember(&mut self.past, chunk);
            done += CHUNK * 2;
        }

        self.held.drain(..done);
        self.cursor += (done / 2) as u64;
    }

    /// How many output frames a run that began at `epoch_in` has by program frame `frame`.
    fn count_by(&self, frame: u64) -> u64 {
        let along = (frame as f64 - self.epoch_in).max(0.0);
        match self.stage {
            Stage::Through => along as u64,
            _ => (along * self.ratio()).ceil() as u64,
        }
    }

    /// Output frames still to come before the program frame `after` past the last one taken in.
    pub fn lead(&self, after: u64) -> u64 {
        (self.epoch_out + self.count_by(self.fed + after)).saturating_sub(self.emitted)
    }

    /// A length in program frames as output frames.
    pub fn span(&self, frames: u64) -> u64 {
        (frames as f64 * self.ratio()).round() as u64
    }

    /// A length in output frames as program frames.
    pub fn program(&self, frames: u64) -> u64 {
        (frames as f64 * self.speed).round() as u64
    }

    /// Whether frames taken in are still to come out.
    pub fn owes(&self) -> bool {
        self.lead(0) > 0
    }

    /// The program stream has ended: everything taken in comes out, to the frame, and the next
    /// frames in start a fresh run.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        let target = self.epoch_out + self.count_by(self.fed);
        let start = out.len();

        match &mut self.stage {
            Stage::Through => {
                let held = std::mem::take(&mut self.held);
                out.extend_from_slice(&held);
                self.passed(&held);
            }

            Stage::Resample(_) => {
                self.drain_chunks(out);
                self.drain_tail(target, out);
            }

            // Silence behind the last frame lets its blocks reach the end.
            Stage::Stretch(stretch) => {
                let zeros = vec![0.0; CHUNK * 2];
                let mut pushed = 0;

                while self.emitted < target && pushed < FINISH_CHUNK_LIMIT {
                    stretch.take(&zeros);
                    self.emitted += stretch.give(out);
                    pushed += 1;
                }
            }
        }

        if self.emitted > target {
            let surplus = ((self.emitted - target) as usize * 2).min(out.len() - start);
            out.truncate(out.len() - surplus);
            self.emitted = target;
        }
        self.blend(&mut out[start..]);

        self.begin();
    }

    fn drain_tail(&mut self, target: u64, out: &mut Vec<f32>) {
        let Stage::Resample(filter) = &mut self.stage else {
            return;
        };

        let tail = std::mem::take(&mut self.held);
        if !tail.is_empty() {
            self.emitted += filter.feed(&tail, Some(tail.len() / 2), out);
        }

        let zeros = vec![0.0; CHUNK * 2];
        let mut pushed = 0;
        while self.emitted < target && pushed < FINISH_CHUNK_LIMIT {
            self.emitted += filter.feed(&zeros, None, out);
            pushed += 1;
        }

        if self.emitted < target {
            log::warn!("pace finish stalled at {} of {target} frames", self.emitted);
        }
    }

    /// Drops what's held, as a flush of the ring drops what was queued.
    pub fn reset(&mut self) {
        self.begin();
    }

    /// Starts a run at the last frame taken in, with no past.
    fn begin(&mut self) {
        self.held.clear();
        self.past.clear();
        self.fade.clear();
        self.cursor = self.fed;
        self.epoch_in = self.fed as f64;
        self.epoch_out = self.emitted;

        match &mut self.stage {
            Stage::Through => {}

            Stage::Resample(filter) => {
                filter.rs.reset();
                filter.skip = filter.rs.output_delay();
            }

            Stage::Stretch(stretch) => stretch.begin(self.fed, &[], self.fed),
        }
    }
}

/// The frame a new filter starts from so its output picks up at `at`: a priming run back, and
/// of the few starts around there, the one whose output grid lands nearest `at`. A filter only
/// starts on a whole frame, and the miss is a step in the signal at the seam.
fn prime_from(at: f64, ratio: f64, oldest: u64) -> u64 {
    let base = (at.floor() as u64).saturating_sub(PRIME as u64);
    let miss = |from: u64| {
        let along = (at - from as f64) * ratio;
        along.ceil() - along
    };

    (0..PRIME_TRIES)
        .map(|back| base.saturating_sub(back).max(oldest))
        .min_by(|a, b| miss(*a).total_cmp(&miss(*b)))
        .unwrap_or(oldest)
}

/// Appends `frames` to the past and trims it to its length.
fn remember(past: &mut Vec<f32>, frames: &[f32]) {
    let keep = PAST * 2;

    if frames.len() >= keep {
        past.clear();
        past.extend_from_slice(&frames[frames.len() - keep..]);
        return;
    }

    past.extend_from_slice(frames);
    if past.len() > keep {
        past.drain(..past.len() - keep);
    }
}

impl Filter {
    fn build(ratio: f64) -> Option<Filter> {
        let params = SincInterpolationParameters {
            sinc_len: SINC_LEN,
            f_cutoff: None,
            oversampling_factor: 256,
            interpolation: SincInterpolationType::Cubic,
            window: WindowFunction::BlackmanHarris2,
        };

        let rs = match Async::<f32>::new_sinc(ratio, 1.0, &params, CHUNK, 2, FixedAsync::Input) {
            Ok(rs) => rs,
            Err(e) => {
                log::error!("pace filter at ratio {ratio} could not be built: {e}");
                return None;
            }
        };

        let skip = rs.output_delay();
        let scratch = vec![0.0; rs.output_frames_max() * 2];
        Some(Filter { rs, scratch, skip })
    }

    /// Feeds one chunk, or the `partial` frames of a last short one, and gives how many frames
    /// it appended to `out`.
    fn feed(&mut self, input: &[f32], partial: Option<usize>, out: &mut Vec<f32>) -> u64 {
        let Filter { rs, scratch, skip } = self;

        let need = rs.output_frames_next();
        if scratch.len() < need * 2 {
            scratch.resize(need * 2, 0.0);
        }
        let frames_in = partial.unwrap_or(CHUNK);

        let src = match InterleavedSlice::new(input, 2, frames_in) {
            Ok(src) => src,
            Err(e) => {
                log::error!("pace input buffer rejected: {e}");
                return 0;
            }
        };
        let mut dst = match InterleavedSlice::new_mut(scratch.as_mut_slice(), 2, need) {
            Ok(dst) => dst,
            Err(e) => {
                log::error!("pace output buffer rejected: {e}");
                return 0;
            }
        };
        let indexing = partial.map(|n| Indexing::new().partial_len(n));
        let written = match rs.process_into_buffer(&src, &mut dst, indexing.as_ref()) {
            Ok((_, written)) => written,
            Err(e) => {
                log::error!("pace resample failed: {e}");
                return 0;
            }
        };

        let dropped = (*skip).min(written);
        *skip -= dropped;
        out.extend_from_slice(&scratch[dropped * 2..written * 2]);
        (written - dropped) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn sine(from: usize, frames: usize, freq: f64) -> Vec<f32> {
        let mut v = Vec::with_capacity(frames * 2);
        for n in from..from + frames {
            let s = (std::f64::consts::TAU * freq * n as f64 / RATE).sin() as f32;
            v.push(s);
            v.push(s);
        }
        v
    }

    /// Feeds `frames` of a sine in uneven pieces, as the decode loop does, and gives the output.
    fn play(pace: &mut Pace, at: &mut usize, frames: usize, freq: f64) -> Vec<f32> {
        let mut out = Vec::new();
        let mut left = frames;
        let mut piece = 700;

        while left > 0 {
            let take = piece.min(left);
            let mut buf = sine(*at, take, freq);

            pace.run(&mut buf);
            out.extend_from_slice(&buf);

            *at += take;
            left -= take;
            piece = piece % 1900 + 333;
        }
        out
    }

    fn left(samples: &[f32]) -> Vec<f32> {
        samples.iter().step_by(2).copied().collect()
    }

    /// Upward zero crossings a second, which is the pitch of a sine.
    fn pitch(mono: &[f32]) -> f64 {
        let ups = mono
            .windows(2)
            .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
            .count();
        ups as f64 * RATE / mono.len() as f64
    }

    #[test]
    fn at_one_it_changes_nothing_and_holds_nothing() {
        let mut pace = Pace::new(48_000);
        let original = sine(0, 3000, 440.0);
        let mut buf = original.clone();

        pace.run(&mut buf);
        assert_eq!(buf, original, "bit for bit");
        assert_eq!(pace.lead(0), 0);
        assert_eq!(pace.lead(480), 480);
        assert!(!pace.owes());

        let mut tail = Vec::new();
        pace.finish(&mut tail);
        assert!(tail.is_empty());
    }

    #[test]
    fn faster_is_shorter_and_higher_and_slower_the_reverse() {
        for (speed, heard) in [(1.25, 550.0), (2.0, 880.0), (0.8, 352.0), (0.5, 220.0)] {
            let mut pace = Pace::new(48_000);
            assert!(pace.set_speed(speed));

            let mut at = 0;
            let frames = 96_000;
            let mut out = play(&mut pace, &mut at, frames, 440.0);
            assert!(pace.owes(), "a filter holds back its delay");
            pace.finish(&mut out);
            assert!(!pace.owes());

            let want = (frames as f64 / speed).ceil() as usize;
            assert_eq!(out.len() / 2, want, "at {speed}");

            let got = pitch(&left(&out));
            assert!((got - heard).abs() < 2.0, "at {speed}: {got} Hz");
        }
    }

    #[test]
    fn lead_says_where_a_frame_ahead_will_land() {
        let mut pace = Pace::new(48_000);
        pace.set_speed(1.25);

        let mut at = 0;
        let mut out = play(&mut pace, &mut at, 20_000, 440.0);
        let so_far = (out.len() / 2) as u64;

        // The frame 5,000 past the head lands where 25,000 program frames come to.
        assert_eq!(so_far + pace.lead(5_000), 20_000);
        assert_eq!(pace.span(5_000), 4_000);
        assert_eq!(pace.program(4_000), 5_000);

        pace.finish(&mut out);
        assert_eq!(
            (out.len() / 2) as u64,
            so_far + pace_lead_before_finish(20_000, so_far)
        );
    }

    fn pace_lead_before_finish(program: u64, so_far: u64) -> u64 {
        (program as f64 / 1.25).ceil() as u64 - so_far
    }

    /// The biggest step between neighbouring samples, against what the sine itself allows.
    fn roughest(mono: &[f32]) -> f32 {
        mono.windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn a_change_of_speed_leaves_no_seam() {
        let freq = 200.0;
        let mut pace = Pace::new(48_000);
        let mut at = 0;

        let mut out = play(&mut pace, &mut at, 24_000, freq);
        let first = out.len() / 2;

        assert!(pace.set_speed(1.5));
        out.extend(play(&mut pace, &mut at, 36_000, freq));
        let second = out.len() / 2;

        assert!(pace.set_speed(0.75));
        out.extend(play(&mut pace, &mut at, 18_000, freq));
        let third = out.len() / 2;

        assert!(pace.set_speed(1.0));
        out.extend(play(&mut pace, &mut at, 12_000, freq));
        pace.finish(&mut out);

        // A change takes hold where the output ends, a chunk or so behind the last frame taken
        // in, so each stretch is that much off the round number.
        let mono = left(&out);
        let want = 24_000 + 24_000 + 24_000 + 12_000;
        assert!(mono.len().abs_diff(want) <= 1_000, "{} frames", mono.len());

        // A 200 Hz sine at 1.5 times moves at most 0.04 a sample, and a seam may miss by a
        // fraction of one. A dropped or doubled stretch steps far more than that.
        let limit = (std::f64::consts::TAU * freq * 1.5 / RATE) as f32 * 1.3;
        assert!(roughest(&mono) < limit, "{} over {limit}", roughest(&mono));

        // And no dip: around each seam the sine still swings its full height.
        for seam in [first, second, third] {
            let near = &mono[seam.saturating_sub(600)..(seam + 600).min(mono.len())];
            let peak = near.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.97, "peak {peak} near {seam}");

            let rms = (near.iter().map(|s| s * s).sum::<f32>() / near.len() as f32).sqrt();
            assert!((rms - 0.707).abs() < 0.06, "rms {rms} near {seam}");
        }
    }

    #[test]
    fn keeping_pitch_it_is_shorter_or_longer_and_sounds_the_same_note() {
        for speed in [1.25, 2.0, 0.8, 0.5] {
            let mut pace = Pace::new(48_000);
            assert!(pace.set_keep_pitch(true));
            assert!(pace.set_speed(speed));

            let mut at = 0;
            let frames = 96_000;
            let mut out = play(&mut pace, &mut at, frames, 440.0);
            let so_far = (out.len() / 2) as u64;
            assert!(
                pace.owes(),
                "a stretch holds back the reach of its next block"
            );

            // The clock's sums are the same as with a filter.
            let ahead = ((frames + 4_800) as f64 / speed).ceil() as u64;
            assert_eq!(so_far + pace.lead(4_800), ahead);

            pace.finish(&mut out);
            assert!(!pace.owes());

            let want = (frames as f64 / speed).ceil() as usize;
            assert_eq!(out.len() / 2, want, "at {speed}");

            // The last blocks reach into the silence past the end, so the note is read short
            // of them.
            let mono = left(&out);
            let got = pitch(&mono[..mono.len() - 4_800]);
            assert!((got - 440.0).abs() < 2.0, "at {speed}: {got} Hz");
        }
    }

    #[test]
    fn keep_pitch_at_one_is_still_the_passthrough() {
        let mut pace = Pace::new(48_000);
        assert!(pace.set_keep_pitch(true));

        let original = sine(0, 3000, 440.0);
        let mut buf = original.clone();
        pace.run(&mut buf);
        assert_eq!(buf, original, "bit for bit");
        assert!(!pace.owes());
    }

    #[test]
    fn going_in_and_out_of_keeping_pitch_leaves_no_seam() {
        let freq = 200.0;
        let mut pace = Pace::new(48_000);
        let mut at = 0;
        let mut seams = Vec::new();

        let mut out = play(&mut pace, &mut at, 24_000, freq);
        let mut change = |pace: &mut Pace, out: &mut Vec<f32>, speed: f64, keep: bool| {
            seams.push(out.len() / 2);
            assert!(pace.set_keep_pitch(keep));
            assert!(pace.set_speed(speed));
            out.extend(play(pace, &mut at, 24_000, freq));
        };

        // Through to a stretch, a new speed inside it, out to a filter, back in, and home.
        change(&mut pace, &mut out, 1.5, true);
        change(&mut pace, &mut out, 0.75, true);
        change(&mut pace, &mut out, 0.75, false);
        change(&mut pace, &mut out, 1.25, true);
        change(&mut pace, &mut out, 1.0, true);
        pace.finish(&mut out);

        let mono = left(&out);
        let want = 24_000 + 16_000 + 32_000 + 32_000 + 19_200 + 24_000;
        assert!(mono.len().abs_diff(want) <= 3_000, "{} frames", mono.len());

        // Nothing steps further than the sine does at the fastest it's played here, 1.33 times
        // through the filter, with a little room for a fade between two pitches.
        let limit = (std::f64::consts::TAU * freq * 1.5 / RATE) as f32 * 1.3;
        assert!(roughest(&mono) < limit, "{} over {limit}", roughest(&mono));

        for seam in seams {
            let near = &mono[seam.saturating_sub(800)..(seam + 800).min(mono.len())];
            let peak = near.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.97, "peak {peak} near {seam}");

            let rms = (near.iter().map(|s| s * s).sum::<f32>() / near.len() as f32).sqrt();
            assert!((rms - 0.707).abs() < 0.06, "rms {rms} near {seam}");
        }
    }

    #[test]
    fn out_of_a_stretch_at_its_own_speed_the_input_carries_on_exactly() {
        let mut pace = Pace::new(48_000);
        pace.set_keep_pitch(true);
        pace.set_speed(1.5);

        let mut at = 0;
        let mut out = play(&mut pace, &mut at, 30_000, 440.0);
        let seam = out.len();

        assert!(pace.set_speed(1.0));
        out.extend(play(&mut pace, &mut at, 12_000, 440.0));
        pace.finish(&mut out);

        // From the seam on it's the input again, sample for sample, from some frame near where
        // the stretch had got to.
        let after = &out[seam..];
        let input = sine(0, 42_000, 440.0);
        let starts = (0..input.len() - after.len()).step_by(2);
        let exact = |from: &usize| {
            let run = &input[*from..*from + after.len()];
            run.iter().zip(after).all(|(a, b)| (a - b).abs() < 1e-5)
        };
        assert!(starts.into_iter().any(|from| exact(&from)));
        assert_eq!(*out.last().unwrap(), *input.last().unwrap());
    }

    #[test]
    fn a_reset_starts_a_stretch_clean_too() {
        let mut pace = Pace::new(48_000);
        pace.set_keep_pitch(true);
        pace.set_speed(1.25);

        let mut at = 0;
        play(&mut pace, &mut at, 5_000, 440.0);
        pace.reset();
        assert!(!pace.owes());
        assert_eq!(pace.lead(1_250), 1_000);

        let mut out = play(&mut pace, &mut at, 10_000, 440.0);
        pace.finish(&mut out);
        assert_eq!(out.len() / 2, 8_000);
    }

    #[test]
    fn a_change_right_at_the_start_has_no_past_to_lean_on() {
        let mut pace = Pace::new(48_000);
        let mut at = 0;

        let mut out = play(&mut pace, &mut at, 100, 440.0);
        assert!(pace.set_speed(2.0));
        out.extend(play(&mut pace, &mut at, 48_000, 440.0));
        pace.finish(&mut out);

        assert!((out.len() / 2).abs_diff(100 + 24_000) <= 2);
    }

    #[test]
    fn a_reset_drops_what_was_held_and_starts_clean() {
        let mut pace = Pace::new(48_000);
        pace.set_speed(1.25);

        let mut at = 0;
        play(&mut pace, &mut at, 5_000, 440.0);
        assert!(pace.owes());

        pace.reset();
        assert!(!pace.owes());
        assert_eq!(pace.lead(1_250), 1_000);

        let mut out = play(&mut pace, &mut at, 10_000, 440.0);
        pace.finish(&mut out);
        assert_eq!(out.len() / 2, 8_000);
    }

    #[test]
    fn speeds_are_kept_in_range_and_snap_to_one() {
        assert_eq!(clamp_speed(3.0), SPEED_MAX);
        assert_eq!(clamp_speed(0.1), SPEED_MIN);
        assert_eq!(clamp_speed(1.00001), 1.0);
        assert_eq!(clamp_speed(f64::NAN), 1.0);
        assert_eq!(clamp_speed(1.25), 1.25);
    }

    #[test]
    fn a_glide_moves_one_way_on_hundredths_and_ends_on_its_target() {
        assert_eq!(
            glide(1.0, 1.5),
            [1.05, 1.1, 1.15, 1.2, 1.25, 1.3, 1.35, 1.4, 1.45, 1.5]
        );

        for (from, to) in [
            (SPEED_MIN, SPEED_MAX),
            (2.0, 0.85),
            (0.85, 1.0),
            (1.0, 1.01),
        ] {
            let steps = glide(from, to);
            assert_eq!(steps.last(), Some(&to));

            let mut last = from;
            for step in steps {
                assert_eq!(step, hundredths(step), "{from} to {to}");
                assert!((step - last) * (to - from) >= 0.0, "{from} to {to} turned");
                last = step;
            }
        }

        assert_eq!(glide(1.0, 1.123).last(), Some(&1.123));
    }

    #[test]
    fn a_step_stops_at_both_ends_and_lands_on_one() {
        assert_eq!(step_speed(1.0, 1.0), 1.05);
        assert_eq!(step_speed(1.0, -1.0), 0.95);
        assert_eq!(step_speed(1.98, 1.0), SPEED_MAX);
        assert_eq!(step_speed(SPEED_MAX, 1.0), SPEED_MAX);
        assert_eq!(step_speed(0.52, -1.0), SPEED_MIN);
        assert_eq!(step_speed(SPEED_MIN, -1.0), SPEED_MIN);

        // The player holds an f32 between steps.
        let mut speed = SPEED_MIN as f32;
        for _ in 0..10 {
            speed = step_speed(f64::from(speed), 1.0) as f32;
        }
        assert_eq!(speed, 1.0);
        for _ in 0..20 {
            speed = step_speed(f64::from(speed), 1.0) as f32;
        }
        assert_eq!(speed, SPEED_MAX as f32);
        for _ in 0..20 {
            speed = step_speed(f64::from(speed), -1.0) as f32;
        }
        assert_eq!(speed, 1.0);
    }
}
