//! Just enough of an encoder to make files of every version, most of which no program writes any
//! more. It leans on the decoder's own prediction, so it only proves the two agree with each
//! other. The README of rox-playback's fixtures says how its files were checked.

use crate::checksum::Checksum;
use crate::filter::{Filter, Int, filters, undo};
use crate::predictor::Predictor;
use crate::range::{MODEL, OLD_MODEL, State};
use crate::{Format, Level};

const TOP: u32 = 1 << 31;

/// Mirrors `range::Reader`.
struct Writer {
    out: Vec<u8>,
    low: u32,
    range: u32,
    /// Held back until a carry can't reach it, with the 0xff bytes behind it.
    held: u8,
    full: usize,
}

impl Writer {
    fn new() -> Self {
        Writer {
            out: Vec::new(),
            low: 0,
            range: TOP,
            held: 0,
            full: 0,
        }
    }

    fn release(&mut self, carry: bool) {
        self.out.push(self.held + u8::from(carry));
        let full = if carry { 0 } else { 0xff };
        self.out.resize(self.out.len() + self.full, full);
        self.full = 0;
    }

    fn normalize(&mut self) {
        while self.range <= TOP >> 8 {
            let carry = self.low & TOP != 0;
            if carry || self.low < 0xff << 23 {
                self.release(carry);
                self.held = (self.low >> 23) as u8;
            } else {
                self.full += 1;
            }
            self.low = (self.low << 8) & (TOP - 1);
            self.range <<= 8;
        }
    }

    /// `value` out of `count`, all equally likely.
    fn uniform(&mut self, value: u32, count: u32) {
        self.normalize();
        self.range /= count;
        self.low += self.range * value;
    }

    fn symbol(&mut self, symbol: u32, starts: &[u32; 65]) {
        self.normalize();
        let unit = self.range >> 16;
        let (start, end) = (starts[symbol as usize], starts[symbol as usize + 1]);
        self.low += unit * start;
        self.range = unit * (end - start);
    }

    fn finish(mut self) -> Vec<u8> {
        self.normalize();
        let last = (self.low >> 23) + 1;
        self.release(last > 0xff);
        self.out.extend([last as u8, 0, 0, 0]);
        self.out
    }

    fn value(&mut self, value: i64, state: &mut State) {
        let value = if value > 0 { value * 2 - 1 } else { -value * 2 };
        let mut pivot = (state.sum / 32).max(1);
        let mut overflow = value / i64::from(pivot);
        if overflow > i64::from(u32::MAX) {
            self.symbol(63, &MODEL.starts);
            self.uniform(0, 1 << 16);
            self.uniform(1, 1 << 16);
            pivot = 32_768;
            overflow = value / 32_768;
        }

        let base = (value % i64::from(pivot)) as u32;
        let overflow = overflow as u32;
        self.symbol(overflow.min(63), &MODEL.starts);
        if overflow >= 63 {
            self.uniform(overflow >> 16, 1 << 16);
            self.uniform(overflow & 0xffff, 1 << 16);
        }
        if pivot < 1 << 16 {
            self.uniform(base, pivot);
        } else {
            let shift = pivot.ilog2() - 15;
            self.uniform(base >> shift, (pivot >> shift) + 1);
            self.uniform(base & ((1 << shift) - 1), 1 << shift);
        }
        state.update(value);
    }

    fn old_value(&mut self, value: i64, state: &mut State) {
        let value = if value > 0 { value * 2 - 1 } else { -value * 2 };
        let mut bits = state.bits.saturating_sub(1);
        if value >> bits < 63 {
            self.symbol((value >> bits) as u32, &OLD_MODEL.starts);
        } else {
            bits = (value as u64).ilog2() + 1;
            self.symbol(63, &OLD_MODEL.starts);
            self.uniform(bits, 1 << 5);
        }
        let base = value as u32 & ((1u64 << bits) - 1) as u32;
        if bits <= 16 {
            self.uniform(base, 1 << bits);
        } else {
            self.uniform(base & 0xffff, 1 << 16);
            self.uniform(base >> 16, 1 << (bits - 16));
        }
        state.update(value);
        state.update_bits();
    }
}

/// The value that comes out as `sample`: every step of the decoder adds to it, and none of what
/// they add depends on it.
fn residual<T: Int>(channel: &mut Channel<T>, sample: i32, other: i32) -> i64 {
    let decode = |channel: &mut Channel<T>, value| {
        let mut value = [T::new(value)];
        undo(&mut channel.0, &mut value);
        channel.1.undo(value[0], other)
    };
    let added = decode(&mut channel.clone(), 0);
    let value = sample.wrapping_sub(added).into();
    assert_eq!(decode(channel, value), sample);
    value
}

type Channel<T> = (Vec<Filter<T>>, Predictor<T>);

