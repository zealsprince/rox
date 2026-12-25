//! One frame, from its bytes to its samples.

use std::collections::VecDeque;
use std::io;
use std::num::NonZero;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, Scope};

use crate::channels::unpair;
use crate::checksum::Checksum;
use crate::filter::{Filter, Int, filters, undo};
use crate::predictor::Predictor;
use crate::range::{Reader, Registers, State};
use crate::{Error, Format, Level};

/// Set in the checksum when flags follow it.
const HAS_FLAGS: u32 = 1 << 31;
/// Of a mono frame, or of one side of a stereo one.
const SILENT: u32 = 1;
const OTHER_SILENT: u32 = 2;
/// Both sides are the same, and only one is stored.
const TWIN: u32 = 4;

/// More than a file can hold: the likeliest symbol, and every value has one, takes 1.74 bits.
const MAX_VALUES_PER_BYTE: usize = 5;

/// How many blocks go through the three steps at once, to stay in the processor's cache.
const STEP: usize = 1024;
/// The same where each channel is filtered on a thread, which has to be worth waking it up.
const LONG_STEP: usize = 8192;
/// How many of those are read before the first is waited for.
const AHEAD: usize = 3;
/// How many blocks to decode at once are worth starting threads for.
const LONG: usize = 4 * LONG_STEP;

/// Decodes a frame, then the next one it's given.
#[derive(Debug)]
pub struct Frame {
    format: Format,
    channels: Channels,
    states: Vec<State>,
    /// See `set_interim`.
    interim: bool,

    data: Vec<u8>,
    skip: u8,
    /// Whether decoding can go on, or start over, with `data`.
    intact: bool,
    /// Where the coded values start, and where decoding is.
    start: Registers,
    at: Registers,
    kind: Kind,
    stored: u32,
    blocks: usize,
    out: Output,
}

/// What has come out of a frame.
#[derive(Debug)]
struct Output {
    checksum: Checksum,
    /// The latest sample of the first channel, which the second is predicted from.
    last: i32,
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

#[derive(Debug)]
enum Channels {
    Narrow(Vec<Channel<i32>>),
    /// Of 32-bit samples.
    Wide(Vec<Channel<i64>>),
}

#[derive(Clone, Debug)]
struct Channel<T: Int> {
    filters: Vec<Filter<T>>,
    predictor: Predictor<T>,
}

impl<T: Int> Channel<T> {
    fn new(format: Format) -> Self {
        Channel {
            filters: filters(format),
            predictor: Predictor::new(format),
        }
    }

    fn reset(&mut self) {
        self.filters.iter_mut().for_each(Filter::reset);
        self.predictor.reset();
    }
}

impl Frame {
    pub fn new(format: Format) -> Frame {
        let channels = usize::from(format.channels);
        Frame {
            format,
            channels: match format.bits {
                32 => Channels::Wide(vec![Channel::new(format); channels]),
                _ => Channels::Narrow(vec![Channel::new(format); channels]),
            },
            states: vec![State::START; channels],
            interim: false,
            data: Vec::new(),
            skip: 0,
            intact: false,
            start: Registers::default(),
            at: Registers::default(),
            kind: Kind::Silent,
            stored: 0,
            blocks: 0,
            out: Output {
                checksum: Checksum::START,
                last: 0,
                done: 0,
                sure: 0,
                samples: Vec::new(),
            },
        }
    }

    /// Takes a frame's bytes, as its [`Span`](crate::Span) says to read them. Nothing of the one
    /// before stays, whatever became of it. If it's the same one, what is decoded of it does.
    pub fn load(&mut self, data: &[u8], skip: u8, blocks: u32) -> Result<(), Error> {
        let blocks = blocks as usize;
        if self.intact && (self.blocks, self.skip) == (blocks, skip) && self.data == data {
            return Ok(());
        }
        self.intact = false;
        self.data.clear();
        self.blocks = blocks;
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
        self.skip = skip;

        // The header can state any length, but not more than the bytes at hand decode to.
        let sides = if self.kind == Kind::Twin { 2 } else { 1 };
        let most = data.len().saturating_mul(MAX_VALUES_PER_BYTE * sides);
        (self.out.samples)
            .try_reserve_exact((self.blocks * channels).min(most))
            .map_err(|_| Error::TooLarge)?;
        self.intact = true;
        Ok(())
    }

