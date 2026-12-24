//! One frame, from its bytes to its samples.

use crate::channels::unpair;
use crate::checksum::Checksum;
use crate::filter::Int;
use crate::predictor::Predictor;
use crate::range::{Reader, Registers, State};
use crate::{Error, Format};

/// Set in the checksum when flags follow it.
const HAS_FLAGS: u32 = 1 << 31;
/// Of a mono frame, or of one side of a stereo one.
const SILENT: u32 = 1;
const OTHER_SILENT: u32 = 2;
/// Both sides are the same, and only one is stored.
const TWIN: u32 = 4;

/// More than a file can hold: the likeliest symbol, and every value has one, takes 1.74 bits.
const MAX_VALUES_PER_BYTE: usize = 5;

/// How many blocks are checked and widened at once, to stay in the processor's cache.
const STEP: usize = 1024;

/// Decodes a frame, then the next one it's given.
#[derive(Debug)]
pub struct Frame {
    format: Format,
    predictors: Predictors,
    states: Vec<State>,
    /// See `set_interim`.
    interim: bool,

    data: Vec<u8>,
    /// Where the coded values start, and where decoding is.
    start: Registers,
    at: Registers,
    kind: Kind,
    stored: u32,
    checksum: Checksum,
    /// The latest sample of the first channel, which the second is predicted from.
    last: i32,
    blocks: usize,
    done: usize,
    /// How many of the `done` blocks are right for certain.
    sure: usize,
    samples: Vec<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Coded,
    Twin,
    Silent,
}

/// A predictor per channel.
#[derive(Debug)]
enum Predictors {
    Narrow(Vec<Predictor<i32>>),
    /// Of 32-bit samples.
    Wide(Vec<Predictor<i64>>),
}

impl Predictors {
    fn have_parted(&self, bits: u16) -> bool {
        match self {
            Predictors::Narrow(predictors) if bits == 24 => {
                predictors.iter().any(Predictor::is_forked)
            }
            _ => false,
        }
    }
}

impl Frame {
    pub fn new(format: Format) -> Frame {
        let channels = usize::from(format.channels);
        Frame {
            format,
            predictors: match format.bits {
                32 => Predictors::Wide(vec![Predictor::new(format); channels]),
                _ => Predictors::Narrow(vec![Predictor::new(format); channels]),
            },
            states: vec![State::START; channels],
            interim: false,
            data: Vec::new(),
            start: Registers::default(),
            at: Registers::default(),
            kind: Kind::Silent,
            stored: 0,
            checksum: Checksum::START,
            last: 0,
            blocks: 0,
            done: 0,
            sure: 0,
            samples: Vec::new(),
        }
    }

    /// Takes a frame's bytes, as its [`Span`](crate::Span) says to read them. Nothing of the one
    /// before stays, whatever became of it.
    pub fn load(&mut self, data: &[u8], skip: u8, blocks: u32) -> Result<(), Error> {
        self.data.clear();
        self.blocks = blocks as usize;
        self.kind = Kind::Coded;
        self.rewind();

        let mut reader = Reader::new(data, skip);
        self.stored = reader.word()?;
        let mut flags = 0;
        if self.stored & HAS_FLAGS != 0 {
            self.stored &= !HAS_FLAGS;
            flags = reader.word()?;
        }

        let channels = usize::from(self.format.channels);
        let silence = if channels == 1 {
            SILENT
        } else {
            SILENT | OTHER_SILENT
        };
        if channels <= 2 && flags & silence == silence {
            self.kind = Kind::Silent;
            return Ok(());
        }
        if channels == 2 && flags & TWIN != 0 {
            self.kind = Kind::Twin;
        }

        reader.start()?;
        self.start = reader.registers();
        self.at = self.start;
        self.data.extend_from_slice(data);

        // The header can state any length, but not more than the bytes at hand decode to.
        let sides = if self.kind == Kind::Twin { 2 } else { 1 };
        let most = data.len().saturating_mul(MAX_VALUES_PER_BYTE * sides);
        self.samples
            .try_reserve_exact((self.blocks * channels).min(most))
            .map_err(|_| Error::TooLarge)?;
        Ok(())
    }

    fn rewind(&mut self) {
        self.at = self.start;
        self.checksum = Checksum::START;
        self.last = 0;
        self.done = 0;
        self.sure = 0;
        self.samples.clear();
        self.states.fill(State::START);
        match &mut self.predictors {
            Predictors::Narrow(predictors) => predictors.iter_mut().for_each(Predictor::reset),
            Predictors::Wide(predictors) => predictors.iter_mut().for_each(Predictor::reset),
        }
    }

    pub fn blocks(&self) -> usize {
        self.blocks
    }

    /// How many blocks [`samples`](Self::samples) holds. After an error, how many came before it.
    pub fn done(&self) -> usize {
        self.done
    }

    /// Interleaved, sign-extended from the file's bit depth. Floats are their bits. `None` for a
    /// frame that is all silence, which has nothing to decode.
    pub fn samples(&self) -> Option<&[i32]> {
        (self.kind != Kind::Silent).then_some(&self.samples)
    }

