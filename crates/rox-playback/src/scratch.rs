//! A hand on the record. The output callback keeps what it played, and while a hand holds the
//! disc it plays from that at the speed the disc turns, backwards included.
//!
//! The callback takes frames off the ring only as the head needs them, and a head left behind
//! plays its way back up to the ring at speed 1, so letting go lands on the very next frame.
//!
//! A hand that nears the oldest frame kept gets more: the decode thread winds the track back
//! and plays it again from there, and the callback takes that onto a second record while the
//! head carries on over the first. Once the second reaches past the head, the head moves onto
//! it, at the same place in the track.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU32, AtomicU64, Ordering};

use rtrb::Consumer;

/// How much of what played is kept to turn back through.
pub const KEEP_SECS: u32 = 20;

/// How far behind the hand the head trails at speed 1. Short enough to feel held, long enough
/// that the steps between two words from the hand don't reach the pitch.
const FOLLOW_SECS: f64 = 0.040;
/// A quarter of the above, which makes the chase critically damped: no overshoot, no ringing.
const SETTLE_SECS: f64 = 0.010;
/// How quickly a head let go finds the player's own speed.
const BACK_SECS: f64 = 0.030;
/// The hand's last speed carries the target this long past its last word, and no further.
const CARRY_SECS: f64 = 0.050;
/// A held disc that says nothing for this long was let go by something that never said so.
const SILENT_SECS: f64 = 1.0;

/// How far back a wind takes the track, and how near the oldest frame the head gets first.
/// Together with the cover below they have to fit on one record.
pub(crate) const WIND_SECS: f64 = 10.0;
pub(crate) const WIND_NEAR_SECS: f64 = 6.0;
/// How far past the head the wound audio reaches before the head moves onto it.
const COVER_SECS: f64 = 0.25;
/// The two takes of the same moment are blended over this many frames.
const BLEND: u32 = 256;

/// The fastest the head moves, in frames a frame.
const FASTEST: f64 = 12.0;
/// Under this speed the sound fades out, so a disc held still is silence and not a held sample.
const QUIET_UNDER: f64 = 0.05;
/// Slower than this with nowhere to go, the head is still.
const STILL: f64 = 1e-5;
/// A head back at speed 1 reaches a whole frame over about this many frames.
const SNAP_FRAMES: f64 = 64.0;

/// Frames the interpolator reads either side of the head.
const BEFORE: u64 = 1;
const AFTER: u64 = 2;

const NORMAL: u8 = 0;
const HELD: u8 = 1;
const BACK: u8 = 2;

const IDLE: u8 = 0;
/// The decode thread says the next flush is a wind.
const ASKED: u8 = 1;
/// The wound audio is coming off the ring, and the head is still on the record before it.
const FILLING: u8 = 2;

pub struct Scratch {
    /// What played, interleaved stereo, frame `n` at `n % frames`.
    played: Box<[AtomicU32]>,
    /// A second record for a wind to fill, made at the first hold.
    spare: OnceLock<Box<[AtomicU32]>>,
    /// Which of the two holds frame `cut` and after. The other holds what came before it.
    live: AtomicU8,
    cut: AtomicU64,
    frames: u64,
    cover: f64,

    follow: f64,
    settle: f64,
    back: f64,
    carry: f64,
    silent: u64,

    // ── From the hand ──
    on: AtomicBool,
    /// Frames the disc has turned since it was taken, and how fast it's turning.
    offset: AtomicU64,
    speed: AtomicU64,
    /// Moves with every word from the hand, and with every new hold.
    stamp: AtomicU64,
    takes: AtomicU64,

    // ── The callback's own ──
    phase: AtomicU8,
    /// The next frame to play, and how fast it's moving.
    head: AtomicU64,
    vel: AtomicU64,
    /// Where the head was at offset zero.
    grab: AtomicU64,
    seen: AtomicU64,
    since: AtomicU64,
    took: AtomicU64,
    /// The first frame since the ring was last thrown away. What played before it belongs to
    /// somewhere else in the queue, so the head stops here.
    floor: AtomicU64,
    /// How far the head trails what's been taken off the ring. Under zero while a wind fills.
    behind: AtomicI64,

    // ── A wind ──
    wind: AtomicU8,
    /// Added to a frame of the record before the wind to find it in the wound audio. Good once
    /// `mapped` says the decode thread has placed the wound audio on the clock.
    shift: AtomicI64,
    mapped: AtomicBool,
    /// Frames of blend left, and the oldest frame of the record being left.
    blend: AtomicU32,
    left: AtomicU64,
    /// The oldest frame the head can reach, and the one the track has nothing before.
    low: AtomicU64,
    wall: AtomicU64,
}

fn load(cell: &AtomicU64) -> f64 {
    f64::from_bits(cell.load(Ordering::Relaxed))
}

fn store(cell: &AtomicU64, value: f64) {
    cell.store(value.to_bits(), Ordering::Relaxed);
}