    fn rewind(&mut self) {
        self.at = self.start;
        self.out.checksum = Checksum::START;
        self.out.last = 0;
        self.out.done = 0;
        self.out.sure = 0;
        self.out.samples.clear();
        self.states.fill(State::START);
        match &mut self.channels {
            Channels::Narrow(channels) => channels.iter_mut().for_each(Channel::reset),
            Channels::Wide(channels) => channels.iter_mut().for_each(Channel::reset),
        }
    }

    pub fn blocks(&self) -> usize {
        self.blocks
    }

    /// How many blocks [`samples`](Self::samples) holds. After an error, how many came before it.
    pub fn done(&self) -> usize {
        self.out.done
    }

    /// Interleaved, sign-extended from the file's bit depth. Floats are their bits. `None` for a
    /// frame that is all silence, which has nothing to decode.
    pub fn samples(&self) -> Option<&[i32]> {
        (self.kind != Kind::Silent).then_some(&self.out.samples)
    }

    /// Decodes up to `block`. The last one also checks the whole frame. After an error, only a
    /// frame loaded anew decodes. A long way to go at the two slowest levels takes a thread per
    /// channel for as long as it lasts.
    pub fn decode_to(&mut self, block: usize) -> Result<(), Error> {
        let block = block.min(self.blocks);
        if self.kind == Kind::Silent {
            (self.out.done, self.out.sure) = (block, block);
            return Ok(());
        }
        if block <= self.out.done {
            return Ok(());
        }

        let mut result = self.advance(block);
        if self.format.bits == 24 && self.out.done == self.blocks && result.is_err() {
            // Files don't say which way they were computed. Of a damaged frame, neither works.
            self.compute(!self.interim);
            self.rewind();
            result = self.advance(block);
            if result.is_err() {
                self.compute(!self.interim);
            }
        }
        self.intact = result.is_ok();
        result
    }

    pub fn is_interim(&self) -> bool {
        self.interim
    }

    /// Whether it takes the checksum to know what the last blocks are. The two ways to compute
    /// 24-bit samples have parted, or the data is over.
    pub fn is_in_doubt(&self) -> bool {
        self.out.sure < self.out.done
    }

    /// How many of the blocks that are [`done`](Self::done) are right whatever the checksum says of
    /// that.
    pub fn sure(&self) -> usize {
        self.out.sure
    }

    /// Versions 5.01 to 8.43 of the encoder computed 24-bit samples a little differently. A frame
    /// finds out by itself, at the cost of decoding twice, so the next one is told. Before `load`.
    pub fn set_interim(&mut self, interim: bool) {
        if self.interim != interim {
            self.compute(interim);
            self.intact = false;
        }
    }

    fn compute(&mut self, interim: bool) {
        self.interim = interim;
        if let Channels::Narrow(channels) = &mut self.channels {
            for channel in channels {
                for filter in &mut channel.filters {
                    filter.interim = interim;
                }
                channel.predictor.set_interim(interim);
            }
        }
    }

    fn advance(&mut self, block: usize) -> Result<(), Error> {
        let mut decoding = Decoding {
            reader: Reader::resume(&self.data, self.at),
            states: &mut self.states,
            format: self.format,
            twin: self.kind == Kind::Twin,
            out: &mut self.out,
        };
        match &mut self.channels {
            Channels::Narrow(channels) => decoding.run(channels, block)?,
            Channels::Wide(channels) => decoding.run(channels, block)?,
        }
        self.at = decoding.reader.registers();
        let is_past_end = decoding.reader.is_past_end();

        if self.out.done == self.blocks {
            if self.out.checksum.finish() != self.stored {
                return Err(match is_past_end {
                    true => Error::Truncated,
                    false => Error::Checksum,
                });
            }
            self.out.sure = self.out.done;
        }
        Ok(())
    }
}

/// Some blocks of a frame on their way through the three steps: `Decoding::read`, `filter::undo`
/// and `Decoding::finish`.
#[derive(Default)]
struct Chunk<T> {
    /// Of each channel that is stored.
    values: Vec<Vec<T>>,
    blocks: usize,
    /// Why there are no more blocks in it.
    error: Option<Error>,
    is_past_end: bool,
}

struct Decoding<'a> {
    reader: Reader<'a>,
    states: &'a mut [State],
    format: Format,
    twin: bool,
    out: &'a mut Output,
}

