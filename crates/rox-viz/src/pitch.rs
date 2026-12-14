//! Pitch tracking for a pitch-locked scope: the period of the fundamental, by
//! McLeod's normalized square difference function (NSDF), and the sub-sample
//! point where that fundamental rises through zero.
//!
//! Nothing here keeps history between frames. Locking hysteresis and the
//! fallback to a level crossing belong to the caller.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use crate::analysis::fft;

/// The lowest pitch the default window can hold two periods of.
pub const MIN_HZ: f32 = 50.0;

const MIN_WINDOW: usize = 512;
const MAX_WINDOW: usize = 8192;

/// McLeod's pick: the first key maximum within this fraction of the highest,
/// which keeps a strong second period from being read as the fundamental.
const PEAK_PICK: f32 = 0.9;

/// The period is re-read at its largest multiple that fits, up to this one,
/// which divides the interpolation error by the multiple.
const MAX_MULTIPLE: usize = 8;

/// Cycles the phase is read over. Eight measured 0.28 samples of wander under
/// hiss against four's 0.35, not worth twice the room.
const PHASE_CYCLES: f64 = 4.0;
const MIN_PHASE_CYCLES: f64 = 2.0;

/// Below this share of the waveform's peak-equivalent level the fundamental's
/// phase is noise, as on a tone whose fundamental is missing.
const MIN_FUNDAMENTAL: f64 = 0.2;

/// Mean power under this is silence.
const SILENT: f64 = 1e-10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pitch {
    /// In samples, fractional.
    pub period: f32,
    /// The NSDF's height at the period: near 1 for a steady tone, near 0 for
    /// noise.
    pub clarity: f32,
}

/// The analysis window for a sample rate: a power of two that holds two
/// periods of [`MIN_HZ`].
pub fn window_for(rate: u32) -> usize {
    let want = (2.0 * rate as f32 / MIN_HZ).ceil() as usize;
    want.next_power_of_two().clamp(MIN_WINDOW, MAX_WINDOW)
}

pub struct PitchTracker {
    size: usize,
    centered: Vec<f32>,
    re: Vec<f32>,
    im: Vec<f32>,
    nsdf: Vec<f32>,
    peaks: Vec<usize>,
}

impl PitchTracker {
    pub fn new(size: usize) -> Self {
        assert!(
            size.is_power_of_two() && (MIN_WINDOW..=MAX_WINDOW).contains(&size),
            "pitch window must be a power of two in {MIN_WINDOW}..={MAX_WINDOW}"
        );
        PitchTracker {
            size,
            centered: vec![0.0; size],
            re: vec![0.0; size * 2],
            im: vec![0.0; size * 2],
            nsdf: vec![0.0; size / 2],
            peaks: Vec::new(),
        }
    }

