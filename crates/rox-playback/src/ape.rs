//! Monkey's Audio for symphonia, which has neither a reader nor a decoder for it. `rox-ape`
//! decodes the frames; this finds them, seeks, and fills symphonia's buffers.
//!
//! A frame lasts from 1.7 to 27 seconds and only shows it's intact once all of it is decoded,
//! which can take a few tenths of a second. So a packet is a short slice of a frame, the decoder
//! finishes a frame before playing any of it, and it gets on with the next one a slice at a time.
//! Only the longest frames can't wait where there was no time to prepare them: see
//! `ApeDecoder::eager`.
//!
//! A seek decodes a frame up to where it lands, so the decoder keeps the frames it has across one.

use std::io::{Read, Seek, SeekFrom};

use rox_ape::{Format, Frame, Info, Level, Span};
use symphonia::core::audio::sample::SampleFormat;
use symphonia::core::audio::{
    AsGenericAudioBufferRef, AudioBuffer, AudioSpec, GenericAudioBufferRef,
};
use symphonia::core::codecs::audio::well_known::CODEC_ID_MONKEYS_AUDIO;
use symphonia::core::codecs::audio::{
    AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
};
use symphonia::core::codecs::registry::{RegisterableAudioDecoder, SupportedAudioCodec};
use symphonia::core::codecs::{CodecInfo, CodecParameters};
use symphonia::core::common::FourCc;
use symphonia::core::errors::{
    Error, Result, SeekErrorKind, decode_error, seek_error, unsupported_error,
};
use symphonia::core::formats::probe::{ProbeFormatData, ProbeableFormat, Score, Scoreable};
use symphonia::core::formats::{
    FormatId, FormatInfo, FormatOptions, FormatReader, MediaInfo, SeekMode, SeekTo, SeekedTo,
    Track, TrackFlags,
};
use symphonia::core::io::{MediaSource, MediaSourceStream, ReadBytes, ScopedStream, SeekBuffered};
use symphonia::core::meta::{Metadata, MetadataLog};
use symphonia::core::packet::{Packet, PacketRef};
use symphonia::core::units::{Duration, TimeBase, Timestamp};
use symphonia::core::{support_audio_codec, support_format};

use crate::wavpack::{fill, layout};

/// How many blocks a packet plays. Every frame is a whole number of these but a file's last.
const SLICE: u32 = 4096;
/// The next frame is read, then decoded, this many times faster than the current one plays.
const PACE: u32 = 4;

const APE_FORMAT_INFO: FormatInfo = FormatInfo {
    // Symphonia has a codec ID for it but no format ID.
    format: FormatId::new(FourCc::new(*b"APE ")),
    short_name: "ape",
    long_name: "Monkey's Audio",
};

/// What a packet starts with: which blocks of which frame it plays. The bytes of frames follow,
/// each behind a `Part`.
struct Slice {
    frame: u32,
    from: u32,
    to: u32,
}

/// A frame's bytes in a packet.
struct Part<'a> {
    frame: u32,
    blocks: u32,
    skip: u8,
    /// The file ends inside it.
    cut: bool,
    data: &'a [u8],
}

const SLICE_LEN: usize = 12;
const PART_LEN: usize = 14;

impl Slice {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend(
            [self.frame, self.from, self.to]
                .map(u32::to_le_bytes)
                .as_flattened(),
        );
    }

    fn read(data: &[u8]) -> Option<(Slice, &[u8])> {
        let (head, rest) = data.split_first_chunk::<SLICE_LEN>()?;
        let slice = Slice {
            frame: word(head, 0),
            from: word(head, 4),
            to: word(head, 8),
        };
        Some((slice, rest))
    }
}

impl Part<'_> {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend(
            [self.frame, self.blocks, self.data.len() as u32]
                .map(u32::to_le_bytes)
                .as_flattened(),
        );
        out.extend([self.skip, u8::from(self.cut)]);
        out.extend(self.data);
    }

    fn read(data: &[u8]) -> Option<(Part<'_>, &[u8])> {
        let (head, rest) = data.split_first_chunk::<PART_LEN>()?;
        let (data, rest) = rest.split_at_checked(word(head, 8) as usize)?;
        let part = Part {
            frame: word(head, 0),
            blocks: word(head, 4),
            skip: head[12],
            cut: head[13] != 0,
            data,
        };
        Some((part, rest))
    }
}

fn word(raw: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]])
}

