//! The entropy coding of a frame: a range coder whose parameters follow each channel's average.
//!
//! A value is coded as an overflow and a base, the quotient and the remainder of its division by
//! a pivot near that average.

use crate::Error;

/// The range is kept above this by reading more bytes.
const BOTTOM: u32 = 1 << 23;
/// How far behind the data a reader goes on, with zeros. A file can end where a decoder still reads
/// ahead, which doesn't change what it decodes.
const PAST_END: usize = 8;
/// How many bits of the first byte are in the initial range.
const EXTRA_BITS: u32 = 7;
/// The symbol that says the overflow doesn't fit one.
const ESCAPE: u32 = 63;
/// An escaped overflow that says the real one follows, over `SIGNAL_PIVOT`. As an overflow, 1 is
/// never escaped.
const SIGNAL: u32 = 1;
const SIGNAL_PIVOT: u32 = 32_768;

/// How the 65,536 parts of the range fall to the 64 overflow symbols.
pub struct Model {
    /// The first part of each symbol. Those past the table hold a single one.
    pub starts: [u32; 65],
    symbols: [u8; 65_536],
}

impl Model {
    const fn new<const N: usize>(head: [u32; N]) -> Model {
        let mut starts = [0; 65];
        let mut symbol = 0;
        while symbol < starts.len() {
            starts[symbol] = match symbol < N {
                true => head[symbol],
                false => 65_536 - 64 + symbol as u32,
            };
            symbol += 1;
        }

        let mut symbols = [0; 65_536];
        let mut symbol = 0;
        let mut part = 0;
        while part < symbols.len() {
            if part as u32 >= starts[symbol + 1] {
                symbol += 1;
            }
            symbols[part] = symbol as u8;
            part += 1;
        }
        Model { starts, symbols }
    }
}

/// Since 3.99.
pub static MODEL: Model = Model::new([
    0, 19578, 36160, 48417, 56323, 60899, 63265, 64435, 64971, 65232, 65351, 65416, 65447, 65466,
    65476, 65482, 65485, 65488,
]);
pub static OLD_MODEL: Model = Model::new([
    0, 14824, 28224, 39348, 47855, 53994, 58171, 60926, 62682, 63786, 64463, 64878, 65126, 65276,
    65365, 65419, 65450, 65469, 65480, 65487, 65491,
]);

/// What a channel's values have been like.
#[derive(Clone, Copy, Debug)]
pub struct State {
    /// A decaying sum of their magnitudes, 32 times the average.
    pub sum: u32,
    /// The same in bits, only used before 3.99.
    pub bits: u32,
}

impl State {
    pub const START: State = State {
        sum: 1 << 14,
        bits: 10,
    };

    pub fn update(&mut self, value: i64) {
        self.sum = self
            .sum
            .wrapping_add(((value + 1) / 2) as u32)
            .wrapping_sub(self.sum.wrapping_add(16) >> 5);
    }

    pub fn update_bits(&mut self) {
        let floor = |bits: u32| if bits == 0 { 0 } else { 16 << bits };
        if self.sum < floor(self.bits) {
            self.bits -= 1;
        } else if self.bits < 27 && self.sum >= floor(self.bits + 1) {
            self.bits += 1;
        }
    }
}

/// Where a reader is, so it can stop and go on later.
#[derive(Clone, Copy, Debug, Default)]
pub struct Registers {
    /// In bytes, in the order of the bits.
    position: usize,
    low: u32,
    range: u32,
    /// The last byte read. Its lowest bit isn't in `low` yet.
    last: u32,
}

/// Reads a frame. On any data `low < range` and `1 << 7 <= range <= 1 << 31` hold between calls,
/// as no step divides a range above `BOTTOM` by more than `1 << 16`. So nothing divides by zero,
/// and `normalize` reads at most three bytes.
pub struct Reader<'a> {
    /// Little-endian 32-bit words, whose bits are read from the highest.
    data: &'a [u8],
    at: Registers,
}

impl<'a> Reader<'a> {
    /// `skip` is how many bytes of the first word belong to the frame before.
    pub fn new(data: &'a [u8], skip: u8) -> Self {
        let at = Registers {
            position: skip.into(),
            ..Registers::default()
        };
        Reader { data, at }
    }

    pub fn resume(data: &'a [u8], at: Registers) -> Self {
        Reader { data, at }
    }

    pub fn registers(&self) -> Registers {
        self.at
    }

    /// Whether it read zeros behind the data, so what it decodes can be wrong.
    pub fn is_past_end(&self) -> bool {
        self.at.position > self.end()
    }

