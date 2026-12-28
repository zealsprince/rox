//! The speed the mix plays at, and how far its pitch is shifted. With neither it's a bit-exact
//! passthrough. A resampling filter moves speed and pitch together, and a stretch moves the
//! speed alone, so any other pair is a stretch with a filter behind it.
//!
//! A change mid-stream builds a new stage and hands over to it with no flush: the old one is
//! dropped where its output ends, and a new filter is fed the frames just behind that point
//! first, so neither side of the seam is computed against silence. A stretch takes a new speed
//! as it goes, and fades into whatever follows it.

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{
    Async, FixedAsync, Indexing, Resampler as RubatoResampler, SincInterpolationParameters,
    SincInterpolationType, WindowFunction,
};

use crate::stretch::{self, Stretch};

pub const SPEED_MIN: f64 = 0.5;
pub const SPEED_MAX: f64 = 2.0;

const SPEED_STEP: f64 = 0.05;

/// The pitch shift's range, in semitones.
pub const PITCH_MIN: f64 = -12.0;
pub const PITCH_MAX: f64 = 12.0;

const GLIDE_STEPS: u32 = 10;

/// Closer to 1 than this is 1: the passthrough, and nothing to hear.
const UNITY_SLACK: f64 = 1e-4;

const CHUNK: usize = 1024;
/// The chunk of a filter behind a stretch, which adds this much to what the stretch holds back.
const SHIFT_CHUNK: usize = 256;
/// How many times as long a stretch's blocks and search are with a filter behind it. At 2 what
/// a chord picks up beside its own notes is 7 to 10 dB lower than at 1. The price is a clock
/// that may be off the sound by 30 ms.
const SHIFT_LENGTH: u32 = 2;
/// The fade out of a shift. The two sides of it are at different pitches, so a longer one has
/// them drift apart and cancel halfway.
const SHIFT_FADE_SECS: f64 = 0.005;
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

/// A pitch shift in range, on tenths of a semitone.
pub fn clamp_pitch(semitones: f64) -> f64 {
    if !semitones.is_finite() {
        return 0.0;
    }

    // Adding zero turns a rounded -0 into 0.
    (semitones * 10.0)
        .round()
        .clamp(PITCH_MIN * 10.0, PITCH_MAX * 10.0)
        / 10.0
        + 0.0
}

/// The shift a number of semitones away.
pub fn step_pitch(semitones: f64, steps: f64) -> f64 {
    clamp_pitch(semitones + steps)
}