pub struct ApeReader<'s> {
    reader: MediaSourceStream<'s>,
    /// Where the file starts, for the offsets in `info`.
    start: u64,
    media_info: MediaInfo,
    metadata: MetadataLog,
    tracks: Vec<Track>,
    info: Info,
    /// The block the next packet plays from.
    next: u64,
    /// The first frame the decoder hasn't been given, and what has been read of it.
    unsent: u32,
    coming: Vec<u8>,
    /// Reading ahead has failed. What is playing goes on, and the frame is only read again, and
    /// the error reported, once its turn comes.
    stopped: bool,
}

impl<'s> ApeReader<'s> {
    pub fn try_new(mut reader: MediaSourceStream<'s>, opts: FormatOptions) -> Result<Self> {
        let start = if reader.is_seekable() {
            0
        } else {
            reader.pos()
        };
        let Some(len) = reader.byte_len() else {
            return unsupported_error("ape: a stream without a length");
        };
        let info = Info::read(&mut Forward {
            stream: &mut reader,
            start,
            len: len.saturating_sub(start),
        });
        let info = info.map_err(refused)?;
        let total = info.total_blocks();
        if total == 0 {
            return unsupported_error("ape: no audio");
        }

        let params = codec_params(&info.format);
        let mut track = Track::new(0);
        if let Some(rate) = std::num::NonZero::new(info.format.sample_rate) {
            track.with_time_base(TimeBase::from_recip(rate));
        }
        track
            .with_num_frames(total)
            .with_flags(TrackFlags::DEFAULT)
            .with_codec_params(CodecParameters::Audio(params));

        Ok(ApeReader {
            reader,
            start,
            media_info: MediaInfo::default(),
            metadata: opts.external_data.metadata.unwrap_or_default(),
            tracks: vec![track],
            info,
            next: 0,
            unsent: 0,
            coming: Vec::new(),
            stopped: false,
        })
    }

    /// Which frame a block is in, and where in it.
    fn place(&self, block: u64) -> (u32, u32) {
        let blocks = u64::from(self.info.blocks_per_frame);
        ((block / blocks) as u32, (block % blocks) as u32)
    }

    /// Reads `more` bytes of the first unsent frame, or what's left of it.
    fn read_on(&mut self, span: &Span, more: u64) -> Result<()> {
        let from = self.coming.len();
        let more = more.min(span.len - from as u64) as usize;
        let at = self.start + span.offset + from as u64;
        if self.reader.pos() != at {
            go_to(&mut self.reader, at)?;
        }
        self.coming.resize(from + more, 0);
        let read = self.reader.read_exact(&mut self.coming[from..]);
        if read.is_err() {
            self.coming.truncate(from);
        }
        Ok(read?)
    }

    fn send(&mut self, span: &Span, out: &mut Vec<u8>) {
        let part = Part {
            frame: self.unsent,
            blocks: span.blocks,
            skip: span.skip,
            cut: span.cut,
            data: &self.coming,
        };
        part.write(out);
        self.coming.clear();
        self.stopped = false;
        self.unsent += 1;
    }
}

/// Reads a header, which only takes small steps back, from a stream that can't seek. Nor does it
/// go to the end of one that can to find the length: some servers refuse to send nothing.
struct Forward<'r, 's> {
    stream: &'r mut MediaSourceStream<'s>,
    start: u64,
    len: u64,
}

impl Read for Forward<'_, '_> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        self.stream.read(out)
    }
}

impl Seek for Forward<'_, '_> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        match to {
            SeekFrom::Start(at) => go_to(self.stream, self.start + at).map(|()| at),
            // Only ever asked for the length.
            _ => Ok(self.len),
        }
    }
}

fn go_to(stream: &mut MediaSourceStream<'_>, at: u64) -> std::io::Result<()> {
    if stream.is_seekable() {
        return stream.seek(SeekFrom::Start(at)).map(drop);
    }
    let reached = stream.seek_buffered(at);
    match at.checked_sub(reached) {
        Some(left) => stream.ignore_bytes(left),
        None => Err(std::io::ErrorKind::NotSeekable.into()),
    }
}

/// The decoder is built from these alone, so they carry the level and the version too.
fn codec_params(format: &Format) -> AudioCodecParameters {
    let mut params = AudioCodecParameters::new();
    params
        .for_codec(CODEC_ID_MONKEYS_AUDIO)
        .with_sample_rate(format.sample_rate)
        .with_bits_per_sample(format.bits.into())
        .with_sample_format(match format.float {
            true => SampleFormat::F32,
            false => SampleFormat::S32,
        })
        // Files don't say which speaker a channel is for.
        .with_channels(layout(format.channels.into(), 0))
        .with_max_frames_per_packet(SLICE.into())
        .with_extra_data(
            [format.level.number(), format.version]
                .map(u16::to_le_bytes)
                .as_flattened()
                .into(),
        );
    params
}