    pub fn for_rate(rate: u32) -> Self {
        Self::new(window_for(rate))
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// The fundamental's period over the first [`size`](Self::size) samples,
    /// or `None` for silence, garbage or no repeating shape at all.
    pub fn period(&mut self, samples: &[f32]) -> Option<Pitch> {
        let n = self.size;
        let x = samples.get(..n)?;

        let mean = x.iter().map(|&s| s as f64).sum::<f64>() / n as f64;
        if !mean.is_finite() {
            return None;
        }
        let mut energy = 0.0f64;
        for (c, &s) in self.centered.iter_mut().zip(x) {
            *c = (s as f64 - mean) as f32;
            energy += (*c as f64) * (*c as f64);
        }
        if energy / n as f64 <= SILENT {
            return None;
        }

        // Autocorrelation through the power spectrum, zero-padded to twice the
        // window so no lag wraps. The power spectrum is real and even, so a
        // second forward transform is the inverse up to the 2n scale.
        self.re.fill(0.0);
        self.re[..n].copy_from_slice(&self.centered);
        self.im.fill(0.0);
        fft(&mut self.re, &mut self.im);
        for (re, im) in self.re.iter_mut().zip(self.im.iter_mut()) {
            *re = *re * *re + *im * *im;
            *im = 0.0;
        }
        fft(&mut self.re, &mut self.im);

        let scale = 1.0 / (2 * n) as f64;
        let mut m = 2.0 * energy;
        for (tau, slot) in self.nsdf.iter_mut().enumerate() {
            *slot = if m > 0.0 {
                (2.0 * self.re[tau] as f64 * scale / m) as f32
            } else {
                0.0
            };
            let tail = self.centered[n - 1 - tau] as f64;
            let head = self.centered[tau] as f64;
            m -= tail * tail + head * head;
        }

        self.key_maxima();
        let highest = self
            .peaks
            .iter()
            .map(|&p| self.nsdf[p])
            .fold(0.0f32, f32::max);
        if highest <= 0.0 {
            return None;
        }
        let pick = *self
            .peaks
            .iter()
            .find(|&&p| self.nsdf[p] >= PEAK_PICK * highest)?;
        let (lag, clarity) = self.interpolate(pick);

        Some(Pitch {
            period: self.refine(lag, clarity),
            clarity: clarity.min(1.0),
        })
    }

    /// The highest point of each positive lobe after the first negative dip,
    /// skipping a lobe still open at the end of the lags.
    fn key_maxima(&mut self) {
        self.peaks.clear();
        let lags = self.nsdf.len();
        let mut tau = 0;
        while tau < lags && self.nsdf[tau] > 0.0 {
            tau += 1;
        }

        loop {
            while tau < lags && self.nsdf[tau] <= 0.0 {
                tau += 1;
            }
            if tau >= lags {
                break;
            }

            let mut best = tau;
            while tau < lags && self.nsdf[tau] > 0.0 {
                if self.nsdf[tau] > self.nsdf[best] {
                    best = tau;
                }
                tau += 1;
            }
            if tau >= lags {
                break;
            }
            self.peaks.push(best);
        }
    }

    /// The parabola through a peak and its neighbours: its vertex lag and
    /// height.
    fn interpolate(&self, at: usize) -> (f32, f32) {
        let (a, b, c) = (self.nsdf[at - 1], self.nsdf[at], self.nsdf[at + 1]);
        let bend = a - 2.0 * b + c;
        if bend >= 0.0 {
            return (at as f32, b);
        }
        let delta = (0.5 * (a - c) / bend).clamp(-0.5, 0.5);
        (at as f32 + delta, b - 0.25 * (a - c) * delta)
    }

    fn refine(&self, lag: f32, clarity: f32) -> f32 {
        let lags = self.nsdf.len();
        let multiple = (((lags - 2) as f32 / lag) as usize).min(MAX_MULTIPLE);
        if multiple < 2 {
            return lag;
        }

        let guess = (lag * multiple as f32).round() as usize;
        let lo = guess.saturating_sub(2).max(1);
        let hi = (guess + 2).min(lags - 2);
        let Some(best) = (lo..=hi).max_by(|&a, &b| self.nsdf[a].total_cmp(&self.nsdf[b])) else {
            return lag;
        };
        let local =
            self.nsdf[best] >= self.nsdf[best - 1] && self.nsdf[best] >= self.nsdf[best + 1];
        if !local || self.nsdf[best] < PEAK_PICK * clarity {
            return lag;
        }

        let (far, _) = self.interpolate(best);
        far / multiple as f32
    }
}

/// Where the fundamental of the given period rises through zero, as a
/// fractional sample index into `samples` below `limit`, or `None` when the
/// fundamental is too weak to have a phase or there's no room to read it.
///
/// The phase is read twice. The second reading is centred on the first one's
/// answer, so the window sits on the same point of the waveform every frame
/// and the period's error never gets extrapolated: on a glide the average
/// period over the window differs from the one under the trigger.
pub fn rising_zero(samples: &[f32], period: f32, limit: usize) -> Option<f64> {
    let period = period as f64;
    if period.is_nan() || period < 2.0 {
        return None;
    }
    let omega = TAU / period;
    let limit = (limit as f64).min(samples.len() as f64);

    let half = (PHASE_CYCLES / 2.0 * period).min(limit - period);
    let phase = fundamental(samples, half, half, period)?;
    let first = half + (-FRAC_PI_2 - phase).rem_euclid(TAU) / omega;

    let room = samples.len() as f64 - 1.0 - first;
    let phase = fundamental(samples, first, half.min(room), period)?;
    let nudge = (-FRAC_PI_2 - phase + PI).rem_euclid(TAU) - PI;
    let at = first + nudge / omega;
    (at >= 0.0 && at < limit).then_some(at)
}

/// The fundamental's phase at `center`, from a Hann-weighted least-squares
/// fit of one sinusoid at the period over `half` samples either side. Solving
/// for the negative-frequency image as well keeps a short window from
/// biasing the phase on a plain tone.
fn fundamental(samples: &[f32], center: f64, half: f64, period: f64) -> Option<f64> {
    let from = center - half;
    if half < MIN_PHASE_CYCLES / 2.0 * period || from < 0.0 {
        return None;
    }
    let len = 2.0 * half;
    let first = from.ceil() as usize;
    let last = ((from + len).floor() as usize).min(samples.len().checked_sub(1)?);
    let omega = TAU / period;

    let mut carrier = (-omega * (first as f64 - center)).sin_cos();
    let turn = (-omega).sin_cos();
    let mut window = (TAU * (first as f64 - from) / len).sin_cos();
    let wturn = (TAU / len).sin_cos();

    let (mut sr, mut si) = (0.0f64, 0.0f64);
    let (mut w2r, mut w2i) = (0.0f64, 0.0f64);
    let mut w0 = 0.0f64;
    let mut power = 0.0f64;
    for &s in samples.get(first..=last)? {
        let (cs, cc) = carrier;
        let w = 0.5 - 0.5 * window.1;
        let x = s as f64;

        sr += w * x * cc;
        si += w * x * cs;
        w2r += w * (cc * cc - cs * cs);
        w2i += w * 2.0 * cc * cs;
        w0 += w;
        power += w * x * x;

        carrier = rotate(carrier, turn);
        window = rotate(window, wturn);
    }

    // S = a W0 + conj(a) W2, solved for a.
    let det = w0 * w0 - (w2r * w2r + w2i * w2i);
    // Positive tests, so NaN fails them too.
    let solvable = det > 0.0 && power > 0.0;
    if !solvable {
        return None;
    }
    let ar = (sr * w0 - (w2r * sr + w2i * si)) / det;
    let ai = (si * w0 - (w2i * sr - w2r * si)) / det;

    let amplitude = 2.0 * (ar * ar + ai * ai).sqrt();
    let peak_equivalent = (2.0 * power / w0).sqrt();
    let strong = amplitude >= MIN_FUNDAMENTAL * peak_equivalent;
    strong.then(|| ai.atan2(ar))
}

/// Rotates a `(sin, cos)` pair by another.
fn rotate((s, c): (f64, f64), (ts, tc): (f64, f64)) -> (f64, f64) {
    (s * tc + c * ts, c * tc - s * ts)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    /// A frame's worth of feed at 60 Hz, nudged so the frames land on every
    /// sub-sample offset of a period.
    fn frame_ends(count: usize, start: usize) -> Vec<usize> {
        let mut end = start;
        (0..count)
            .map(|k| {
                end += 735 + (k * 37) % 23;
                end
            })
            .collect()
    }

    fn render(len: usize, phase: impl Fn(f64) -> f64, shape: impl Fn(f64) -> f64) -> Vec<f32> {
        (0..len).map(|i| shape(phase(i as f64)) as f32).collect()
    }

    fn tone(hz: f64) -> impl Fn(f64) -> f64 {
        move |t| TAU * hz * t / RATE as f64
    }

    fn sawtooth(phi: f64) -> f64 {
        (1..=20)
            .map(|h| (h as f64 * phi).sin() / h as f64)
            .sum::<f64>()
            * 0.6
    }

    fn rich(phi: f64) -> f64 {
        0.5 * phi.sin()
            + 0.25 * (2.0 * phi + 1.0).sin()
            + 0.15 * (3.0 * phi + 2.0).sin()
            + 0.1 * (5.0 * phi).sin()
    }

    /// Runs the tracker over a stream frame by frame, the way the scope pulls
    /// the newest `pull` samples, and returns the true phase under each
    /// trigger with the period there.
    fn locked_phases(
        signal: &[f32],
        phase: &impl Fn(f64) -> f64,
        pull: usize,
        frames: usize,
    ) -> Vec<(f64, f64)> {
        let mut tracker = PitchTracker::for_rate(RATE);
        frame_ends(frames, pull)
            .into_iter()
            .map(|end| {
                let window = &signal[end - pull..end];
                let pitch = tracker.period(window).expect("a steady tone has a pitch");
                assert!(pitch.clarity > 0.9, "clarity {}", pitch.clarity);

                let at = rising_zero(window, pitch.period, pull / 2).expect("room for the lock");
                let t = (end - pull) as f64 + at;
                let per_sample = (phase(t + 0.5) - phase(t - 0.5)).abs();
                (phase(t).rem_euclid(TAU), per_sample)
            })
            .collect()
    }

    /// The largest frame-to-frame wander of the trigger, in samples.
    fn wander(phases: &[(f64, f64)]) -> f64 {
        phases
            .windows(2)
            .map(|pair| {
                let d = (pair[1].0 - pair[0].0 + std::f64::consts::PI).rem_euclid(TAU)
                    - std::f64::consts::PI;
                (d / pair[1].1).abs()
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn the_window_holds_two_periods_of_the_lowest_pitch() {
        assert_eq!(window_for(44_100), 2048);
        assert_eq!(window_for(48_000), 2048);
        assert_eq!(window_for(96_000), 4096);
        assert_eq!(window_for(384_000), MAX_WINDOW);
        assert_eq!(window_for(8_000), MIN_WINDOW);
    }

    #[test]
    fn sines_read_their_period() {
        for hz in [55.0, 110.0, 220.0, 441.7, 1000.0, 3520.0] {
            let signal = render(4096, tone(hz), f64::sin);
            let pitch = PitchTracker::for_rate(RATE).period(&signal).unwrap();
            let want = RATE as f64 / hz;
            let err = (pitch.period as f64 - want).abs();
            assert!(err < 0.01, "{hz} Hz read {} for {want}", pitch.period);
            assert!(pitch.clarity > 0.95, "{hz} Hz clarity {}", pitch.clarity);
        }
    }

    #[test]
    fn a_sine_locks_within_a_thousandth_of_a_sample() {
        for hz in [82.41, 220.0, 441.7, 1000.0, 2793.8] {
            let phase = tone(hz);
            let signal = render(80_000, &phase, f64::sin);
            let phases = locked_phases(&signal, &phase, 4096, 60);
            let w = wander(&phases);
            assert!(w < 0.001, "{hz} Hz wandered {w} samples");
        }
    }

    #[test]
    fn a_sine_locks_on_its_rising_zero() {
        let phase = tone(220.0);
        let signal = render(20_000, &phase, f64::sin);
        for (phi, _) in locked_phases(&signal, &phase, 4096, 10) {
            let off = (phi + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI;
            assert!(off.abs() < 1e-3, "locked at phase {phi}");
        }
    }

    #[test]
    fn a_sawtooth_holds_still() {
        for hz in [110.0, 261.63, 659.26] {
            let phase = tone(hz);
            let signal = render(80_000, &phase, sawtooth);
            let w = wander(&locked_phases(&signal, &phase, 4096, 60));
            assert!(w < 0.001, "{hz} Hz sawtooth wandered {w} samples");
        }
    }

    #[test]
    fn harmonics_dont_move_the_lock() {
        for hz in [98.0, 196.0, 523.25] {
            let phase = tone(hz);
            let signal = render(80_000, &phase, rich);
            let w = wander(&locked_phases(&signal, &phase, 4096, 60));
            assert!(w < 0.001, "{hz} Hz with harmonics wandered {w} samples");
        }
    }

    #[test]
    fn a_slow_glide_stays_locked() {
        // 220 Hz up to 247 Hz over two seconds, exponentially.
        let (f0, ratio, span) = (220.0f64, 247.0 / 220.0f64, 2.0 * RATE as f64);
        let phase =
            move |t: f64| TAU * f0 * span / RATE as f64 / ratio.ln() * (ratio.powf(t / span) - 1.0);
        let signal = render(span as usize, phase, f64::sin);
        let w = wander(&locked_phases(&signal, &phase, 4096, 100));
        assert!(w < 0.002, "the glide wandered {w} samples");
    }

    /// White noise in -1..1 from a fixed xorshift seed.
    fn noise(len: usize) -> Vec<f32> {
        let mut seed = 0x2545_f491u32;
        (0..len)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as f32 / u32::MAX as f32 * 2.0 - 1.0
            })
            .collect()
    }

    /// About 22 dB of signal over hiss. The lock measured 0.35 samples of
    /// wander. The whole-sample crossing jumped 67, half a period, where the
    /// hiss put a rising step on a falling slope.
    #[test]
    fn a_tone_under_hiss_holds_far_better_than_a_crossing() {
        let phase = tone(329.63);
        let signal: Vec<f32> = render(80_000, &phase, f64::sin)
            .into_iter()
            .zip(noise(80_000))
            .map(|(s, n)| s * 0.5 + n * 0.05)
            .collect();
        let locked = wander(&locked_phases(&signal, &phase, 4096, 60));

        let crossed: Vec<(f64, f64)> = frame_ends(60, 4096)
            .into_iter()
            .map(|end| {
                let window = &signal[end - 4096..end];
                let at = (0..2048)
                    .find(|&i| window[i] <= 0.0 && window[i + 1] > 0.0)
                    .unwrap();
                let t = (end - 4096 + at) as f64;
                (
                    phase(t).rem_euclid(TAU),
                    (phase(t + 0.5) - phase(t - 0.5)).abs(),
                )
            })
            .collect();
        let crossed = wander(&crossed);

        assert!(locked < 0.5, "the lock wandered {locked} samples");
        assert!(locked * 4.0 < crossed, "lock {locked}, crossing {crossed}");
    }

    #[test]
    fn noise_has_no_clear_pitch() {
        let noise = noise(4096);
        let clarity = PitchTracker::for_rate(RATE)
            .period(&noise)
            .map_or(0.0, |p| p.clarity);
        assert!(clarity < 0.5, "noise read clarity {clarity}");
    }

    #[test]
    fn silence_and_garbage_have_no_pitch() {
        let mut tracker = PitchTracker::for_rate(RATE);
        assert_eq!(tracker.period(&[0.0; 4096]), None);
        assert_eq!(tracker.period(&[0.25; 4096]), None);
        assert_eq!(tracker.period(&[f32::NAN; 4096]), None);
        assert_eq!(tracker.period(&[0.5; 16]), None);

        assert_eq!(rising_zero(&[0.0; 4096], 100.0, 2048), None);
        assert_eq!(rising_zero(&[f32::NAN; 4096], 100.0, 2048), None);
        assert_eq!(rising_zero(&[0.5; 4096], f32::NAN, 2048), None);
        assert_eq!(rising_zero(&[0.5; 4096], 0.0, 2048), None);
    }

    #[test]
    fn a_lock_needs_two_periods_of_room() {
        let signal = render(300, tone(220.0), f64::sin);
        assert_eq!(rising_zero(&signal, RATE as f32 / 220.0, 300), None);
    }

    #[test]
    fn a_missing_fundamental_gives_no_phase() {
        let phase = tone(110.0);
        let signal = render(4096, &phase, |phi| {
            (2.0 * phi).sin() * 0.5 + (3.0 * phi).sin() * 0.5
        });
        assert_eq!(rising_zero(&signal, RATE as f32 / 110.0, 2048), None);
    }

    /// `cargo test --release -p rox-viz pitch_cost -- --ignored --nocapture`
    /// measured the period at 110 to 114 us and the lock at 4.8 us per frame
    /// on the dev machine, for the 2048-sample window at 44.1 kHz.
    #[test]
    #[ignore]
    fn pitch_cost() {
        let phase = tone(220.0);
        let signal = render(4096, &phase, rich);
        let mut tracker = PitchTracker::for_rate(RATE);
        let period = tracker.period(&signal).unwrap().period;
        let rounds = 4000;

        let started = std::time::Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(tracker.period(std::hint::black_box(&signal)));
        }
        let read = started.elapsed().as_secs_f64() / rounds as f64;

        let started = std::time::Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(rising_zero(std::hint::black_box(&signal), period, 2048));
        }
        let lock = started.elapsed().as_secs_f64() / rounds as f64;

        println!("period {:.1} us, lock {:.1} us", read * 1e6, lock * 1e6);
    }
}