/// The share of a gap closed each frame by a one-pole with this time constant.
fn per_frame(secs: f64, rate: f64) -> f64 {
    1.0 - (-1.0 / (secs * rate)).exp()
}

impl Scratch {
    pub fn new(device_rate: u32) -> Scratch {
        let rate = f64::from(device_rate.max(1));
        let frames = u64::from(device_rate.max(1)) * u64::from(KEEP_SECS);

        Scratch {
            played: (0..frames * 2).map(|_| AtomicU32::new(0)).collect(),
            spare: OnceLock::new(),
            live: AtomicU8::new(0),
            cut: AtomicU64::new(0),
            frames,
            cover: COVER_SECS * rate,

            follow: FOLLOW_SECS * rate,
            settle: per_frame(SETTLE_SECS, rate),
            back: per_frame(BACK_SECS, rate),
            carry: CARRY_SECS * rate,
            silent: (SILENT_SECS * rate) as u64,

            on: AtomicBool::new(false),
            offset: AtomicU64::new(0f64.to_bits()),
            speed: AtomicU64::new(0f64.to_bits()),
            stamp: AtomicU64::new(0),
            takes: AtomicU64::new(0),

            phase: AtomicU8::new(NORMAL),
            head: AtomicU64::new(0f64.to_bits()),
            vel: AtomicU64::new(0f64.to_bits()),
            grab: AtomicU64::new(0f64.to_bits()),
            seen: AtomicU64::new(0),
            since: AtomicU64::new(0),
            took: AtomicU64::new(0),
            floor: AtomicU64::new(0),
            behind: AtomicI64::new(0),

            wind: AtomicU8::new(IDLE),
            shift: AtomicI64::new(0),
            mapped: AtomicBool::new(false),
            blend: AtomicU32::new(0),
            left: AtomicU64::new(0),
            low: AtomicU64::new(0),
            wall: AtomicU64::new(u64::MAX),
        }
    }

    // ── The hand ──

    /// Takes the disc in hand where it is.
    pub fn take(&self) {
        self.spare
            .get_or_init(|| (0..self.frames * 2).map(|_| AtomicU32::new(0)).collect());

        store(&self.offset, 0.0);
        store(&self.speed, 0.0);
        self.stamp.fetch_add(1, Ordering::Relaxed);
        self.takes.fetch_add(1, Ordering::Relaxed);
        self.on.store(true, Ordering::Release);
    }

    /// Where the disc has turned to since it was taken, in device frames, and how fast it's
    /// turning, in frames a frame. Said again every frame it's held, moving or not.
    pub fn turn(&self, offset: f64, speed: f64) {
        store(&self.offset, offset);
        store(&self.speed, speed);
        self.stamp.fetch_add(1, Ordering::Relaxed);
    }

    /// Lets go. The head finds the player's speed and plays its way back to the ring.
    pub fn let_go(&self) {
        self.on.store(false, Ordering::Release);
    }