/// One frame, interleaved.
pub fn frame(format: Format, samples: &[i32], interim: bool) -> Vec<u8> {
    match format.bits {
        32 => frame_as::<i64>(format, samples, interim),
        _ => frame_as::<i32>(format, samples, interim),
    }
}

fn frame_as<T: Int>(format: Format, samples: &[i32], interim: bool) -> Vec<u8> {
    let channels = usize::from(format.channels);
    let mut channel = (filters::<T>(format), Predictor::new(format));
    (channel.0.iter_mut()).for_each(|filter| filter.interim = interim);
    channel.1.set_interim(interim);
    let mut coded = vec![channel; channels];
    let mut states = vec![State::START; channels];
    let mut writer = Writer::new();
    let mut put = |channel: usize, value: i64| match format.version {
        3990 => writer.value(value, &mut states[channel]),
        _ => writer.old_value(value, &mut states[channel]),
    };

    let mut last = 0;
    for block in samples.chunks_exact(channels) {
        if let [first, second] = *block {
            let y = second.wrapping_sub(first);
            let x = first.wrapping_add(y / 2);
            if format.version >= 3950 {
                put(1, residual(&mut coded[1], y, last));
                put(0, residual(&mut coded[0], x, y));
                last = x;
            } else {
                put(0, residual(&mut coded[0], x, 0));
                put(1, residual(&mut coded[1], y, 0));
            }
            continue;
        }
        assert!(channels == 1, "the other layouts have files of their own");
        put(0, residual(&mut coded[0], block[0], 0));
    }

    let mut checksum = Checksum::START;
    checksum.add(samples, format.bits);
    let mut out = checksum.finish().to_be_bytes().to_vec();
    out.extend(writer.finish());
    out
}

/// A whole file. Of the two layouts of the header, the version says which.
pub fn file(format: Format, samples: &[i32], interim: bool) -> Vec<u8> {
    let channels = usize::from(format.channels);
    let per_frame: usize = match (format.version, format.level) {
        (..3950, _) => 73_728,
        (..3980, _) | (_, Level::ExtraHigh) => 294_912,
        (_, Level::Insane) => 1_179_648,
        _ => 73_728,
    };
    let frames: Vec<&[i32]> = samples.chunks(per_frame * channels).collect();
    let last = frames.last().map_or(0, |frame| frame.len() / channels);

    let mut audio = Vec::new();
    let mut table = Vec::new();
    for samples in &frames {
        table.push(audio.len() as u32);
        audio.extend(frame(format, samples, interim));
    }
    let len = audio.len().next_multiple_of(4);
    audio.resize(len, 0);
    for word in audio.as_chunks_mut::<4>().0 {
        word.reverse();
    }

    let short = |out: &mut Vec<u8>, value: u16| out.extend(value.to_le_bytes());
    let long = |out: &mut Vec<u8>, value: usize| out.extend((value as u32).to_le_bytes());
    let mut out = b"MAC ".to_vec();
    short(&mut out, format.version);
    if format.version >= 3980 {
        short(&mut out, 0);
        for len in [52, 24, table.len() * 4, 0, audio.len(), 0, 0] {
            long(&mut out, len);
        }
        out.extend([0; 16]);
        short(&mut out, format.level.number());
        short(&mut out, 1 << 5);
        for len in [per_frame, last, frames.len()] {
            long(&mut out, len);
        }
        short(&mut out, format.bits);
        short(&mut out, format.channels);
        long(&mut out, format.sample_rate as usize);
    } else {
        short(&mut out, format.level.number());
        let depth = match format.bits {
            8 => 1 << 0,
            24 => 1 << 3,
            _ => 0,
        };
        // As the encoders of the time did, with a peak level, the number of seek elements and the
        // header of the WAV file.
        short(&mut out, depth | 1 << 1 | 1 << 2 | 1 << 4);
        short(&mut out, format.channels);
        long(&mut out, format.sample_rate as usize);
        for value in [44, 0, frames.len(), last, 0, table.len()] {
            long(&mut out, value);
        }
        let block = channels * usize::from(format.bits / 8);
        let size = samples.len() / channels * block;
        out.extend(b"RIFF");
        long(&mut out, size + 36);
        out.extend(b"WAVEfmt ");
        long(&mut out, 16);
        short(&mut out, 1);
        short(&mut out, format.channels);
        long(&mut out, format.sample_rate as usize);
        long(&mut out, format.sample_rate as usize * block);
        short(&mut out, block as u16);
        short(&mut out, format.bits);
        out.extend(b"data");
        long(&mut out, size);
    }
    let start = out.len() + table.len() * 4;
    for offset in table {
        long(&mut out, start + offset as usize);
    }
    out.extend(audio);
    out
}