impl Decoding<'_> {
    fn run<T: Int>(&mut self, channels: &mut [Channel<T>], block: usize) -> Result<(), Error> {
        if block - self.out.done >= LONG && self.format.level >= Level::ExtraHigh {
            self.run_on_threads(channels, block)?;
        }

        let mut chunk = Chunk::default();
        while self.out.done < block {
            let blocks = (block - self.out.done).min(STEP).min(self.left().max(1));
            self.read(&mut chunk, blocks);
            let mut have_parted = false;
            for (channel, values) in channels.iter_mut().zip(&mut chunk.values) {
                have_parted |= undo(&mut channel.filters, values);
            }
            let predictors = channels.iter_mut().map(|channel| &mut channel.predictor);
            self.finish(&mut predictors.collect::<Vec<_>>(), &mut chunk, have_parted)?;
        }
        Ok(())
    }

    /// The same, up to near the end of the data. Filtering takes most of the time, and a channel's
    /// filters need nothing of the others. With one core, or where the system refuses a thread,
    /// this does nothing.
    fn run_on_threads<T: Int>(
        &mut self,
        channels: &mut [Channel<T>],
        block: usize,
    ) -> Result<(), Error> {
        if thread::available_parallelism().map_or(1, NonZero::get) == 1 {
            return Ok(());
        }
        let stored = self.stored();
        let (mut filters, mut predictors): (Vec<_>, Vec<_>) = channels
            .iter_mut()
            .map(|channel| (&mut channel.filters, &mut channel.predictor))
            .unzip();
        filters.truncate(stored);

        thread::scope(|scope| {
            let lanes = filters.into_iter().map(|filters| lane(scope, filters));
            let Ok(lanes) = lanes.collect::<io::Result<Vec<_>>>() else {
                return Ok(());
            };

            let mut read = self.out.done;
            let mut coming = VecDeque::new();
            loop {
                while coming.len() < AHEAD && read < block && self.left() >= STEP {
                    let mut chunk = Chunk::default();
                    self.read(&mut chunk, (block - read).min(LONG_STEP).min(self.left()));
                    read = match chunk.error {
                        Some(_) => block,
                        None => read + chunk.blocks,
                    };
                    for (values, (to_filter, _)) in chunk.values.drain(..).zip(&lanes) {
                        let _ = to_filter.send(values);
                    }
                    coming.push_back(chunk);
                }
                let Some(mut chunk) = coming.pop_front() else {
                    return Ok(());
                };
                let mut have_parted = false;
                for (_, filtered) in &lanes {
                    // Only fails if a thread has panicked, and then the scope does too.
                    let Ok((values, is_forked)) = filtered.recv() else {
                        return Ok(());
                    };
                    chunk.values.push(values);
                    have_parted |= is_forked;
                }
                self.finish(&mut predictors, &mut chunk, have_parted)?;
            }
        })
    }

    /// How many channels are stored.
    fn stored(&self) -> usize {
        match self.twin {
            true => 1,
            false => self.format.channels.into(),
        }
    }

    /// How many blocks the rest of the data has at least: a value hardly ever takes eight bytes.
    /// Steps get shorter towards the end of it, to stop right there in a file cut short.
    fn left(&self) -> usize {
        self.reader.left() / (8 * usize::from(self.format.channels))
    }

    /// Fills `chunk` with that many blocks, or as many as come before an error.
    fn read<T: Int>(&mut self, chunk: &mut Chunk<T>, blocks: usize) {
        chunk.values.resize_with(self.stored(), Vec::new);
        for values in &mut chunk.values {
            values.clear();
            values.resize(blocks, T::default());
        }

        let result = (0..blocks).try_for_each(|at| {
            let block = match &mut chunk.values[..] {
                // Each side also leans on the other.
                [x, y] if self.format.version >= 3950 => (self.value(1)).and_then(|value| {
                    y[at] = T::new(value);
                    x[at] = T::new(self.value(0)?);
                    Ok(())
                }),
                values => values
                    .iter_mut()
                    .enumerate()
                    .try_for_each(|(channel, values)| {
                        values[at] = T::new(self.value(channel)?);
                        Ok(())
                    }),
            };
            block.map_err(|e| (at, e))
        });
        (chunk.blocks, chunk.error) = match result {
            Ok(()) => (blocks, None),
            Err((good, e)) => (good, Some(e)),
        };
        for values in &mut chunk.values {
            values.truncate(chunk.blocks);
        }
        chunk.is_past_end = self.reader.is_past_end();
    }

    #[inline]
    fn value(&mut self, channel: usize) -> Result<i64, Error> {
        let state = &mut self.states[channel];
        match self.format.version {
            3990.. => self.reader.value(state),
            _ => self.reader.old_value(state),
        }
    }

    /// From filtered values to samples, which each lean on the other channel's.
    fn finish<T: Int>(
        &mut self,
        predictors: &mut [&mut Predictor<T>],
        chunk: &mut Chunk<T>,
        have_parted: bool,
    ) -> Result<(), Error> {
        let Format { bits, float, .. } = self.format;
        let channels = predictors.len();
        let from = self.out.samples.len();
        self.out.samples.resize(from + chunk.blocks * channels, 0);

        let result = self.predict(predictors, &chunk.values, from);
        let (good, error) = match result {
            Ok(()) => (chunk.blocks, chunk.error.take()),
            Err((good, e)) => (good, Some(e)),
        };
        self.out.samples.truncate(from + good * channels);
        let samples = &mut self.out.samples[from..];
        self.out.checksum.add(samples, bits);
        if float {
            samples
                .iter_mut()
                .for_each(|sample| *sample = to_float(*sample));
        }

        self.out.done += good;
        let have_parted =
            bits == 24 && (have_parted || predictors.iter().any(|predictor| predictor.is_forked()));
        if !have_parted && !chunk.is_past_end {
            self.out.sure = self.out.done;
        }
        match error {
            // Behind the end of the data, whatever goes wrong is because of that.
            Some(_) if chunk.is_past_end => Err(Error::Truncated),
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Fills the samples behind `from`, or says how many blocks of them are good.
    fn predict<T: Int>(
        &mut self,
        predictors: &mut [&mut Predictor<T>],
        values: &[Vec<T>],
        from: usize,
    ) -> Result<(), (usize, Error)> {
        let bits = self.format.bits;
        let blocks = self.out.samples[from..].chunks_exact_mut(predictors.len());
        for (at, block) in blocks.enumerate() {
            match (&mut *predictors, values, &mut *block) {
                ([first, _], [x_values], [x, y]) => {
                    *x = first.undo(x_values[at], 0);
                    *y = 0;
                }
                // Each side also leans on the other.
                ([first, second], [x_values, y_values], [x, y]) if self.format.version >= 3950 => {
                    *y = second.undo(y_values[at], self.out.last);
                    *x = first.undo(x_values[at], *y);
                    self.out.last = *x;
                }
                (predictors, values, block) => {
                    let channels = predictors.iter_mut().zip(values);
                    for (sample, (predictor, values)) in block.iter_mut().zip(channels) {
                        *sample = predictor.undo(values[at], 0);
                    }
                }
            }
            unpair(block, bits).map_err(|e| (at, e))?;
        }
        Ok(())
    }
}

/// Takes a channel's values to a thread, and brings them back filtered with what `undo` says.
type Lane<T> = (Sender<Vec<T>>, Receiver<(Vec<T>, bool)>);

fn lane<'scope, T: Int>(
    scope: &'scope Scope<'scope, '_>,
    filters: &'scope mut [Filter<T>],
) -> io::Result<Lane<T>> {
    let (to_filter, inbox) = mpsc::channel::<Vec<T>>();
    let (outbox, filtered) = mpsc::channel();
    thread::Builder::new().spawn_scoped(scope, move || {
        for mut values in inbox {
            let is_forked = undo(filters, &mut values);
            // Behind an error nobody waits for them.
            let _ = outbox.send((values, is_forked));
        }
    })?;
    Ok((to_filter, filtered))
}

/// Undoes what the encoder does to floats before anything else.
fn to_float(sample: i32) -> i32 {
    let bits = sample ^ 0x3c00_0000;
    match bits < 0 {
        true => !bits | i32::MIN,
        false => bits,
    }
}