    pub fn held(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// How far the head trails the frames taken off the ring. While a wind fills the head can
    /// be ahead of them, and this is under zero.
    pub fn behind(&self) -> i64 {
        self.behind.load(Ordering::Relaxed)
    }

    // ── The decode thread ──

    /// The oldest frame the head can reach, when a held head is within `within` frames of it
    /// and the track may have more before it.
    pub(crate) fn near_low(&self, within: u64) -> Option<u64> {
        let held = self.on.load(Ordering::Relaxed) && self.phase.load(Ordering::Relaxed) == HELD;
        let free = self.wind.load(Ordering::Acquire) == IDLE
            && self.blend.load(Ordering::Relaxed) == 0
            && self.spare.get().is_some();
        if !held || !free {
            return None;
        }

        let low = self.low.load(Ordering::Relaxed);
        let near = load(&self.head) - (low as f64) < within as f64;
        (near && low != self.wall.load(Ordering::Relaxed)).then_some(low)
    }

    /// There's nothing to wind back to before frame `low`.
    pub(crate) fn wall_at(&self, low: u64) {
        self.wall.store(low, Ordering::Relaxed);
    }

    /// The flush that follows is a wind: the hand keeps the disc through it.
    pub(crate) fn ask_wind(&self) {
        self.wind.store(ASKED, Ordering::Release);
    }

    /// The wound audio is on the clock: a frame of the record before it is `shift` further on
    /// in it.
    pub(crate) fn map(&self, shift: i64) {
        self.shift.store(shift, Ordering::Relaxed);
        self.mapped.store(true, Ordering::Release);
    }

    // ── The callback ──

    /// Whether the callback has anything of scratch's to do this block.
    pub(crate) fn engaged(&self) -> bool {
        self.on.load(Ordering::Acquire) || self.phase.load(Ordering::Relaxed) != NORMAL
    }

    /// Whether a hand is on the disc or it's still turning from one. A disc let go under a
    /// pause stands off the ring until play, with nothing to sound meanwhile.
    pub(crate) fn sounding(&self) -> bool {
        self.held() || (self.phase.load(Ordering::Relaxed) != NORMAL && load(&self.vel) != 0.0)
    }

    /// The ring was thrown away at frame `at`. Says whether that was a wind, which the hand
    /// keeps the disc through. Anything else is a seek or a skip, and ends the hold.
    pub(crate) fn flushed(&self, at: u64) -> bool {
        let asked = self.wind.swap(IDLE, Ordering::Acquire) == ASKED;
        let engaged = self.phase.load(Ordering::Relaxed) != NORMAL;
        if !asked || !engaged || self.spare.get().is_none() {
            self.drop_back(at);
            return false;
        }

        // What follows goes onto the other record. The head stays on this one until the
        // other reaches past it.
        self.cut.store(at, Ordering::Relaxed);
        self.live.fetch_xor(1, Ordering::Relaxed);
        self.mapped.store(false, Ordering::Relaxed);
        self.wind.store(FILLING, Ordering::Relaxed);
        true
    }

    /// A seek or a skip threw the ring away at frame `at`: the head goes with it, and can't be
    /// turned back past it until a wind brings what's before it.
    pub(crate) fn drop_back(&self, at: u64) {
        self.floor.store(at, Ordering::Relaxed);
        self.phase.store(NORMAL, Ordering::Relaxed);
        self.behind.store(0, Ordering::Relaxed);

        self.wind.store(IDLE, Ordering::Relaxed);
        self.blend.store(0, Ordering::Relaxed);
        self.wall.store(u64::MAX, Ordering::Relaxed);
    }

    /// The record frame `n` is on.
    fn record(&self, n: u64) -> &[AtomicU32] {
        let first = self.live.load(Ordering::Relaxed) == 0;
        let after = n >= self.cut.load(Ordering::Relaxed);

        match (first == after, self.spare.get()) {
            (false, Some(spare)) => spare,
            _ => &self.played,
        }
    }

    /// Keeps frames just taken off the ring, the first of them frame `from`.
    pub(crate) fn keep(&self, from: u64, samples: impl Iterator<Item = f32>) {
        let record = self.record(from);
        let len = record.len();
        let mut at = (from % self.frames) as usize * 2;

        for sample in samples {
            record[at].store(sample.to_bits(), Ordering::Relaxed);
            at += 1;
            if at == len {
                at = 0;
            }
        }
    }

    fn frame(&self, n: u64) -> (f32, f32) {
        let record = self.record(n);
        let at = (n % self.frames) as usize * 2;
        (
            f32::from_bits(record[at].load(Ordering::Relaxed)),
            f32::from_bits(record[at + 1].load(Ordering::Relaxed)),
        )
    }

    /// The sound at a point between frames, through the four around it.
    fn between(&self, head: f64) -> (f32, f32) {
        let base = head.floor();
        let t = (head - base) as f32;
        let n = base as u64;

        let (a, b, c, d) = (
            self.frame(n.saturating_sub(BEFORE)),
            self.frame(n),
            self.frame(n + 1),
            self.frame(n + AFTER),
        );
        (
            hermite(a.0, b.0, c.0, d.0, t),
            hermite(a.1, b.1, c.1, d.1, t),
        )
    }

    /// Takes up to `want` frames off the ring onto the record, and says how many.
    fn pull(&self, ring: &mut Consumer<f32>, delivered: u64, want: u64) -> u64 {
        let take = (want as usize).min(ring.slots() / 2);
        let Ok(chunk) = ring.read_chunk(take * 2) else {
            return 0;
        };

        let (head, tail) = chunk.as_slices();
        self.keep(delivered, head.iter().chain(tail).copied());
        chunk.commit_all();
        take as u64
    }

    /// Plays the next frames from the record into `out`, interleaved stereo, and says how many
    /// it played. Fewer than `out` holds means the head is back on the ring, which plays the
    /// rest. `consumed` counts the frames taken off the ring, here as everywhere.
    pub(crate) fn render(
        &self,
        out: &mut [f32],
        ring: &mut Consumer<f32>,
        consumed: &AtomicU64,
        playing: bool,
    ) -> usize {
        let mut delivered = consumed.load(Ordering::Relaxed);
        let mut phase = self.phase.load(Ordering::Relaxed);
        let on = self.on.load(Ordering::Acquire);

        let offset = load(&self.offset);
        let speed = load(&self.speed);
        let stamp = self.stamp.load(Ordering::Relaxed);

        let (mut head, mut vel, mut grab);
        let mut seen = self.seen.load(Ordering::Relaxed);
        let mut since = self.since.load(Ordering::Relaxed);

        // A new hold counts its turns from where the head is. One that a seek cut across is
        // the same hold still: it carries on from where the head is now with no jump.
        let takes = self.takes.load(Ordering::Relaxed);
        let fresh = takes != self.took.swap(takes, Ordering::Relaxed);
        let from = |head: f64| if fresh { head } else { head - offset };

        if phase == NORMAL {
            if !on {
                return 0;
            }

            // Taken where it plays, at the speed it was playing.
            head = delivered as f64;
            vel = if playing { 1.0 } else { 0.0 };
            grab = from(head);
            phase = HELD;
            (seen, since) = (stamp, 0);
        } else {
            head = load(&self.head);
            vel = load(&self.vel);
            grab = load(&self.grab);

            // Taken again before the head was back on the ring.
            if on && (phase == BACK || fresh) {
                grab = from(head);
                phase = HELD;
                (seen, since) = (stamp, 0);
            }
        }

        if stamp != seen {
            (seen, since) = (stamp, 0);
        }
        if phase == HELD && (!on || since > self.silent) {
            self.on.store(false, Ordering::Release);
            phase = BACK;
        }

        let own = if playing { 1.0 } else { 0.0 };
        let mut floor = self.floor.load(Ordering::Relaxed);
        let lead = FASTEST * self.follow;
        let mut played = 0;

        let cut = self.cut.load(Ordering::Relaxed);
        let mut filling = self.wind.load(Ordering::Relaxed) == FILLING;
        let mapped = filling && self.mapped.load(Ordering::Acquire);
        let shift = self.shift.load(Ordering::Relaxed) as f64;
        let mut blend = self.blend.load(Ordering::Relaxed);

        // While a wind fills, the head is on the record before it, which ends at the cut and
        // stops short of what the other record has room to cover.
        let room = (cut + self.frames).saturating_sub(AFTER + 2) as f64 - self.cover;
        let mut ends = match mapped {
            true => (cut as f64).min(room - shift).max(0.0) as u64,
            false => cut,
        };

        if mapped {
            // The wound audio comes off the ring as fast as it's made, until it reaches past
            // the head. Then the head moves onto it, at the same place in the track.
            let cover = head + shift + self.cover;
            let space = (cut + self.frames - 1).saturating_sub(delivered);
            let want = (cover - delivered as f64).ceil().max(0.0) as u64;
            delivered += self.pull(ring, delivered, want.min(space));

            if delivered as f64 >= cover {
                let onto = (head + shift).max((cut + BEFORE) as f64);
                grab += onto - head;
                head = onto;

                let kept = cut.saturating_sub(self.frames - AFTER - 1);
                self.left.store(kept.max(floor) + BEFORE, Ordering::Relaxed);
                floor = cut;
                self.floor.store(cut, Ordering::Relaxed);
                filling = false;
                blend = BLEND;
            }
        }

        let left = self.left.load(Ordering::Relaxed) as f64;
        let before = (left, (cut.saturating_sub(AFTER + 1) as f64).max(left));

        for frame in out.as_chunks_mut::<2>().0 {
            if !filling {
                ends = delivered;
            }
            let kept = ends.saturating_sub(self.frames - AFTER - 1);
            let oldest = kept.max(floor) + BEFORE;

            // Back on the ring: the next frame to play is the next one it holds.
            if !filling && phase == BACK && vel == 1.0 && head >= delivered as f64 {
                phase = NORMAL;
                break;
            }

            // On a whole frame at speed it reads that frame as it was. Anywhere else it reads
            // between frames, and the ones after the head come off the ring as it reaches them.
            let whole = vel == 1.0 && head.fract() == 0.0;
            let reach = head.floor() as u64 + if whole { 1 } else { AFTER + 1 };
            if reach > delivered && !filling {
                delivered += self.pull(ring, delivered, reach - delivered);
                ends = delivered;
            }

            let loud = (vel.abs() / QUIET_UNDER).min(1.0) as f32;
            let (l, r) = if reach > ends {
                // The ring is dry: it waits at the last frame there is.
                head = ends.saturating_sub(AFTER + 1) as f64;
                vel = 0.0;
                blend = 0;
                (0.0, 0.0)
            } else if whole {
                self.frame(head as u64)
            } else {
                let (l, r) = self.between(head.max(oldest as f64));
                (l * loud, r * loud)
            };

            // Just onto the wound audio, the record it left fades out under it.
            let (l, r) = match blend {
                0 => (l, r),

                left => {
                    let (was_l, was_r) = self.between((head - shift).clamp(before.0, before.1));
                    let share = left as f32 / BLEND as f32;
                    blend -= 1;
                    (
                        l + (was_l * loud - l) * share,
                        r + (was_r * loud - r) * share,
                    )
                }
            };
            frame[0] = l;
            frame[1] = r;
            played += 1;

            let step = match phase {
                HELD => {
                    let asked = grab + offset + speed * (since as f64).min(self.carry);

                    // The record slips under a hand that outruns it, so the sound has no
                    // ground left to make up once the hand stops.
                    let target = head + (asked - head).clamp(-lead, lead);
                    grab += target - asked;

                    let want = (target - head) / self.follow;

                    vel += (want - vel) * self.settle;
                    if vel.abs() < STILL && want.abs() < STILL {
                        vel = 0.0;
                    }
                    since += 1;
                    vel
                }

                _ => {
                    vel += (own - vel) * self.back;
                    if (vel - own).abs() < 1e-3 {
                        vel = own;
                    }

                    // At speed, the last fraction of a frame is eased away, so the ring's whole
                    // frames take over from a whole frame.
                    let over = head.fract();
                    match vel == 1.0 && over != 0.0 {
                        true => {
                            let to_whole = if over < 0.5 { -over } else { 1.0 - over };
                            let ease = to_whole.clamp(-1.0 / SNAP_FRAMES, 1.0 / SNAP_FRAMES);
                            match ease == to_whole {
                                true => (head + 1.0 + ease).round() - head,
                                false => 1.0 + ease,
                            }
                        }
                        false => vel,
                    }
                }
            };

            head += step;
            if head < oldest as f64 {
                head = oldest as f64;
                vel = vel.max(0.0);
            }

            // Spun forward it runs through the ring many frames at a time, and goes only as
            // far as the ring has them.
            if filling {
                head = head.min(ends as f64);
            } else if head > delivered as f64 {
                delivered += self.pull(ring, delivered, head.ceil() as u64 - delivered);
                head = head.min(delivered as f64);
            }
        }

        // Where the head is among the frames off the ring. Once a wind is on the clock that's
        // its place in the wound audio, which the ring may not have reached yet.
        let heard = match mapped && filling {
            true => (head + shift).floor() as i64,
            false => (head.floor() as u64).min(delivered) as i64,
        };
        let trail = delivered as i64 - heard;
        self.behind
            .store(if phase == NORMAL { 0 } else { trail }, Ordering::Relaxed);
        consumed.store(delivered, Ordering::Relaxed);

        let top = if filling { cut } else { delivered };
        let kept = top.saturating_sub(self.frames - AFTER - 1);
        self.low.store(kept.max(floor) + BEFORE, Ordering::Relaxed);
        self.blend.store(blend, Ordering::Relaxed);

        self.phase.store(phase, Ordering::Relaxed);
        store(&self.head, head);
        store(&self.vel, vel);
        store(&self.grab, grab);
        self.seen.store(seen, Ordering::Relaxed);
        self.since.store(since, Ordering::Relaxed);

        // Last, once the head and the oldest frame say where they are on the new record: the
        // decode thread reads them to decide on the next wind.
        if mapped && !filling {
            self.wind.store(IDLE, Ordering::Release);
        }

        played
    }
}

/// Catmull-Rom through four evenly spaced points, `t` of the way from `b` to `c`.
fn hermite(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    let c0 = b;
    let c1 = 0.5 * (c - a);
    let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let c3 = 0.5 * (d - a) + 1.5 * (b - c);

    ((c3 * t + c2) * t + c1) * t + c0
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::{Producer, RingBuffer};

    const RATE: u32 = 48_000;

    /// A record whose frame `n` holds `n` on the left and `-n` on the right, so a sample read
    /// back says where the head was.
    struct Deck {
        scratch: Scratch,
        ring: Consumer<f32>,
        feed: Producer<f32>,
        fed: u64,
        /// What a wind has added to the frame numbers so far. A sample still says where in
        /// the program the head is: its frame less this.
        wound: i64,
        consumed: AtomicU64,
    }

    impl Deck {
        fn new() -> Deck {
            let (feed, ring) = RingBuffer::<f32>::new(RATE as usize);
            Deck {
                scratch: Scratch::new(RATE),
                ring,
                feed,
                fed: 0,
                wound: 0,
                consumed: AtomicU64::new(0),
            }
        }

        fn top_up(&mut self) {
            while self.feed.slots() >= 2 {
                let at = (self.fed as i64 - self.wound) as f32;
                self.feed.push(at).unwrap();
                self.feed.push(-at).unwrap();
                self.fed += 1;
            }
        }

        /// Throws the ring away the way a seek does, and says whether the hand kept the disc.
        fn flush(&mut self) -> bool {
            while self.ring.pop().is_ok() {}
            self.fed = self.consumed.load(Ordering::Relaxed);

            self.scratch.flushed(self.fed)
        }

        /// Winds the program `back` frames from the oldest frame in reach, as the decode
        /// thread does.
        fn wind(&mut self, low: u64, back: i64) {
            self.scratch.ask_wind();
            assert!(self.flush(), "the hand keeps the disc through a wind");

            let shift = self.fed as i64 + back - low as i64;
            self.wound += shift;
            self.scratch.map(shift);
        }

        /// Turns the disc from one offset to another at `speed`, then holds it there until
        /// the head has caught up.
        fn turn_to(&mut self, from: f64, to: f64, speed: f64) {
            let step = speed.abs() * 800.0;
            let steps = ((to - from).abs() / step).ceil() as u32;

            for n in 1..=steps {
                let offset = from + (to - from) * f64::from(n) / f64::from(steps);
                self.scratch.turn(offset, speed);
                self.play(800, true);
            }
            self.hold_at(to, 24_000);
        }

        /// Where in the program the head is.
        fn at(&self) -> i64 {
            self.head() as i64 - self.wound
        }

        /// Plays `frames` the way the callback does: scratch first, the ring for the rest.
        fn play(&mut self, frames: usize, playing: bool) -> Vec<f32> {
            let mut heard = Vec::with_capacity(frames);
            let mut left = frames;

            while left > 0 {
                self.top_up();
                let block = left.min(256);
                let mut out = vec![0.0f32; block * 2];

                let mut done = match self.scratch.engaged() {
                    true => self
                        .scratch
                        .render(&mut out, &mut self.ring, &self.consumed, playing),
                    false => 0,
                };

                while done < block && playing {
                    let at = self.consumed.load(Ordering::Relaxed);
                    let l = self.ring.pop().unwrap();
                    let r = self.ring.pop().unwrap();

                    self.scratch.keep(at, [l, r].into_iter());
                    self.consumed.store(at + 1, Ordering::Relaxed);
                    out[done * 2] = l;
                    done += 1;
                }

                heard.extend(out.as_chunks::<2>().0.iter().map(|f| f[0]));
                left -= block;
            }
            heard
        }

        /// Holds the disc turned to `offset` for `frames`, saying so as often as a panel does.
        fn hold_at(&mut self, offset: f64, frames: usize) -> Vec<f32> {
            let mut heard = Vec::with_capacity(frames);
            while heard.len() < frames {
                self.scratch.turn(offset, 0.0);
                heard.extend(self.play(800.min(frames - heard.len()), true));
            }
            heard
        }

        fn head(&self) -> u64 {
            (self.consumed.load(Ordering::Relaxed) as i64 - self.scratch.behind()) as u64
        }
    }

    #[test]
    fn with_no_hand_on_it_the_ring_plays_straight_through() {
        let mut deck = Deck::new();
        let heard = deck.play(2_000, true);

        assert!(heard.iter().enumerate().all(|(n, s)| *s == n as f32));
        assert_eq!(deck.head(), 2_000);
    }

    #[test]
    fn a_disc_held_still_stops_and_goes_quiet() {
        let mut deck = Deck::new();
        deck.play(10_000, true);

        deck.scratch.take();
        let heard = deck.play(24_000, true);

        // It stops within the follow time of where it was taken, and the ring waits.
        let head = deck.head();
        assert!((9_990..12_500).contains(&head), "stopped at {head}");
        assert!(
            heard[20_000..].iter().all(|s| *s == 0.0),
            "silent once still"
        );
        assert!(deck.consumed.load(Ordering::Relaxed) < 12_600);
    }

    #[test]
    fn turned_back_it_plays_backwards_to_where_the_hand_put_it() {
        let mut deck = Deck::new();
        deck.play(48_000, true);
        deck.scratch.take();

        // Half a second back over half a second, said every 256 frames as a panel would.
        let mut heard = Vec::new();
        for step in 1..=94 {
            let turned = -(step as f64 * 256.0);
            deck.scratch.turn(turned, -1.0);
            heard.extend(deck.play(256, true));
        }

        // Backwards at the speed the hand turns it, a follow time behind.
        let falling = heard[4_800..].windows(2).all(|pair| pair[1] < pair[0]);
        assert!(falling, "every sample is earlier than the one before");

        let rate = (heard[9_600] - heard[19_200]) / 9_600.0;
        assert!((rate - 1.0).abs() < 0.02, "at speed {rate}");

        deck.scratch.turn(-24_000.0, 0.0);
        deck.play(24_000, true);
        let head = deck.head();
        assert!(
            head.abs_diff(48_000 - 24_000) < 1_500,
            "came to rest at {head}"
        );
    }

    #[test]
    fn let_go_it_plays_back_up_to_the_ring_without_a_frame_lost_or_twice() {
        let mut deck = Deck::new();
        deck.play(48_000, true);

        deck.scratch.take();
        deck.scratch.turn(-12_000.0, 0.0);
        deck.play(24_000, true);
        let taken = deck.consumed.load(Ordering::Relaxed);

        deck.scratch.let_go();
        let heard = deck.play(30_000, true);

        // Once it's at speed every sample is the frame after the last, through the point
        // where the record runs out and the ring takes over.
        let at_speed = heard
            .windows(2)
            .rposition(|pair| pair[1] - pair[0] != 1.0)
            .map_or(0, |last_off| last_off + 1);
        assert!(at_speed < 12_000, "at speed after {at_speed} frames");

        let run = &heard[at_speed..];
        assert!(run[0] < taken as f32, "at speed while still on the record");
        assert!(
            *run.last().unwrap() > taken as f32,
            "and on past the ring's first frame"
        );

        assert!(!deck.scratch.engaged());
        assert_eq!(deck.scratch.behind(), 0);
    }

    #[test]
    fn turned_forward_it_takes_the_frames_it_needs_and_stops_where_the_ring_runs_dry() {
        let mut deck = Deck::new();
        deck.play(10_000, true);
        deck.scratch.take();

        // A second forward at twice its speed, then held there. The ring holds half a second
        // and is topped up between blocks.
        let mut heard = Vec::new();
        for step in 1..=30 {
            deck.scratch.turn(f64::from(step) * 1_600.0, 2.0);
            heard.extend(deck.play(800, true));
        }
        heard.extend(deck.hold_at(48_000.0, 24_000));

        let peak = heard.iter().fold(0.0f32, |m, s| m.max(*s));
        assert!((57_000.0..58_100.0).contains(&peak), "reached {peak}");

        // With nothing more coming it stops at the last frame there is.
        let mut dry = Deck::new();
        dry.top_up();
        let had = dry.fed;
        dry.scratch.take();
        dry.scratch.turn(96_000.0, 0.0);

        let mut out = vec![0.0f32; 512];
        for _ in 0..400 {
            dry.scratch
                .render(&mut out, &mut dry.ring, &dry.consumed, true);
        }
        assert_eq!(dry.consumed.load(Ordering::Relaxed), had);
        assert!(dry.head() >= had - 4);
    }

    #[test]
    fn spun_forward_fast_it_keeps_up_with_the_hand() {
        let mut deck = Deck::new();
        deck.play(10_000, true);
        let from = deck.head();
        deck.scratch.take();

        // A quarter second at eight times its speed.
        for step in 1..=15 {
            deck.scratch.turn(f64::from(step) * 6_400.0, 8.0);
            deck.play(800, true);
        }

        // It trails the hand by what the follower takes to catch up, and no more.
        let went = deck.head() - from;
        assert!((76_000..=96_000).contains(&went), "went {went}");
    }

    #[test]
    fn a_hand_faster_than_the_record_leaves_it_nothing_to_make_up() {
        let mut deck = Deck::new();
        deck.play(10_000, true);
        let from = deck.head();
        deck.scratch.take();

        // Ten seconds forward in an instant, and then the hand is still.
        deck.hold_at(480_000.0, 48_000);
        let slipped = deck.head() - from;
        let most = (FASTEST * FOLLOW_SECS * f64::from(RATE)) as u64;
        assert!(slipped > most - 2_000 && slipped <= most, "went {slipped}");

        // Turned back a little from there, it goes back: the hand isn't ten seconds ahead.
        let heard = deck.hold_at(480_000.0 - 4_800.0, 24_000);
        assert!(deck.head() < from + slipped - 4_000);
        assert!(heard.last().unwrap().abs() < 1e-6);
    }

    #[test]
    fn it_goes_no_further_back_than_the_last_seek() {
        let mut deck = Deck::new();
        deck.play(48_000, true);

        let landed = deck.consumed.load(Ordering::Relaxed);
        deck.scratch.drop_back(landed);
        deck.play(4_800, true);

        deck.scratch.take();
        deck.hold_at(-24_000.0, 48_000);
        assert!(
            deck.head() > landed,
            "what played before the seek is out of reach"
        );
        assert!(
            deck.head() < landed + 16,
            "and it gets all the way back to it"
        );
    }

    #[test]
    fn a_wind_brings_what_came_before_the_seek_under_the_same_hand() {
        let mut deck = Deck::new();
        deck.play(100_000, true);
        assert!(!deck.flush(), "a seek is no wind");
        deck.play(96_000, true);

        // Turned back to just short of where the seek landed.
        deck.scratch.take();
        deck.turn_to(0.0, -90_000.0, -4.0);
        assert!((105_000..107_000).contains(&deck.at()), "at {}", deck.at());

        let near = (WIND_NEAR_SECS * f64::from(RATE)) as u64;
        let low = deck.scratch.near_low(near).expect("near the oldest frame");
        assert_eq!(low, 100_001);

        // Ten seconds more of the program, and the head hasn't moved in it.
        deck.wind(low, 480_000);
        deck.hold_at(-90_000.0, 48_000);
        assert!((105_000..107_000).contains(&deck.at()), "at {}", deck.at());
        assert!(
            deck.scratch.near_low(near).is_none(),
            "ten seconds clear now"
        );

        // Turned on back past where the seek landed, it goes there.
        deck.turn_to(-90_000.0, -150_000.0, -4.0);
        assert!((45_000..47_000).contains(&deck.at()), "at {}", deck.at());
    }

    #[test]
    fn the_head_moves_onto_the_wound_audio_without_a_step() {
        let mut deck = Deck::new();
        deck.play(100_000, true);
        deck.flush();
        deck.play(96_000, true);
        deck.scratch.take();

        // Turned back steadily at twice its speed, through a wind and well past the seek.
        let near = (WIND_NEAR_SECS * f64::from(RATE)) as u64;
        let mut heard = Vec::new();
        let mut winds = 0;
        for step in 1..=150 {
            deck.scratch.turn(f64::from(step) * -1_600.0, -2.0);
            heard.extend(deck.play(800, true));

            if let Some(low) = deck.scratch.near_low(near) {
                deck.wind(low, 480_000);
                winds += 1;
            }
        }
        assert_eq!(winds, 1);
        assert!(deck.at() < 0, "well before the seek, at {}", deck.at());

        // Every sample is two frames before the last, the one the head crossed on included.
        let steps = heard[24_000..].windows(2).map(|pair| pair[1] - pair[0]);
        let (least, most) = steps.fold((f32::MAX, f32::MIN), |(least, most), step| {
            (least.min(step), most.max(step))
        });
        assert!(least > -2.3 && most < -1.7, "stepped {least} to {most}");
    }

    #[test]
    fn nothing_winds_past_a_wall_and_a_seek_ends_a_wind() {
        let mut deck = Deck::new();
        deck.play(100_000, true);
        deck.flush();
        deck.play(96_000, true);
        deck.scratch.take();
        deck.turn_to(0.0, -90_000.0, -4.0);

        let near = (WIND_NEAR_SECS * f64::from(RATE)) as u64;
        let low = deck.scratch.near_low(near).unwrap();

        // The track starts here: there's nothing to ask for until the record moves on.
        deck.scratch.wall_at(low);
        assert!(deck.scratch.near_low(near).is_none());

        // A seek while a wind fills is a seek all the same: the head goes to where it landed.
        deck.scratch.ask_wind();
        assert!(deck.flush());
        assert!(!deck.flush(), "the second flush is a seek");

        let landed = deck.fed;
        deck.hold_at(-90_000.0, 4_800);
        assert!(deck.head() >= landed, "at {} of {landed}", deck.head());
    }

    #[test]
    fn it_stops_at_the_oldest_frame_it_kept() {
        let mut deck = Deck::new();
        let keep = u64::from(RATE) * u64::from(KEEP_SECS);
        deck.play(keep as usize + 96_000, true);

        // Spun back at ten times its speed, to well past everything kept, and held there.
        deck.scratch.take();
        let mut turned = 0.0;
        while turned > -(keep as f64) * 1.5 {
            turned -= 8_000.0;
            deck.scratch.turn(turned, -10.0);
            deck.play(800, true);
        }
        let heard = deck.hold_at(turned, 48_000);

        let oldest = deck.consumed.load(Ordering::Relaxed) - keep;
        assert!(deck.head() >= oldest, "no further back than it kept");
        assert!(deck.head() < oldest + 16, "and all the way there");
        assert!(
            heard[heard.len() - 100..].iter().all(|s| *s == 0.0),
            "stopped there, quiet"
        );
    }

    #[test]
    fn paused_it_still_sounds_under_the_hand_and_waits_where_it_was_left() {
        let mut deck = Deck::new();
        deck.play(48_000, true);

        deck.scratch.take();
        let mut heard = Vec::new();
        for step in 1..=40 {
            deck.scratch.turn(-(step as f64 * 256.0), -1.0);
            heard.extend(deck.play(256, false));
        }
        assert!(
            heard[5_000..].iter().any(|s| *s != 0.0),
            "heard while paused"
        );

        deck.scratch.turn(-10_240.0, 0.0);
        deck.scratch.let_go();
        let quiet = deck.play(24_000, false);
        assert!(quiet[12_000..].iter().all(|s| *s == 0.0));

        let left = deck.head();
        assert!(left.abs_diff(48_000 - 10_240) < 2_500, "left at {left}");

        // Playing again picks up from there and runs on into the ring.
        let heard = deck.play(24_000, true);
        let last = *heard.last().unwrap();
        assert!(last > 48_000.0, "back past where the ring waited: {last}");
        assert!(!deck.scratch.engaged());
    }

    #[test]
    fn a_seek_or_a_hand_gone_silent_ends_it() {
        let mut deck = Deck::new();
        deck.play(48_000, true);

        deck.scratch.take();
        deck.scratch.turn(-9_600.0, 0.0);
        deck.play(9_600, true);
        assert!(deck.scratch.behind() > 0);

        deck.scratch.let_go();
        deck.scratch
            .drop_back(deck.consumed.load(Ordering::Relaxed));
        assert_eq!(deck.scratch.behind(), 0);
        assert!(!deck.scratch.engaged());

        // Held, and then no word for over a second: let go for it.
        deck.scratch.take();
        deck.play(72_000, true);
        assert!(!deck.scratch.held());
    }
}
