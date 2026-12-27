//! Plays the mix faster or slower at the pitch it was made at.
//!
//! The output is short blocks of the input, each faded into the next. A block is taken from
//! near where the speed says the output has got to, and moved within a small range to the spot
//! that most resembles what would have followed the block before it, so the two waveforms line
//! up where they overlap.

use std::collections::VecDeque;

/// A block's length. Half of it overlaps the block before and half the one after.
const BLOCK_SECS: f64 = 0.020;
/// How far either side of its place a block may be moved to line up. This is also how far the
/// clock can be off the sound.
const SEARCH_SECS: f64 = 0.015;

/// The first pass over the places a block could go looks at one in so many, and at one sample
/// in so many of each, at 48 kHz. Both scale with the rate.
const COARSE_PER_48K: usize = 4;
const STRIDE_PER_48K: usize = 2;

/// Frames kept behind the ones a later block can reach. A stage that takes over starts from
/// what's been heard, and with a filter behind the stretch that's up to a chunk and the
/// filter's length back, at four program frames to each stretched one.
const HISTORY: u64 = 4096;
/// Block starts kept, enough to place any frame such a filter still holds.
const STARTS: usize = 64;

pub(crate) struct Stretch {
    block: usize,
    hop: usize,
    search: u64,
    coarse: usize,
    stride: usize,
    /// The fade in over a hop. The fade out is one minus it, so two halves always sum to one.
    rise: Vec<f32>,

    speed: f64,
    /// Program frames in hand, interleaved stereo, the first of them frame `base`.
    input: Vec<f32>,
    /// Left plus right of each, which is what blocks are matched on so both sides move
    /// together.
    mono: Vec<f32>,
    base: u64,

    /// Where the next block starts if it isn't moved.
    ideal: f64,
    /// Where the block before it runs on to, or where the first one starts.
    natural: u64,
    /// Where the latest blocks started, the last of them block `blocks - 1`.
    starts: VecDeque<u64>,
    blocks: u64,
    /// The second half of the block before, faded out, waiting for the next one's first half.
    tail: Vec<f32>,
}

/// How far into a fade of `len` frames frame `n` has come up.
pub(crate) fn rise(n: usize, len: usize) -> f32 {
    let along = n as f64 / len as f64;
    (0.5 - 0.5 * (std::f64::consts::PI * along).cos()) as f32
}

impl Stretch {
    pub fn new(rate: u32, speed: f64) -> Stretch {
        let rate = f64::from(rate.max(1));
        let hop = ((BLOCK_SECS * rate / 2.0).round() as usize).max(8);
        let per_48k = |n: usize| ((n as f64 * rate / 48_000.0).round() as usize).max(1);

        Stretch {
            block: hop * 2,
            hop,
            search: (SEARCH_SECS * rate).round() as u64,
            coarse: per_48k(COARSE_PER_48K),
            stride: per_48k(STRIDE_PER_48K),
            rise: (0..hop).map(|n| rise(n, hop)).collect(),

            speed,
            input: Vec::new(),
            mono: Vec::new(),
            base: 0,

            ideal: 0.0,
            natural: 0,
            starts: VecDeque::new(),
            blocks: 0,
            tail: Vec::new(),
        }
    }

    pub fn set_speed(&mut self, speed: f64) {
        self.speed = speed;
    }

    /// Starts over at program frame `from`, holding `frames`, the first of which is frame
    /// `base`. The first block goes out as it is, with nothing before it to fade from. `ideal`
    /// is where the clock has that block, which may be off `from` by up to the search.
    pub fn begin(&mut self, base: u64, frames: &[f32], from: u64, ideal: f64) {
        self.input.clear();
        self.mono.clear();
        self.tail.clear();
        self.starts.clear();

        self.base = base;
        self.ideal = ideal;
        self.natural = from;
        self.blocks = 0;
        self.take(frames);
    }

    /// Half a block, the length of a fade.
    pub fn hop(&self) -> usize {
        self.hop
    }

    /// Moves the clock's place for the next block.
    pub fn aim(&mut self, ideal: f64) {
        self.ideal = ideal;
    }

    /// Frames of output so far.
    pub fn made(&self) -> u64 {
        self.blocks * self.hop as u64
    }

    /// The program frame heard at output frame `at`, by whichever block is the louder there.
    /// Before the first block it counts back from where that one starts.
    pub fn program_at(&self, at: f64) -> f64 {
        let hop = self.hop as f64;
        let louder = (at / hop - 0.5).floor().max(0.0) as u64;
        let oldest = self.blocks - self.starts.len() as u64;

        let Some(last) = self.blocks.checked_sub(1) else {
            return self.natural as f64 + at;
        };
        let block = louder.clamp(oldest, last);
        self.starts[(block - oldest) as usize] as f64 + at - block as f64 * hop
    }

    pub fn take(&mut self, frames: &[f32]) {
        self.input.extend_from_slice(frames);
        self.mono
            .extend(frames.as_chunks::<2>().0.iter().map(|f| f[0] + f[1]));
    }