    /// How many bytes are left.
    pub fn left(&self) -> usize {
        self.end().saturating_sub(self.at.position)
    }

    /// A word that isn't all there is no use, since its bytes come last first.
    fn end(&self) -> usize {
        self.data.len() / 4 * 4
    }

    /// 32 plain bits, in front of the coded values.
    pub fn word(&mut self) -> Result<u32, Error> {
        let mut value = 0;
        for _ in 0..4 {
            value = value << 8 | self.byte()?;
        }
        Ok(value)
    }

    /// Starts the coded values.
    pub fn start(&mut self) -> Result<(), Error> {
        // The encoder's first byte is always a dummy.
        self.byte()?;
        self.at.last = self.byte()?;
        self.at.low = self.at.last >> (8 - EXTRA_BITS);
        self.at.range = 1 << EXTRA_BITS;
        Ok(())
    }

    /// The next value of the channel `state` belongs to.
    #[inline]
    pub fn value(&mut self, state: &mut State) -> Result<i64, Error> {
        let mut pivot = (state.sum / 32).max(1);
        let overflow = loop {
            let symbol = self.symbol(&MODEL)?;
            if symbol != ESCAPE {
                break symbol;
            }
            // In damaged data the halves can be above 16 bits, and the SDK drops the excess of the
            // high one and merges that of the low one.
            let high = self.bits(16)?;
            let overflow = high << 16 | self.bits(16)?;
            if overflow != SIGNAL {
                break overflow;
            }
            // Damaged data can repeat the signal, but each one takes six bytes.
            pivot = SIGNAL_PIVOT;
        };

        let base = if pivot < 1 << 16 {
            self.uniform(pivot)?
        } else {
            let shift = pivot.ilog2() - 15;
            let high = self.uniform((pivot >> shift) + 1)?;
            (high << shift).wrapping_add(self.uniform(1 << shift)?)
        };

        let value = i64::from(base) + i64::from(overflow) * i64::from(pivot);
        state.update(value);
        Ok(unfold(value))
    }

    /// The same before 3.99, where the pivot is a power of two.
    pub fn old_value(&mut self, state: &mut State) -> Result<i64, Error> {
        let mut overflow = self.symbol(&OLD_MODEL)?;
        let mut bits = state.bits.saturating_sub(1);
        if overflow == ESCAPE {
            bits = self.bits(5)?.min(31);
            overflow = 0;
        }

        let mut value = i64::from(self.bits(bits.min(16))?);
        if bits > 16 {
            value |= i64::from(self.bits(bits - 16)?) << 16;
        }
        value += i64::from(overflow) << bits;

        state.update(value);
        state.update_bits();
        Ok(unfold(value))
    }

    #[inline]
    fn symbol(&mut self, model: &Model) -> Result<u32, Error> {
        self.normalize()?;
        let unit = self.at.range >> 16;
        // The division leaves parts past the last one, which only damaged data reaches.
        let part = u16::try_from(self.at.low / unit).map_err(|_| Error::Frame)?;
        let symbol = model.symbols[usize::from(part)];
        let start = model.starts[usize::from(symbol)];
        let end = model.starts[usize::from(symbol) + 1];
        self.at.low -= unit * start;
        self.at.range = unit * (end - start);
        Ok(symbol.into())
    }

    /// A number below `count`, at most `1 << 16`, all equally likely. Damaged data can go slightly
    /// above.
    #[inline]
    fn uniform(&mut self, count: u32) -> Result<u32, Error> {
        self.normalize()?;
        self.at.range /= count;
        let value = self.at.low / self.at.range;
        self.at.low -= value * self.at.range;
        Ok(value)
    }

    #[inline]
    fn bits(&mut self, count: u32) -> Result<u32, Error> {
        self.uniform(1 << count)
    }

    #[inline]
    fn normalize(&mut self) -> Result<(), Error> {
        while self.at.range <= BOTTOM {
            let byte = match self.byte() {
                Err(_) if self.at.position < self.end() + PAST_END => {
                    self.at.position += 1;
                    0
                }
                byte => byte?,
            };
            self.at.low = self.at.low << 8 | (self.at.last << 7 | byte >> 1) & 0xff;
            self.at.last = byte;
            self.at.range <<= 8;
        }
        Ok(())
    }

    #[inline]
    fn byte(&mut self) -> Result<u32, Error> {
        let byte = *self
            .data
            .get(self.at.position ^ 3)
            .ok_or(Error::Truncated)?;
        self.at.position += 1;
        Ok(byte.into())
    }
}

#[inline]
fn unfold(value: i64) -> i64 {
    match value & 1 {
        1 => (value >> 1) + 1,
        _ => -(value >> 1),
    }
}