/// Whether two shifts read as the same one.
pub fn is_pitch(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

/// What the two stages do for a speed and a pitch.
#[derive(Clone, Copy, PartialEq)]
struct Rates {
    /// Program frames to a frame out of the stretch.
    stretch: f64,
    /// Frames into the filter to a frame out of it, which is how much higher it sounds.
    filter: f64,
}

impl Rates {
    fn new(speed: f64, keep_pitch: bool, pitch: f64) -> Rates {
        let shift = match pitch == 0.0 {
            true => 1.0,
            false => (pitch / 12.0).exp2(),
        };

        match keep_pitch {
            true => Rates {
                stretch: speed / shift,
                filter: shift,
            },
            false => Rates {
                stretch: 1.0 / shift,
                filter: speed * shift,
            },
        }
    }
}

pub struct Pace {
    rate: u32,
    speed: f64,
    keep_pitch: bool,
    /// Semitones on top of what the speed does.
    pitch: f64,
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
    /// How far ahead of the clock the frames heard are. A stretch puts a block up to its search
    /// off, and what follows it carries that on. The next stretch aims for the clock again, so
    /// however many changes there are it never adds up.
    ahead: f64,
    /// The end of a stretch, fading out under the first frames of what took over from it.
    fade: Vec<f32>,
    fade_len: usize,
}

enum Stage {
    Through,
    Resample(Box<Filter>),
    Stretch(Box<Stretch>),
    Shift(Box<Shift>),
}

/// A stretch and the filter it runs into.
struct Shift {
    stretch: Stretch,
    filter: Filter,
    /// Frames out of the stretch that don't fill a chunk yet.
    mid: Vec<f32>,
    /// The stretch's output frame that the run of output began on. Below zero is the program
    /// just before the stretch's first block, which is what the filter was primed with.
    from: f64,
}

struct Filter {
    rs: Async<f32>,
    chunk: usize,
    scratch: Vec<f32>,
    /// Output frames still to drop: the filter's own delay, and the priming run's output.
    skip: usize,
    /// How far past the first frame in the first one kept lies, in input frames. The delay is
    /// rarely a whole number of output frames.
    late: f64,
}

impl Pace {
    /// `rate` is the output's, which a stretch sizes its blocks by.
    pub fn new(rate: u32) -> Self {
        Pace {
            rate,
            speed: 1.0,
            keep_pitch: false,
            pitch: 0.0,
            stage: Stage::Through,
            held: Vec::new(),
            past: Vec::new(),
            fed: 0,
            cursor: 0,
            emitted: 0,
            epoch_in: 0.0,
            epoch_out: 0,
            ahead: 0.0,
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

    /// The shift in force, in semitones.
    pub fn pitch(&self) -> f64 {
        self.pitch
    }

    /// Changes the speed, whether one away from 1 leaves the pitch alone, and the shift in
    /// semitones, from where the output so far ends. False when a filter for them couldn't be
    /// built, and what was in force stands.
    pub fn tune(&mut self, speed: f64, keep_pitch: bool, pitch: f64) -> bool {
        let (speed, pitch) = (clamp_speed(speed), clamp_pitch(pitch));
        let was = Rates::new(self.speed, self.keep_pitch, self.pitch);
        let rates = Rates::new(speed, keep_pitch, pitch);

        if rates != was && !self.retune(rates, was) {
            return false;
        }

        self.speed = speed;
        self.keep_pitch = keep_pitch;
        self.pitch = pitch;
        true
    }

    fn retune(&mut self, rates: Rates, was: Rates) -> bool {
        // Where the clock has the end of the output, in program frames. A stage runs its delay
        // behind the cursor.
        let run = (self.emitted - self.epoch_out) as f64;
        let clock = match self.stage {
            Stage::Through => self.cursor as f64 - self.ahead,
            Stage::Resample(_) => self.epoch_in + run * self.speed - self.ahead,
            Stage::Stretch(_) | Stage::Shift(_) => self.epoch_in + run * self.speed,
        };

        // A stretch already running looks for its next block further along, and that's all.
        if rates.stretch != 1.0 && rates.filter == was.filter {
            let moved = match &mut self.stage {
                Stage::Through | Stage::Resample(_) => false,

                Stage::Stretch(stretch) => {
                    stretch.set_speed(rates.stretch);
                    true
                }

                // What it has already made is still to be heard at the new speed.
                Stage::Shift(shift) => {
                    shift.from += run * was.filter;
                    let waiting = shift.stretch.made() as f64 - shift.from;

                    shift.stretch.set_speed(rates.stretch);
                    shift.stretch.aim(clock + waiting * rates.stretch);
                    true
                }
            };

            if moved {
                self.epoch_in = clock;
                self.epoch_out = self.emitted;
                return true;
            }
        }

        let ratio = 1.0 / rates.filter;
        let stage = match (rates.stretch == 1.0, rates.filter == 1.0) {
            (true, true) => Stage::Through,
            (false, true) => Stage::Stretch(Box::new(Stretch::new(self.rate, rates.stretch))),
            (true, false) => match Filter::build(ratio, CHUNK) {
                Some(filter) => Stage::Resample(Box::new(filter)),
                None => return false,
            },
            (false, false) => match Filter::build(ratio, SHIFT_CHUNK) {
                Some(filter) => Stage::Shift(Box::new(Shift {
                    stretch: Stretch::new(self.rate * SHIFT_LENGTH, rates.stretch),
                    filter,
                    mid: Vec::new(),
                    from: 0.0,
                })),
                None => return false,
            },
        };

        // The program frame that's next to be heard. A stretch is somewhere in a block, and what
        // it would have gone on with fades out under whatever plays next, which picks up from
        // that same frame, so the fade joins two copies of the same waveform.
        let at = match &mut self.stage {
            Stage::Through => clock + self.ahead,
            Stage::Resample(filter) => clock + self.ahead + filter.late,

            Stage::Stretch(stretch) => {
                let (at, hop) = (stretch.program_at(stretch.made() as f64), stretch.hop());

                let onward = stretch.onward();
                let onward = onward[..onward.len().min(hop * 2)].to_vec();

                self.past = stretch.hand_back();
                self.fade_out(onward);
                at
            }

            Stage::Shift(shift) => {
                let at = shift.stretch.program_at(shift.from + run * was.filter);

                let onward = shift.run_on((SHIFT_FADE_SECS * f64::from(self.rate)) as usize);

                self.past = shift.stretch.hand_back();
                self.fade_out(onward);
                at
            }
        };

        let oldest = self.cursor - (self.past.len() / 2) as u64;
        let at = at.clamp(oldest as f64, self.cursor as f64);

        // The first frame the new stage takes, and the program frame its output begins on.
        let (from, skip, begins) = match rates.filter == 1.0 {
            true => (at.ceil() as u64, None, at.ceil()),

            // With nothing before it to line up with, a new filter starts as a fresh run does.
            false if at == oldest as f64 => (oldest, None, at),

            false => {
                let from = prime_from(at, rates.filter, oldest);
                let skip = filter_frame(at - from as f64, rates.filter).ceil().max(0.0);
                let begins = from as f64 + filter_place(skip, rates.filter);
                (from, Some(skip as usize), begins)
            }
        };
        self.rewind(from);

        self.stage = stage;
        self.epoch_out = self.emitted;
        self.ahead = begins - clock;
        self.epoch_in = begins;

        match &mut self.stage {
            Stage::Through => {}
            Stage::Resample(filter) => {
                if let Some(skip) = skip {
                    filter.start(skip);
                }
            }

            // It keeps its own frames: the past to look back into, and all that's waiting.
            Stage::Stretch(stretch) => {
                self.epoch_in = clock;

                let mut frames = std::mem::take(&mut self.past);
                frames.append(&mut self.held);
                stretch.begin(oldest, &frames, from, self.epoch_in);
                self.cursor = self.fed;
            }

            // The filter is primed with the program itself, up to where the first block starts.
            Stage::Shift(shift) => {
                self.epoch_in = clock;

                let mut frames = std::mem::take(&mut self.past);
                frames.append(&mut self.held);

                let first = (at.floor() as u64).max(from);
                let place = |frame: u64| (frame - oldest) as usize * 2;
                shift.mid.extend(&frames[place(from)..place(first)]);

                if let Some(skip) = skip {
                    shift.filter.start(skip);
                }
                shift.from = begins - first as f64 + shift.filter.late;

                let ideal = self.epoch_in - shift.from * rates.stretch;
                shift.stretch.begin(oldest, &frames, first, ideal);
                self.cursor = self.fed;
            }
        }

        true
    }

    /// Sets `onward`, what the stage being left would have played next, to fade out under what
    /// plays instead.
    fn fade_out(&mut self, mut onward: Vec<f32>) {
        // It may itself still be coming in over the one before.
        self.blend(&mut onward);

        let len = onward.len() / 2;
        for (n, frame) in onward.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let down = 1.0 - stretch::rise(n, len);
            frame[0] *= down;
            frame[1] *= down;
        }

        self.fade_len = onward.len();
        self.fade = onward;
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

            Stage::Shift(shift) => {
                shift.stretch.take(buf);
                buf.clear();

                self.cursor = self.fed;
                self.emitted += shift.give(buf);
            }
        }

        self.blend(buf);
    }

    /// Fades the end of a stretch out under `fresh`, the next frames to come out after it.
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

            Stage::Shift(shift) => {
                let zeros = vec![0.0; CHUNK * 2];
                let mut pushed = 0;

                while self.emitted < target && pushed < FINISH_CHUNK_LIMIT {
                    shift.stretch.take(&zeros);
                    self.emitted += shift.give(out);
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
        self.ahead = 0.0;

        match &mut self.stage {
            Stage::Through => {}
            Stage::Resample(filter) => filter.reset(),
            Stage::Stretch(stretch) => stretch.begin(self.fed, &[], self.fed, self.epoch_in),

            Stage::Shift(shift) => {
                shift.mid.clear();
                shift.filter.reset();
                shift.from = shift.filter.late;
                shift.stretch.begin(self.fed, &[], self.fed, self.epoch_in);
            }
        }
    }
}

/// Where the filter's output frame `frame` lies, in frames from its first one in, at `step`
/// input frames to an output frame. The first it makes is a step past half its length back.
fn filter_place(frame: f64, step: f64) -> f64 {
    (frame + 1.0) * step - (SINC_LEN / 2) as f64
}

/// The reverse: which output frame lies at `place`.
fn filter_frame(place: f64, step: f64) -> f64 {
    (place + (SINC_LEN / 2) as f64) / step - 1.0
}

/// The frame a new filter starts from so its output picks up at `at`: a priming run back, and
/// of the few starts around there, the one whose output grid lands nearest `at`. A filter only
/// starts on a whole frame, and the miss is a step in the signal at the seam.
fn prime_from(at: f64, step: f64, oldest: u64) -> u64 {
    let base = (at.floor() as u64).saturating_sub(PRIME as u64);
    let miss = |from: u64| {
        let along = filter_frame(at - from as f64, step);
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

impl Shift {
    /// Appends what the frames in hand allow, and gives the frames that came to.
    fn give(&mut self, out: &mut Vec<f32>) -> u64 {
        self.stretch.give(&mut self.mid);

        let chunk = self.filter.chunk * 2;
        let mut made = 0;
        let mut done = 0;
        while self.mid.len() - done >= chunk {
            made += self.filter.feed(&self.mid[done..done + chunk], None, out);
            done += chunk;
        }

        self.mid.drain(..done);
        made
    }

    /// The frames that would come next if the stretch's last block ran on, `fade` of them at
    /// most. It leaves the filter spent.
    fn run_on(&mut self, fade: usize) -> Vec<f32> {
        let chunk = self.filter.chunk * 2;

        let mut frames = std::mem::take(&mut self.mid);
        frames.extend_from_slice(self.stretch.onward());

        // Whole chunks only: a short one is filled up with silence, which would be heard here.
        let mut out = Vec::new();
        for piece in frames.chunks_exact(chunk) {
            if out.len() >= fade * 2 {
                break;
            }
            self.filter.feed(piece, None, &mut out);
        }

        out.truncate(fade * 2);
        out
    }
}

impl Filter {
    fn build(ratio: f64, chunk: usize) -> Option<Filter> {
        let params = SincInterpolationParameters {
            sinc_len: SINC_LEN,
            f_cutoff: None,
            oversampling_factor: 256,
            interpolation: SincInterpolationType::Cubic,
            window: WindowFunction::BlackmanHarris2,
        };

        let rs = match Async::<f32>::new_sinc(ratio, 1.0, &params, chunk, 2, FixedAsync::Input) {
            Ok(rs) => rs,
            Err(e) => {
                log::error!("pace filter at ratio {ratio} could not be built: {e}");
                return None;
            }
        };

        let scratch = vec![0.0; rs.output_frames_max() * 2];
        let mut filter = Filter {
            rs,
            chunk,
            scratch,
            skip: 0,
            late: 0.0,
        };
        filter.reset();
        Some(filter)
    }

    /// Starts over at its first frame in.
    fn reset(&mut self) {
        self.rs.reset();
        self.skip = self.rs.output_delay();
        self.late = filter_place(self.skip as f64, 1.0 / self.rs.resample_ratio());
    }

    /// Starts at the output frame `skip`, which the run of output is counted from.
    fn start(&mut self, skip: usize) {
        self.skip = skip;
        self.late = 0.0;
    }

    /// Feeds one chunk, or the `partial` frames of a last short one, and gives how many frames
    /// it appended to `out`.
    fn feed(&mut self, input: &[f32], partial: Option<usize>, out: &mut Vec<f32>) -> u64 {
        let Filter {
            rs,
            chunk,
            scratch,
            skip,
            ..
        } = self;

        let need = rs.output_frames_next();
        if scratch.len() < need * 2 {
            scratch.resize(need * 2, 0.0);
        }
        let frames_in = partial.unwrap_or(*chunk);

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

    impl Pace {
        fn set_speed(&mut self, speed: f64) -> bool {
            self.tune(speed, self.keep_pitch, self.pitch)
        }

        fn set_keep_pitch(&mut self, keep: bool) -> bool {
            self.tune(self.speed, keep, self.pitch)
        }

        fn set_pitch(&mut self, semitones: f64) -> bool {
            self.tune(self.speed, self.keep_pitch, semitones)
        }
    }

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

    /// Every way the two stages combine: neither speed nor stretch, each alone, both, and the
    /// far corners.
    const COMBINATIONS: [(f64, bool, f64); 12] = [
        (1.0, false, 5.0),
        (1.0, true, -5.0),
        (1.0, false, 12.0),
        (1.0, false, -12.0),
        (1.0, false, 0.1),
        (1.25, true, 3.0),
        (1.25, false, 3.0),
        (0.8, true, -7.0),
        (0.5, true, 12.0),
        (2.0, true, -12.0),
        (2.0, false, 12.0),
        (0.5, false, -12.0),
    ];

    #[test]
    fn a_shift_moves_the_note_and_leaves_the_length() {
        for (speed, keep, semitones) in COMBINATIONS {
            let what = format!("{semitones} at {speed}, keep {keep}");
            let mut pace = Pace::new(48_000);
            assert!(pace.tune(speed, keep, semitones));

            let mut at = 0;
            let frames = 192_000;
            let mut out = play(&mut pace, &mut at, frames, 440.0);
            let so_far = (out.len() / 2) as u64;
            assert!(pace.owes());

            let ahead = ((frames + 4_800) as f64 / speed).ceil() as u64;
            assert_eq!(so_far + pace.lead(4_800), ahead, "{what}");

            pace.finish(&mut out);
            assert!(!pace.owes());
            let want = (frames as f64 / speed).ceil() as usize;
            assert_eq!(out.len() / 2, want, "{what}");

            let own = match keep {
                true => 1.0,
                false => speed,
            };
            let heard = 440.0 * own * (semitones / 12.0).exp2();
            let mono = left(&out);
            let mono = &mono[2_400..mono.len() - 9_600];
            let got = pitch(mono);
            assert!(
                (got / heard - 1.0).abs() < 0.004,
                "{what}: {got} of {heard}"
            );

            let rms = (mono.iter().map(|s| s * s).sum::<f32>() / mono.len() as f32).sqrt();
            assert!((rms - 0.707).abs() < 0.02, "{what}: rms {rms}");

            let steepest = (std::f64::consts::TAU * heard / RATE) as f32;
            assert!(roughest(mono) < steepest * 1.25, "{what}: a step");
        }
    }

    #[test]
    fn no_shift_is_the_passthrough_whatever_came_before() {
        let mut pace = Pace::new(48_000);
        assert!(pace.set_pitch(4.0));
        assert!(pace.set_pitch(0.0));

        let original = sine(0, 3000, 440.0);
        let mut buf = original.clone();
        pace.run(&mut buf);
        assert_eq!(buf, original, "bit for bit");

        // And back to it from a shift that was heard.
        assert!(pace.set_pitch(4.0));
        let mut at = 3000;
        play(&mut pace, &mut at, 30_000, 440.0);
        assert!(pace.set_pitch(0.0));
        play(&mut pace, &mut at, 6_000, 440.0);

        let original = sine(at, 3000, 440.0);
        let mut buf = original.clone();
        pace.run(&mut buf);
        assert_eq!(buf, original, "bit for bit again");
        assert!(!pace.owes());
    }

    #[test]
    fn a_change_of_shift_leaves_no_seam() {
        let freq = 200.0;
        let mut pace = Pace::new(48_000);
        let mut at = 0;
        let mut out = play(&mut pace, &mut at, 24_000, freq);
        let mut seams = Vec::new();
        let mut want = 24_000.0;

        // From each kind of stage to every other, and between shifts.
        for (speed, keep, semitones) in [
            (1.0, false, 3.0),
            (1.0, false, 4.0),
            (1.0, false, -4.0),
            (1.0, false, 0.0),
            (1.25, false, 0.0),
            (1.25, false, 2.0),
            (0.75, false, 2.0),
            (0.75, false, 0.0),
            (0.75, true, 0.0),
            (0.75, true, 3.0),
            (1.5, true, 3.0),
            (1.5, true, 0.0),
            (1.0, true, 5.0),
            (1.0, true, 0.0),
        ] {
            seams.push(out.len() / 2);
            assert!(pace.tune(speed, keep, semitones));
            out.extend(play(&mut pace, &mut at, 24_000, freq));
            want += 24_000.0 / speed;
        }
        pace.finish(&mut out);

        let mono = left(&out);
        assert!(
            (mono.len() as f64 - want).abs() < 2_400.0,
            "{} frames of {want}",
            mono.len()
        );

        // The highest note here is 1.25 times and two semitones over.
        let limit = (std::f64::consts::TAU * freq * 1.41 / RATE) as f32 * 1.25;
        assert!(roughest(&mono) < limit, "{} over {limit}", roughest(&mono));

        for (n, seam) in seams.into_iter().enumerate() {
            let near = &mono[seam.saturating_sub(800)..(seam + 1200).min(mono.len())];
            let peak = near.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.97, "peak {peak} at change {n}");

            let rms = (near.iter().map(|s| s * s).sum::<f32>() / near.len() as f32).sqrt();
            assert!((rms - 0.707).abs() < 0.06, "rms {rms} at change {n}");
        }
    }

    #[test]
    fn a_shift_dragged_about_never_leaves_the_clock_behind() {
        let mut pace = Pace::new(48_000);
        let mut at = 0;
        let mut out = play(&mut pace, &mut at, 9_600, 300.0);

        // The clock is right when what's still to come is what the frames taken in leave over.
        let mut straight = true;
        for n in 0..1_500 {
            let semitones = f64::from(n * 7 % 25 - 12);
            assert!(pace.set_pitch(semitones));
            out.extend(play(&mut pace, &mut at, 1_600, 300.0));

            let total = (out.len() / 2) as u64 + pace.lead(0);

            // With no shift what's heard is the input itself, as far off as the last block was.
            // The shift after it takes a moment to be back on the clock.
            let slack = match straight || semitones == 0.0 {
                true => 2_000,
                false => 3,
            };
            straight = semitones == 0.0;

            assert!(
                total.abs_diff(at as u64) <= slack,
                "{total} of {at} after change {n}"
            );
        }

        pace.finish(&mut out);
        assert!(roughest(&left(&out)) < 0.12);
    }

    /// A ramp reads as its own place, so a seam shows how far off it picks up.
    #[test]
    fn a_new_filter_picks_up_where_the_output_ended() {
        let ramp = |from: usize, to: usize| -> Vec<f32> {
            (from..to).flat_map(|n| [n as f32 * 1e-5; 2]).collect()
        };

        for (speed, pitch) in [
            (0.5, 0.0),
            (0.8, 0.0),
            (1.25, 0.0),
            (1.9, 0.0),
            (1.0, 5.0),
            (1.0, -5.0),
            (1.25, 3.0),
        ] {
            let mut pace = Pace::new(48_000);
            pace.run(&mut ramp(0, 9_000));

            assert!(pace.tune(speed, false, pitch));
            let mut out = ramp(9_000, 20_000);
            pace.run(&mut out);

            let picked_up = f64::from(out[0]) * 1e5;
            assert!(
                (picked_up - 9_000.0).abs() < 0.2,
                "{speed}, {pitch}: {picked_up}"
            );
        }
    }

    #[test]
    fn a_reset_starts_a_shift_clean_too() {
        let mut pace = Pace::new(48_000);
        assert!(pace.tune(1.25, true, 5.0));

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
    fn shifts_are_kept_in_range_and_on_tenths() {
        assert_eq!(clamp_pitch(30.0), PITCH_MAX);
        assert_eq!(clamp_pitch(-30.0), PITCH_MIN);
        assert_eq!(clamp_pitch(f64::NAN), 0.0);
        assert_eq!(clamp_pitch(f64::from(3.3f32)), 3.3);
        assert!(clamp_pitch(-0.04).is_sign_positive());

        assert_eq!(step_pitch(-0.5, 1.0), 0.5);
        assert_eq!(step_pitch(11.5, 1.0), PITCH_MAX);
        assert!(is_pitch(3.0, 3.0) && !is_pitch(3.0, 3.1));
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