    /// Appends every block the frames in hand allow, and gives the frames that came to.
    pub fn give(&mut self, out: &mut Vec<f32>) -> u64 {
        let mut made = 0;
        while self.step(out) {
            made += self.hop as u64;
        }
        made
    }

    /// The frames that would follow the output so far if the last block ran on, as far as the
    /// ones in hand go.
    pub fn onward(&self) -> &[f32] {
        let from = self.natural.saturating_sub(self.base) as usize * 2;
        &self.input[from.min(self.input.len())..]
    }

    /// Gives up the frames in hand to what takes over.
    pub fn hand_back(&mut self) -> Vec<f32> {
        self.mono.clear();
        std::mem::take(&mut self.input)
    }

    fn end(&self) -> u64 {
        self.base + self.mono.len() as u64
    }

    /// Makes one hop of output. False when the frames in hand don't reach far enough yet.
    fn step(&mut self, out: &mut Vec<f32>) -> bool {
        let block = self.block as u64;
        let centre = (self.ideal.round() as u64).max(self.base);
        let lo = centre.saturating_sub(self.search).max(self.base);
        let hi = centre + self.search;
        let natural = self.natural;

        if hi.max(natural) + block > self.end() {
            return false;
        }

        let at = match (lo..=hi).contains(&natural) {
            true => natural,
            false => self.best(natural, centre, lo, hi),
        };

        let from = (at - self.base) as usize * 2;
        let half = self.hop * 2;
        let (first, second) = self.input[from..from + half * 2].split_at(half);

        match self.tail.is_empty() {
            true => out.extend_from_slice(first),
            false => {
                let pairs = first.as_chunks::<2>().0.iter();
                let fading = self.tail.as_chunks::<2>().0.iter();

                for ((frame, was), up) in pairs.zip(fading).zip(&self.rise) {
                    out.push(was[0] + frame[0] * up);
                    out.push(was[1] + frame[1] * up);
                }
            }
        }

        self.tail.clear();
        for (frame, up) in second.as_chunks::<2>().0.iter().zip(&self.rise) {
            self.tail.push(frame[0] * (1.0 - up));
            self.tail.push(frame[1] * (1.0 - up));
        }

        self.natural = at + self.hop as u64;
        self.blocks += 1;
        self.starts.push_back(at);
        if self.starts.len() > STARTS {
            self.starts.pop_front();
        }

        self.ideal += self.hop as f64 * self.speed;
        self.forget();
        true
    }

    /// Drops the frames no later block can reach: the next one is looked for from the search's
    /// near edge, and matched against what follows the block just taken.
    fn forget(&mut self) {
        let next = (self.ideal.round() as u64).saturating_sub(self.search);
        let keep = next
            .min(self.natural)
            .saturating_sub(HISTORY)
            .max(self.base);
        let gone = (keep - self.base) as usize;

        self.input.drain(..gone * 2);
        self.mono.drain(..gone);
        self.base = keep;
    }