fn format_of(params: &AudioCodecParameters) -> Option<Format> {
    let extra = params.extra_data.as_deref()?;
    let &[level_low, level_high, version_low, version_high] = extra else {
        return None;
    };
    Some(Format {
        sample_rate: params.sample_rate?,
        channels: params.channels.as_ref()?.count().try_into().ok()?,
        bits: params.bits_per_sample?.try_into().ok()?,
        float: matches!(params.sample_format, Some(SampleFormat::F32)),
        level: Level::new(u16::from_le_bytes([level_low, level_high])).ok()?,
        version: u16::from_le_bytes([version_low, version_high]),
    })
}

fn refused(error: rox_ape::Error) -> Error {
    match error {
        rox_ape::Error::Io(e) => Error::IoError(e),
        rox_ape::Error::Version(_) => {
            Error::Unsupported("ape: made by a version before 3.93 or after 3.99")
        }
        rox_ape::Error::Unsupported(what) => Error::Unsupported(what),
        rox_ape::Error::Header(what) => Error::DecodeError(what),
        rox_ape::Error::Truncated => Error::DecodeError("ape: the file ends too early"),
        _ => Error::DecodeError("ape: malformed header"),
    }
}

impl Scoreable for ApeReader<'_> {
    fn score(mut src: ScopedStream<&mut MediaSourceStream<'_>>) -> Result<Score> {
        src.ignore_bytes(4)?;
        // Versions rox can't read too, so the reason given is the version.
        Ok(match (3000..=4999).contains(&src.read_u16()?) {
            true => Score::Supported(255),
            false => Score::Unsupported,
        })
    }
}

impl<'s> ProbeableFormat<'s> for ApeReader<'_> {
    fn try_probe_new(
        mss: MediaSourceStream<'s>,
        opts: FormatOptions,
    ) -> Result<Box<dyn FormatReader + 's>> {
        Ok(Box::new(ApeReader::try_new(mss, opts)?))
    }

    fn probe_data() -> &'static [ProbeFormatData] {
        // The macro names `symphonia_core`; rox only depends on the facade.
        use symphonia::core as symphonia_core;
        // A file of floats has the second magic.
        &[support_format!(
            APE_FORMAT_INFO,
            &["ape"],
            &["audio/x-ape", "audio/ape", "audio/x-monkeys-audio"],
            &[b"MAC ", b"MACF"]
        )]
    }
}

impl FormatReader for ApeReader<'_> {
    fn format_info(&self) -> &FormatInfo {
        &APE_FORMAT_INFO
    }

    fn media_info(&self) -> &MediaInfo {
        &self.media_info
    }

    fn metadata(&mut self) -> Metadata<'_> {
        self.metadata.metadata()
    }

    fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    fn next_packet(&mut self) -> Result<Option<Packet>> {
        let (frame, from) = self.place(self.next);
        // A file cut short has no bytes for its last frames.
        let Some(span) = self.info.frame(frame).filter(|span| span.len > 0) else {
            return Ok(None);
        };
        let to = ((from / SLICE + 1) * SLICE).min(span.blocks);
        if from >= to {
            return Ok(None);
        }

        let mut data = Vec::new();
        Slice { frame, from, to }.write(&mut data);
        if self.unsent == frame {
            self.read_on(&span, u64::MAX)?;
            self.send(&span, &mut data);
        }
        // Not all at once, which would hold the player up on a slow disk.
        let next = self.info.frame(self.unsent).filter(|span| span.len > 0);
        if let Some(next) = next.filter(|_| self.unsent == frame + 1 && !self.stopped) {
            let pace = u64::from(PACE * SLICE);
            let share = (next.len * pace).div_ceil(next.blocks.into());
            if let Err(e) = self.read_on(&next, share) {
                log::debug!("ape: reading frame {} ahead: {e}", self.unsent);
                self.stopped = true;
            } else if self.coming.len() as u64 == next.len {
                self.send(&next, &mut data);
            }
        }

        let packet = Packet::new(
            0,
            Timestamp::from(self.next as i64),
            Duration::from(u64::from(to - from)),
            data.into_boxed_slice(),
        );
        self.next += u64::from(to - from);
        Ok(Some(packet))
    }

    /// An exact seek starts on the block itself, though its frame is decoded from the start.
    fn seek(&mut self, mode: SeekMode, to: SeekTo) -> Result<SeekedTo> {
        let track = &self.tracks[0];
        let required_ts = match to {
            SeekTo::Timestamp { ts, .. } => ts,
            SeekTo::Time { time, .. } => track
                .time_base
                .and_then(|base| base.calc_timestamp(time))
                .ok_or(Error::SeekError(SeekErrorKind::OutOfRange))?,
        };
        if !self.reader.is_seekable() {
            return seek_error(SeekErrorKind::Unseekable);
        }
        let block = u64::try_from(required_ts.get())
            .ok()
            .filter(|block| *block <= self.info.total_blocks());
        let Some(block) = block else {
            return seek_error(SeekErrorKind::OutOfRange);
        };

        // The frame is read here because the player can call off a seek, but not a packet.
        let (frame, at) = self.place(block);
        let unsent = std::mem::replace(&mut self.unsent, frame);
        self.coming.clear();
        self.stopped = false;
        if let Some(span) = self.info.frame(frame).filter(|span| span.len > 0)
            && let Err(e) = self.read_on(&span, u64::MAX)
        {
            self.unsent = unsent;
            return Err(e);
        }
        self.next = match mode {
            SeekMode::Accurate => block,
            SeekMode::Coarse => block - u64::from(at % SLICE),
        };
        Ok(SeekedTo {
            track_id: 0,
            required_ts,
            actual_ts: Timestamp::from(self.next as i64),
        })
    }

    fn into_inner<'s>(self: Box<Self>) -> MediaSourceStream<'s>
    where
        Self: 's,
    {
        self.reader
    }
}