    /// Decodes up to `block`. The last one also checks the whole frame. After an error, only a
    /// frame loaded anew decodes.
    pub fn decode_to(&mut self, block: usize) -> Result<(), Error> {
        let block = block.min(self.blocks);
        if self.kind == Kind::Silent {
            (self.done, self.sure) = (block, block);
            return Ok(());
        }
        if block <= self.done {
            return Ok(());
        }

        let mut result = self.advance(block);
        if self.format.bits == 24 && self.done == self.blocks && result.is_err() {
            // Files don't say which way they were computed. Of a damaged frame, neither works.
            self.set_interim(!self.interim);
            self.rewind();
            result = self.advance(block);
            if result.is_err() {
                self.set_interim(!self.interim);
            }
        }
        result
    }

    pub fn is_interim(&self) -> bool {
        self.interim
    }

    /// Whether it takes the checksum to know what the last blocks are. The two ways to compute
    /// 24-bit samples have parted, or the data is over.
    pub fn is_in_doubt(&self) -> bool {
        self.sure < self.done
    }

    /// How many of the blocks that are [`done`](Self::done) are right whatever the checksum says of
    /// that.
    pub fn sure(&self) -> usize {
        self.sure
    }

    /// Versions 5.01 to 8.43 of the encoder computed 24-bit samples a little differently. A frame
    /// finds out by itself, at the cost of decoding twice, so the next one is told. Before `load`.
    pub fn set_interim(&mut self, interim: bool) {
        self.interim = interim;
        if let Predictors::Narrow(predictors) = &mut self.predictors {
            for predictor in predictors {
                predictor.set_interim(interim);
            }
        }
    }

    fn advance(&mut self, block: usize) -> Result<(), Error> {
        let channels = usize::from(self.format.channels);
        let (bits, float) = (self.format.bits, self.format.float);
        let mut coded = Coded {
            reader: Reader::resume(&self.data, self.at),
            states: &mut self.states,
            last: &mut self.last,
            bits,
            version: self.format.version,
            twin: self.kind == Kind::Twin,
        };

        while self.done < block {
            // Shorter towards the end of the data, to stop right there in a file cut short. A value
            // hardly ever takes eight bytes.
            let near = coded.reader.left() / (8 * channels);
            let step = (block - self.done).min(STEP).min(near.max(1));
            let from = self.samples.len();
            self.samples.resize(from + step * channels, 0);
            let samples = &mut self.samples[from..];
            let result = match &mut self.predictors {
                Predictors::Narrow(predictors) => coded.decode(predictors, samples),
                Predictors::Wide(predictors) => coded.decode(predictors, samples),
            };
            let good = result.as_ref().map_or_else(|(good, _)| *good, |_| step);

            let samples = &mut samples[..good * channels];
            self.checksum.add(samples, bits);
            if float {
                samples
                    .iter_mut()
                    .for_each(|sample| *sample = to_float(*sample));
            }
            self.done += good;
            if !self.predictors.have_parted(bits) && !coded.reader.is_past_end() {
                self.sure = self.done;
            }
            if let Err((_, e)) = result {
                self.samples.truncate(from + good * channels);
                return Err(coded.blame(e));
            }
        }
        self.at = coded.reader.registers();

        if self.done == self.blocks {
            if self.checksum.finish() != self.stored {
                return Err(coded.blame(Error::Checksum));
            }
            self.sure = self.done;
        }
        Ok(())
    }
}

struct Coded<'a> {
    reader: Reader<'a>,
    states: &'a mut [State],
    last: &'a mut i32,
    bits: u16,
    version: u16,
    twin: bool,
}

impl Coded<'_> {
    /// Behind the end of the data, whatever goes wrong is because of that.
    fn blame(&self, error: Error) -> Error {
        match self.reader.is_past_end() {
            true => Error::Truncated,
            false => error,
        }
    }

    /// Fills `samples`, or says how many blocks of it are good.
    fn decode<T: Int>(
        &mut self,
        predictors: &mut [Predictor<T>],
        samples: &mut [i32],
    ) -> Result<(), (usize, Error)> {
        let blocks = samples.chunks_exact_mut(predictors.len());
        for (at, block) in blocks.enumerate() {
            self.block(predictors, block).map_err(|e| (at, e))?;
        }
        Ok(())
    }

    #[inline]
    fn block<T: Int>(
        &mut self,
        predictors: &mut [Predictor<T>],
        block: &mut [i32],
    ) -> Result<(), Error> {
        match (predictors, &mut *block) {
            ([first, _], [x, y]) if self.twin => {
                *x = first.undo(self.value(0)?, 0);
                *y = 0;
            }
            // Each side also leans on the other.
            ([first, second], [x, y]) if self.version >= 3950 => {
                let value_y = self.value(1)?;
                let value_x = self.value(0)?;
                *y = second.undo(value_y, *self.last);
                *x = first.undo(value_x, *y);
                *self.last = *x;
            }
            (predictors, block) => {
                let samples = block.iter_mut().zip(predictors).enumerate();
                for (channel, (sample, predictor)) in samples {
                    *sample = predictor.undo(self.value(channel)?, 0);
                }
            }
        }
        unpair(block, self.bits)
    }

    #[inline]
    fn value(&mut self, channel: usize) -> Result<i64, Error> {
        let state = &mut self.states[channel];
        match self.version {
            3990.. => self.reader.value(state),
            _ => self.reader.old_value(state),
        }
    }
}

/// Undoes what the encoder does to floats before anything else.
fn to_float(sample: i32) -> i32 {
    let bits = sample ^ 0x3c00_0000;
    match bits < 0 {
        true => !bits | i32::MIN,
        false => bits,
    }
}