    /// The start between `lo` and `hi` whose block is most like the one at `natural`, which is
    /// what the last block ran on into. `centre` wins a tie, silence included.
    fn best(&self, natural: u64, centre: u64, lo: u64, hi: u64) -> u64 {
        let block = |frame: u64| {
            let at = (frame - self.base) as usize;
            &self.mono[at..at + self.block]
        };
        let target = block(natural);

        // How alike in shape, whatever the loudness of the candidate.
        let score = |frame: u64| {
            let (mut dot, mut energy) = (0.0f32, 0.0f32);

            for (a, b) in target.iter().zip(block(frame)).step_by(self.stride) {
                dot += a * b;
                energy += b * b;
            }
            dot / (energy + f32::MIN_POSITIVE).sqrt()
        };

        let better = |best: (u64, f32), frame: u64| {
            let scored = score(frame);
            match scored > best.1 {
                true => (frame, scored),
                false => best,
            }
        };

        let first = (centre, score(centre));
        let rough = (lo..=hi).step_by(self.coarse).fold(first, better);

        let near = self.coarse as u64 - 1;
        let around = rough.0.saturating_sub(near).max(lo)..=(rough.0 + near).min(hi);
        around.fold(rough, better).0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn tone(frames: usize, left: f64, right: f64) -> Vec<f32> {
        let at = |n: usize, hz: f64| (std::f64::consts::TAU * hz * n as f64 / 48_000.0).sin();

        (0..frames)
            .flat_map(|n| [at(n, left) as f32 * 0.5, at(n, right) as f32 * 0.5])
            .collect()
    }

    fn run(speed: f64, input: &[f32]) -> Vec<f32> {
        let mut stretch = Stretch::new(RATE, speed);
        stretch.begin(0, &[], 0, 0.0);

        let mut out = Vec::new();
        for piece in input.chunks(1_400) {
            stretch.take(piece);
            stretch.give(&mut out);
        }
        out
    }

    fn side(samples: &[f32], which: usize) -> Vec<f32> {
        samples.iter().skip(which).step_by(2).copied().collect()
    }

    fn pitch(mono: &[f32]) -> f64 {
        let ups = mono
            .windows(2)
            .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
            .count();
        ups as f64 * 48_000.0 / mono.len() as f64
    }

    fn rms(mono: &[f32]) -> f32 {
        (mono.iter().map(|s| s * s).sum::<f32>() / mono.len() as f32).sqrt()
    }

    #[test]
    fn it_changes_the_length_and_leaves_the_pitch() {
        let input = tone(96_000, 440.0, 660.0);

        for speed in [0.5, 0.75, 1.25, 1.5, 2.0] {
            let out = run(speed, &input);
            let frames = out.len() / 2;
            let want = (96_000.0 / speed) as usize;
            assert!(frames.abs_diff(want) < 6_000, "{frames} frames at {speed}");

            let (left, right) = (side(&out, 0), side(&out, 1));
            assert!((pitch(&left) - 440.0).abs() < 3.0, "left at {speed}");
            assert!((pitch(&right) - 660.0).abs() < 3.0, "right at {speed}");
        }
    }

    #[test]
    fn a_steady_tone_comes_out_as_loud_and_as_smooth_as_it_went_in() {
        let input = tone(96_000, 220.0, 220.0);
        let steepest = (std::f64::consts::TAU * 220.0 / 48_000.0 * 0.5) as f32;

        for speed in [0.5, 0.8, 1.25, 2.0] {
            let left = side(&run(speed, &input), 0);

            let level = rms(&left);
            assert!((level - 0.3536).abs() < 0.01, "rms {level} at {speed}");

            // Blocks that line up add to the same sine. Ones that don't would dip or step.
            let step = left
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).abs())
                .fold(0.0, f32::max);
            assert!(step < steepest * 1.25, "a step of {step} at {speed}");
        }
    }

    #[test]
    fn at_its_own_speed_every_block_follows_the_last_and_nothing_changes() {
        let input = tone(48_000, 440.0, 523.0);
        let out = run(1.0, &input);

        assert!(out.len() > 80_000);
        for (got, want) in out.iter().zip(&input) {
            assert!((got - want).abs() < 1e-6);
        }
    }

    #[test]
    fn silence_stays_silent_and_keeps_its_place() {
        let out = run(1.5, &vec![0.0; 96_000]);

        assert!(out.iter().all(|s| *s == 0.0));
        assert!((out.len() / 2).abs_diff(32_000) < 3_000);
    }

    #[test]
    fn it_holds_only_the_frames_a_later_block_can_reach() {
        let mut stretch = Stretch::new(RATE, 2.0);
        stretch.begin(0, &[], 0, 0.0);

        let mut out = Vec::new();
        for _ in 0..200 {
            stretch.take(&tone(2_000, 300.0, 300.0));
            stretch.give(&mut out);
        }

        // A block, the search either side of it, what one feed leaves over, and the history.
        assert!(
            stretch.mono.len() < 6_000 + HISTORY as usize,
            "holding {}",
            stretch.mono.len()
        );
        assert_eq!(stretch.input.len(), stretch.mono.len() * 2);
    }

    #[test]
    fn what_it_hands_back_starts_where_it_says() {
        let input = tone(20_000, 440.0, 440.0);
        let mut stretch = Stretch::new(RATE, 1.25);
        stretch.begin(0, &input, 0, 0.0);

        let mut out = Vec::new();
        stretch.give(&mut out);
        let (tail, onward) = (stretch.tail.clone(), stretch.onward().to_vec());
        assert_eq!(
            stretch.program_at(stretch.made() as f64),
            stretch.natural as f64
        );

        let hop = stretch.hop;
        assert_eq!(onward, input[stretch.natural as usize * 2..]);
        assert_eq!(stretch.hand_back(), input[stretch.base as usize * 2..]);

        // The half block still to come is the first of what runs on, faded out.
        for n in 0..hop {
            let down = 1.0 - rise(n, hop);
            assert!((tail[n * 2] - onward[n * 2] * down).abs() < 1e-6);
        }
    }

    #[test]
    fn it_places_its_output_on_the_input() {
        let input = tone(96_000, 100.0, 100.0);
        let mut stretch = Stretch::new(RATE, 0.75);
        stretch.begin(0, &input, 0, 0.0);

        let mut out = Vec::new();
        let made = stretch.give(&mut out);

        // Past the middle of a hop only one block is loud, so the input there is the output.
        for block in 1..20 {
            let at = made - block * stretch.hop as u64 - 1;
            let from = stretch.program_at(at as f64);

            assert!((from - at as f64 * 0.75).abs() <= stretch.search as f64 + 480.0);
            let miss = out[at as usize * 2] - input[from as usize * 2];
            assert!(miss.abs() < 0.03, "{miss} at {at}");
        }
    }
}