/// A frame the decoder holds.
struct Held {
    frame: Frame,
    index: Option<u32>,
    /// It's from before a seek, and only plays once it's loaded again.
    stale: bool,
    cut: bool,
    /// How many blocks of it can play. The rest of a cut frame is left out, and a damaged one
    /// plays as silence, since what comes out of it is noise.
    good: Option<usize>,
}

impl Held {
    fn new(format: Format) -> Held {
        Held {
            frame: Frame::new(format),
            index: None,
            stale: false,
            cut: false,
            good: None,
        }
    }

    fn load(&mut self, part: &Part<'_>) {
        self.index = Some(part.frame);
        self.stale = false;
        self.cut = part.cut;
        self.good = Some(part.blocks as usize);
        let loaded = self.frame.load(part.data, part.skip, part.blocks);
        self.note(loaded);
    }

    fn holds(&self, frame: u32) -> bool {
        self.index == Some(frame) && !self.stale
    }

    fn decode_to(&mut self, block: usize) {
        if self.good == Some(self.frame.blocks()) {
            let decoded = self.frame.decode_to(block);
            self.note(decoded);
        }
    }

    /// The same, and on to the checksum if it takes that to know what these blocks are.
    fn play_to(&mut self, block: usize) {
        self.decode_to(block);
        if self.frame.is_in_doubt() {
            self.decode_to(usize::MAX);
        }
    }

    fn note(&mut self, result: std::result::Result<(), rox_ape::Error>) {
        let Err(e) = result else {
            return;
        };
        log::debug!("ape: frame {}: {e}", self.index.unwrap_or_default());
        self.good = match (self.cut, e) {
            (true, rox_ape::Error::Truncated) => Some(self.frame.sure()),
            _ => None,
        };
    }
}

pub struct ApeDecoder {
    params: AudioCodecParameters,
    spec: AudioSpec,
    ints: AudioBuffer<i32>,
    floats: AudioBuffer<f32>,
    float: bool,
    /// How far a sample is from full scale at 32 bits.
    shift: u32,
    now: Held,
    ahead: Held,
    /// Plays a frame it had no time to prepare as it decodes, before its checksum is known. That's
    /// the first one of a file or behind a seek, and at the Insane level finishing it first would
    /// leave a gap between two tracks. Damage in it can be heard until decoding, `PACE` times
    /// faster, comes to the checksum.
    eager: bool,
}

impl ApeDecoder {
    pub fn try_new(params: &AudioCodecParameters, _: &AudioDecoderOptions) -> Result<Self> {
        let (Some(format), Some(channels)) = (format_of(params), params.channels.clone()) else {
            return unsupported_error("ape: incomplete codec parameters");
        };
        let spec = AudioSpec::new(format.sample_rate, channels);
        Ok(ApeDecoder {
            params: params.clone(),
            ints: AudioBuffer::new(spec.clone(), 0),
            floats: AudioBuffer::new(spec.clone(), 0),
            spec,
            float: format.float,
            shift: 32 - u32::from(format.bits),
            now: Held::new(format),
            ahead: Held::new(format),
            eager: format.level == Level::Insane,
        })
    }

    fn decode_inner(&mut self, data: &[u8]) -> Result<()> {
        let Some((slice, mut rest)) = Slice::read(data) else {
            return decode_error("ape: malformed packet");
        };
        let eager = self.eager;
        let needed = |held: &Held| match eager {
            true => (held.frame.done() + (PACE * SLICE) as usize).max(slice.to as usize),
            false => usize::MAX,
        };
        if self.now.index != Some(slice.frame) {
            std::mem::swap(&mut self.now, &mut self.ahead);
        }
        while let Some((part, after)) = Part::read(rest) {
            if part.frame == slice.frame {
                self.now.load(&part);
            } else {
                // What a frame finds out about the file saves the next one the search.
                self.now.play_to(needed(&self.now));
                self.ahead.frame.set_interim(self.now.frame.is_interim());
                self.ahead.load(&part);
            }
            rest = after;
        }
        if !self.now.holds(slice.frame) {
            return decode_error("ape: a packet is missing");
        }
        self.now.play_to(needed(&self.now));

        let blocks = self.now.frame.blocks();
        let to = (slice.to as usize).min(self.now.good.unwrap_or(blocks));
        let from = (slice.from as usize).min(to);
        self.play(from, to);

        // In step with this one, so it's ready when this one ends. Behind a seek it can be far
        // behind, and catching up at once would leave a gap.
        if self.ahead.holds(slice.frame.saturating_add(1)) {
            let share = slice.to as usize * self.ahead.frame.blocks();
            let most = self.ahead.frame.done() + (PACE * SLICE) as usize;
            self.ahead.decode_to(share.div_ceil(blocks).min(most));
        }
        Ok(())
    }

    fn play(&mut self, from: usize, to: usize) {
        // Behind the point where the file was cut.
        if from == to {
            return self.clear();
        }
        let channels = self.spec.channels().count();
        let shift = self.shift;
        let samples = (self.now.good.is_some())
            .then(|| self.now.frame.samples())
            .flatten()
            .map(|samples| &samples[from * channels..to * channels]);
        let silence;
        let samples = match samples {
            Some(samples) => samples,
            None => {
                silence = vec![0; (to - from) * channels];
                &silence
            }
        };
        match self.float {
            true => fill(&mut self.floats, &self.spec, samples, to - from, |bits| {
                f32::from_bits(bits as u32)
            }),
            false => fill(&mut self.ints, &self.spec, samples, to - from, |s| {
                s << shift
            }),
        }
    }

    fn buffer(&self) -> GenericAudioBufferRef<'_> {
        match self.float {
            true => self.floats.as_generic_audio_buffer_ref(),
            false => self.ints.as_generic_audio_buffer_ref(),
        }
    }

    fn clear(&mut self) {
        self.ints.clear();
        self.floats.clear();
    }
}

impl AudioDecoder for ApeDecoder {
    fn reset(&mut self) {
        self.now.stale = true;
        self.ahead.stale = true;
        self.clear();
    }

    fn codec_info(&self) -> &CodecInfo {
        &Self::supported_codecs().first().unwrap().info
    }

    fn codec_params(&self) -> &AudioCodecParameters {
        &self.params
    }

    fn decode_ref(&mut self, packet: &PacketRef<'_>) -> Result<GenericAudioBufferRef<'_>> {
        match self.decode_inner(packet.data) {
            Ok(()) => Ok(self.buffer()),
            Err(e) => {
                self.clear();
                Err(e)
            }
        }
    }

    fn finalize(&mut self) -> FinalizeResult {
        Default::default()
    }

    fn last_decoded(&self) -> GenericAudioBufferRef<'_> {
        self.buffer()
    }
}

impl RegisterableAudioDecoder for ApeDecoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        opts: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>>
    where
        Self: Sized,
    {
        Ok(Box::new(ApeDecoder::try_new(params, opts)?))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        use symphonia::core as symphonia_core;
        &[support_audio_codec!(
            CODEC_ID_MONKEYS_AUDIO,
            "ape",
            "Monkey's Audio"
        )]
    }
}

#[cfg(test)]
#[path = "ape_tests.rs"]
pub(crate) mod tests;
