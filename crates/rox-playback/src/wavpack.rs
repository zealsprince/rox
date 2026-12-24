//! WavPack for symphonia, which has neither a reader nor a decoder for it. `oxideav-wavpack`
//! decodes; this finds the blocks, seeks, and fills symphonia's buffers.
//!
//! A `.wv` file is a run of self-contained blocks. One block holds one or two channels, so more
//! channels come as a set: consecutive blocks over the same frames, with the first and the last
//! flagged. A packet here is one whole set.

use std::io::{Seek, SeekFrom};
use std::ops::Range;

use oxideav_wavpack::{MAX_VERSION, MIN_VERSION, parse_block};
use symphonia::core::audio::{
    AsGenericAudioBufferRef, AudioBuffer, AudioMut, AudioSpec, Channels, GenericAudioBufferRef,
    Position,
};
use symphonia::core::codecs::audio::well_known::CODEC_ID_WAVPACK;
use symphonia::core::codecs::audio::{
    AudioCodecParameters, AudioDecoder, AudioDecoderOptions, FinalizeResult,
};
use symphonia::core::codecs::registry::{RegisterableAudioDecoder, SupportedAudioCodec};
use symphonia::core::codecs::{CodecInfo, CodecParameters};
use symphonia::core::errors::{
    Error, Result, SeekErrorKind, decode_error, seek_error, unsupported_error,
};
use symphonia::core::formats::probe::{ProbeFormatData, ProbeableFormat, Score, Scoreable};
use symphonia::core::formats::well_known::FORMAT_ID_WAVPACK;
use symphonia::core::formats::{
    FormatInfo, FormatOptions, FormatReader, MediaInfo, SeekMode, SeekTo, SeekedTo, Track,
    TrackFlags,
};
use symphonia::core::io::{MediaSource, MediaSourceStream, ReadBytes, ScopedStream, SeekBuffered};
use symphonia::core::meta::{Metadata, MetadataLog};
use symphonia::core::packet::{Packet, PacketRef};
use symphonia::core::units::{Duration, TimeBase, Timestamp};
use symphonia::core::{support_audio_codec, support_format};

const HEADER_LEN: usize = 32;
/// The format's own ceiling for a block. A longer one is a false match or damage.
const MAX_BLOCK_LEN: u32 = 1 << 20;
/// The reference encoder stops at 131,072 frames a block, and damage can state four billion.
const MAX_BLOCK_FRAMES: u32 = 1 << 18;
const MAX_CHANNELS: usize = 32;
/// How far the reader looks for the next block past bytes that aren't one.
const RESYNC_CAP: u64 = 1 << 20;
/// A seek halves the file down to this, then walks block by block.
const WALK_SPAN: u64 = 1 << 18;

const FLAG_FLOAT: u32 = 1 << 7;
const FLAG_FIRST: u32 = 1 << 11;
const FLAG_LAST: u32 = 1 << 12;
const FLAG_DSD: u32 = 1 << 31;

const WAVPACK_FORMAT_INFO: FormatInfo = FormatInfo {
    format: FORMAT_ID_WAVPACK,
    short_name: "wavpack",
    long_name: "WavPack",
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Header {
    /// The whole block, header included.
    len: u32,
    /// Frames before this block, counted from wherever the encoder started.
    index: u64,
    total: Option<u64>,
    frames: u32,
    flags: u32,
}

fn word(raw: &[u8; HEADER_LEN], at: usize) -> u32 {
    u32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]])
}

impl Header {
    /// The magic, the length, the version and the frame count, each on its own.
    fn checks(raw: &[u8; HEADER_LEN]) -> [bool; 4] {
        let version = u16::from_le_bytes([raw[8], raw[9]]);
        [
            &raw[..4] == b"wvpk",
            (HEADER_LEN as u32..=MAX_BLOCK_LEN).contains(&word(raw, 4).saturating_add(8)),
            (MIN_VERSION..=MAX_VERSION).contains(&version),
            word(raw, 20) <= MAX_BLOCK_FRAMES,
        ]
    }

    fn parse(raw: &[u8; HEADER_LEN]) -> Option<Header> {
        if Self::checks(raw).contains(&false) {
            return None;
        }
        let word = |at| word(raw, at);

        // Version 5 keeps bits 32 to 39 of both counts in two spare bytes. An all-ones low word
        // means the length is unknown, so the encoder skips that value, once per high step.
        let high = u64::from(raw[11]);
        Some(Header {
            len: word(4) + 8,
            index: u64::from(word(16)) | u64::from(raw[10]) << 32,
            total: (word(12) != u32::MAX).then(|| u64::from(word(12)) + (high << 32) - high),
            frames: word(20),
            flags: word(24),
        })
    }

    /// Starts a packet. A block without audio only carries metadata and belongs to no set.
    fn opens_set(&self) -> bool {
        self.frames > 0 && self.flags & FLAG_FIRST != 0
    }
}

/// Whether the source starts with a WavPack block, a damaged one included, for when no extension
/// says so: no more than one field of its header is wrong, or what follows is the header of the
/// file it was made from. Leaves the source where it was.
pub(crate) fn starts(source: &mut MediaSourceStream<'_>) -> bool {
    let at = source.pos();
    let mut raw = [0; HEADER_LEN + 28];
    source.ensure_seekback_buffer(raw.len());
    let whole = source.read_buf_exact(&mut raw).is_ok();
    source.seek_buffered(at);

    let (head, behind) = raw.split_first_chunk().unwrap();
    let sound = Header::checks(head).into_iter().filter(|ok| *ok).count();
    // Monkey's Audio keeps that header too, behind bytes that can look like a sub-block's.
    let ape = raw.starts_with(b"MAC ");
    whole && !ape && (sound >= 3 || behind.windows(16).any(is_source_header))
}

/// A sub-block that keeps the start of a WAV, an AIFF or a CAF, the ones another reader takes: its
/// id, its size in words, on three bytes when large, then the header itself.
fn is_source_header(sub: &[u8]) -> bool {
    let header = match sub[0] & !0x40 {
        0x21 | 0x23 => &sub[2..],
        0xa1 | 0xa3 => &sub[4..],
        _ => return false,
    };
    match &header[..4] {
        b"RIFF" => &header[8..12] == b"WAVE",
        b"FORM" => matches!(&header[8..12], b"AIFF" | b"AIFC"),
        b"caff" => header[4..8] == [0, 1, 0, 0],
        _ => false,
    }
}

pub struct WavPackReader<'s> {
    reader: MediaSourceStream<'s>,
    media_info: MediaInfo,
    metadata: MetadataLog,
    tracks: Vec<Track>,
    /// Where the first set of blocks starts, and the index the file counts from.
    start: u64,
    first_index: u64,
    /// The frame an exact seek asked for, until the packet that holds it comes.
    target: Option<u64>,
}

impl<'s> WavPackReader<'s> {
    pub fn try_new(mut reader: MediaSourceStream<'s>, opts: FormatOptions) -> Result<Self> {
        let Some((start, head)) = next_set(&mut reader)? else {
            return unsupported_error("wavpack: no audio");
        };
        if head.flags & FLAG_DSD != 0 {
            return unsupported_error("wavpack: DSD");
        }

        // Read here for the parameters, and again as the first packet.
        let mut first = vec![0; head.len as usize];
        reader.ensure_seekback_buffer(first.len());
        reader.read_buf_exact(&mut first)?;
        reader.seek_buffered(start);
        let params = codec_params(&first, &head)?;

        let mut track = Track::new(0);
        if let Some(rate) = params.sample_rate.and_then(std::num::NonZero::new) {
            track.with_time_base(TimeBase::from_recip(rate));
        }
        if let Some(total) = head.total {
            track.with_num_frames(total);
        }
        track
            .with_flags(TrackFlags::DEFAULT)
            .with_codec_params(CodecParameters::Audio(params));

        // Behind a damaged first block, the frames it held still count.
        let first_index = if start == 0 { head.index } else { 0 };

        Ok(WavPackReader {
            reader,
            media_info: MediaInfo::default(),
            metadata: opts.external_data.metadata.unwrap_or_default(),
            tracks: vec![track],
            start,
            first_index,
            target: None,
        })
    }

    fn frame_of(&self, head: &Header) -> u64 {
        head.index.saturating_sub(self.first_index)
    }

    /// Leaves the reader on the last set at or before `frame`, and returns the frames it holds. With
    /// the start of the file damaged there may be none, and the first set after it will do.
    fn seek_to_set(&mut self, frame: u64) -> Result<Range<u64>> {
        let Some(end) = self.reader.byte_len() else {
            return seek_error(SeekErrorKind::Unseekable);
        };

        // Blocks carry their own frame number, so halving the file needs no index.
        let (mut low, mut high) = (self.start, end);
        while high.saturating_sub(low) > WALK_SPAN {
            let middle = low + (high - low) / 2;
            self.reader.seek(SeekFrom::Start(middle))?;
            match next_set(&mut self.reader)? {
                Some((at, head)) if at < high && self.frame_of(&head) <= frame => low = at,
                _ => high = middle,
            }
        }

        self.reader.seek(SeekFrom::Start(low))?;
        let mut found = None;
        while let Some((at, head)) = next_set(&mut self.reader)? {
            let first = self.frame_of(&head);
            if first > frame && found.is_some() {
                break;
            }
            let held = first..first + u64::from(head.frames);
            let there = held.end > frame;
            found = Some((at, held));
            if there {
                break;
            }
            self.reader.ignore_bytes(u64::from(head.len))?;
        }

        let Some((at, held)) = found else {
            return seek_error(SeekErrorKind::OutOfRange);
        };
        self.reader.seek(SeekFrom::Start(at))?;
        Ok(held)
    }
}

/// The parameters the first block of the first set states for the whole file.
fn codec_params(first: &[u8], head: &Header) -> Result<AudioCodecParameters> {
    let Ok((block, _)) = parse_block(first) else {
        return decode_error("wavpack: malformed block");
    };
    let Some(rate) = block.sample_rate().ok().flatten().filter(|rate| *rate > 0) else {
        return unsupported_error("wavpack: no sample rate");
    };

    // Only a set of several blocks has to state its channels.
    let info = block.channel_info().ok().flatten();
    let own = usize::from(block.header.flags.channels_in_block());
    let count = info.as_ref().map_or(own, |info| usize::from(info.count));
    if count == 0 || count > MAX_CHANNELS {
        return unsupported_error("wavpack: channel count");
    }

    let flags = &block.header.flags;
    let mut params = AudioCodecParameters::new();
    params
        .for_codec(CODEC_ID_WAVPACK)
        .with_sample_rate(rate)
        .with_bits_per_sample(u32::from(flags.effective_bit_depth()))
        .with_channels(layout(count, info.map_or(0, |info| info.mask)))
        .with_extra_data(first[..HEADER_LEN].into())
        .with_max_frames_per_packet(u64::from(head.frames));
    Ok(params)
}

/// The speakers `mask` names, or the usual ones for as many channels.
pub(crate) fn layout(count: usize, mask: u32) -> Channels {
    let stated = Position::from_wave_channel_mask(mask);
    let usual = || Position::from_wave_channel_count(count as u32);
    stated
        .into_iter()
        .chain(usual())
        .map(Channels::Positioned)
        .find(|channels| channels.count() == count)
        .unwrap_or(Channels::Discrete(count as u16))
}

/// Moves to the next block that starts a set, over tags, metadata blocks and damage. The reader is
/// left at its first byte.
fn next_set(reader: &mut MediaSourceStream<'_>) -> Result<Option<(u64, Header)>> {
    let mut skipped = 0;
    loop {
        let Some((at, head)) = peek_header(reader, &mut skipped)? else {
            return Ok(None);
        };
        if head.opens_set() {
            return Ok(Some((at, head)));
        }
        reader.ignore_bytes(u64::from(head.len))?;
    }
}

/// The next plausible block header, without moving past it. `skipped` counts the bytes that
/// weren't one, and the search gives up at `RESYNC_CAP`.
fn peek_header(
    reader: &mut MediaSourceStream<'_>,
    skipped: &mut u64,
) -> Result<Option<(u64, Header)>> {
    let mut raw = [0; HEADER_LEN];
    reader.ensure_seekback_buffer(HEADER_LEN);
    loop {
        let at = reader.pos();
        match reader.read_buf_exact(&mut raw) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e.into()),
        }
        if let Some(head) = Header::parse(&raw) {
            reader.seek_buffered(at);
            return Ok(Some((at, head)));
        }

        // The tag after the last block isn't damage, and nothing follows it.
        if raw.starts_with(b"APETAGEX") || raw.starts_with(b"TAG") || *skipped >= RESYNC_CAP {
            return Ok(None);
        }
        let step = raw[1..]
            .iter()
            .position(|byte| *byte == b'w')
            .map_or(HEADER_LEN, |next| next + 1);
        *skipped += step as u64;
        reader.seek_buffered(at + step as u64);
    }
}

impl Scoreable for WavPackReader<'_> {
    fn score(mut src: ScopedStream<&mut MediaSourceStream<'_>>) -> Result<Score> {
        let mut raw = [0; HEADER_LEN];
        src.read_buf_exact(&mut raw)?;
        Ok(match Header::parse(&raw) {
            Some(_) => Score::Supported(255),
            None => Score::Unsupported,
        })
    }
}

impl<'s> ProbeableFormat<'s> for WavPackReader<'_> {
    fn try_probe_new(
        mss: MediaSourceStream<'s>,
        opts: FormatOptions,
    ) -> Result<Box<dyn FormatReader + 's>> {
        Ok(Box::new(WavPackReader::try_new(mss, opts)?))
    }

    fn probe_data() -> &'static [ProbeFormatData] {
        // The macro names `symphonia_core`; rox only depends on the facade.
        use symphonia::core as symphonia_core;
        &[support_format!(
            WAVPACK_FORMAT_INFO,
            &["wv"],
            &["audio/x-wavpack", "audio/wavpack"],
            &[b"wvpk"]
        )]
    }
}

impl FormatReader for WavPackReader<'_> {
    fn format_info(&self) -> &FormatInfo {
        &WAVPACK_FORMAT_INFO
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
        // A set cut short by damage or by the end of the file is dropped, and the next one plays.
        'set: while let Some((_, head)) = next_set(&mut self.reader)? {
            let mut data = Vec::with_capacity(head.len as usize);
            let mut member = head;
            loop {
                let from = data.len();
                data.resize(from + member.len as usize, 0);
                match self.reader.read_buf_exact(&mut data[from..]) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
                    Err(e) => return Err(e.into()),
                }
                if member.flags & FLAG_LAST != 0 {
                    break;
                }

                let mut skipped = 0;
                member = match peek_header(&mut self.reader, &mut skipped)? {
                    Some((_, next)) if skipped == 0 && next.index == head.index => next,
                    _ => continue 'set,
                };
                if member.opens_set() || data.len() > MAX_CHANNELS * MAX_BLOCK_LEN as usize {
                    continue 'set;
                }
            }

            let (first, frames) = (self.frame_of(&head), u64::from(head.frames));
            let target = self.target.take().and_then(|at| at.checked_sub(first));
            let early = target.filter(|early| *early < frames).unwrap_or(0);

            let mut packet = Packet::new(
                0,
                Timestamp::from((first + early) as i64),
                Duration::from(frames - early),
                data.into_boxed_slice(),
            );
            packet.trim_start = Duration::from(early);
            return Ok(Some(packet));
        }
        Ok(None)
    }

    /// An exact seek starts on the frame itself. A block lasts half a second, too far to be off.
    fn seek(&mut self, mode: SeekMode, to: SeekTo) -> Result<SeekedTo> {
        let track = &self.tracks[0];
        let required_ts = match to {
            SeekTo::Timestamp { ts, .. } => ts,
            SeekTo::Time { time, .. } => track
                .time_base
                .and_then(|base| base.calc_timestamp(time))
                .ok_or(Error::SeekError(SeekErrorKind::OutOfRange))?,
        };
        let frame = u64::try_from(required_ts.get())
            .ok()
            .filter(|frame| track.num_frames.is_none_or(|total| *frame <= total))
            .ok_or(Error::SeekError(SeekErrorKind::OutOfRange))?;
        if !self.reader.is_seekable() {
            return seek_error(SeekErrorKind::Unseekable);
        }

        let held = self.seek_to_set(frame)?;
        self.target = (mode == SeekMode::Accurate && held.contains(&frame)).then_some(frame);
        let actual = self.target.unwrap_or(held.start);
        Ok(SeekedTo {
            track_id: 0,
            required_ts,
            actual_ts: Timestamp::from(actual as i64),
        })
    }

    fn into_inner<'s>(self: Box<Self>) -> MediaSourceStream<'s>
    where
        Self: 's,
    {
        self.reader
    }
}

/// Every block starts from the state it carries, so the decoder keeps nothing between packets.
pub struct WavPackDecoder {
    params: AudioCodecParameters,
    spec: AudioSpec,
    ints: AudioBuffer<i32>,
    floats: AudioBuffer<f32>,
    float: bool,
}

impl WavPackDecoder {
    pub fn try_new(params: &AudioCodecParameters, _: &AudioDecoderOptions) -> Result<Self> {
        let (Some(rate), Some(channels)) = (params.sample_rate, params.channels.clone()) else {
            return unsupported_error("wavpack: no sample rate or channel layout");
        };
        // This reader hands over a block's header. Matroska uses the same codec ID, but strips the
        // headers from the blocks, and nothing can decode those here.
        let header = params.extra_data.as_deref().and_then(<[u8]>::first_chunk);
        if header.and_then(Header::parse).is_none() {
            return unsupported_error("wavpack: blocks without their headers");
        }
        let spec = AudioSpec::new(rate, channels);
        Ok(WavPackDecoder {
            params: params.clone(),
            ints: AudioBuffer::new(spec.clone(), 0),
            floats: AudioBuffer::new(spec.clone(), 0),
            spec,
            float: false,
        })
    }

    fn decode_inner(&mut self, data: &[u8]) -> Result<()> {
        let head = data
            .first_chunk()
            .and_then(Header::parse)
            .ok_or(Error::DecodeError("wavpack: malformed block"))?;
        if head.flags & FLAG_DSD != 0 {
            return unsupported_error("wavpack: DSD");
        }

        // A block whose checksum fails plays as silence, which is what `wvunpack` does too.
        let budget = u64::from(head.frames) * MAX_CHANNELS as u64;
        let (set, intact) =
            match oxideav_wavpack::decode_multichannel_stream_muted_bounded(data, budget) {
                Ok(decoded) => decoded,
                Err(e) => {
                    log::debug!("wavpack: block decode failed ({e})");
                    return decode_error("wavpack: block decode failed");
                }
            };
        if !intact {
            log::debug!("wavpack: a block failed its checksum and was muted");
        }

        let channels = self.spec.channels().count();
        let frames = head.frames as usize;
        if set.channels != channels || set.samples.len() != frames * channels {
            return decode_error("wavpack: the channel count changed");
        }

        self.float = head.flags & FLAG_FLOAT != 0;
        if self.float {
            fill(&mut self.floats, &self.spec, &set.samples, frames, |bits| {
                f32::from_bits(bits as u32)
            });
        } else {
            // Symphonia's integers are full scale at 32 bits, whatever the file stores.
            let shift = 24 - 8 * (head.flags & 0b11);
            fill(&mut self.ints, &self.spec, &set.samples, frames, |s| {
                s << shift
            });
        }
        Ok(())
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

/// Spreads interleaved samples over the planes. Blocks keep one length but the last, so the buffer
/// is only replaced when a longer one comes.
pub(crate) fn fill<S: symphonia::core::audio::sample::Sample>(
    buf: &mut AudioBuffer<S>,
    spec: &AudioSpec,
    samples: &[i32],
    frames: usize,
    convert: impl Fn(i32) -> S,
) {
    if buf.capacity() < frames {
        *buf = AudioBuffer::new(spec.clone(), frames);
    }
    buf.clear();
    buf.render_uninit(Some(frames));

    let channels = spec.channels().count();
    for ch in 0..channels {
        let Some(plane) = buf.plane_mut(ch) else {
            continue;
        };
        let src = samples[ch..].iter().step_by(channels);
        for (dst, s) in plane.iter_mut().zip(src) {
            *dst = convert(*s);
        }
    }
}

impl AudioDecoder for WavPackDecoder {
    fn reset(&mut self) {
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
            Ok(()) => {
                let (start, end) = (packet.trim_start.get(), packet.trim_end.get());
                match self.float {
                    true => self.floats.trim(start as usize, end as usize),
                    false => self.ints.trim(start as usize, end as usize),
                }
                Ok(self.buffer())
            }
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

impl RegisterableAudioDecoder for WavPackDecoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        opts: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>>
    where
        Self: Sized,
    {
        Ok(Box::new(WavPackDecoder::try_new(params, opts)?))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        use symphonia::core as symphonia_core;
        &[support_audio_codec!(CODEC_ID_WAVPACK, "wavpack", "WavPack")]
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Cursor;
    use std::path::{Path, PathBuf};

    use super::*;

    pub(crate) type Reader = Box<dyn FormatReader>;
    pub(crate) type Decoder = Box<dyn AudioDecoder>;

    const LOSSLESS: [&str; 5] = [
        "triangles-16.wv",
        "triangles-24-surround.wv",
        "triangles-float.wv",
        "triangles-8-mono.wv",
        "triangles-32.wv",
    ];

    pub(crate) fn path(name: &str) -> PathBuf {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        fixtures.join(name)
    }

    pub(crate) fn bytes(name: &str) -> Vec<u8> {
        std::fs::read(path(name)).unwrap()
    }

    fn open(bytes: Vec<u8>) -> Result<(Reader, Decoder)> {
        open_as("wv", bytes)
    }

    pub(crate) fn open_as(extension: &str, bytes: Vec<u8>) -> Result<(Reader, Decoder)> {
        let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
        let format = crate::codecs::open(extension, source)?;
        let decoder = crate::codecs::registry()
            .make_audio_decoder(&params(&format), &AudioDecoderOptions::default())?;
        Ok((format, decoder))
    }

    pub(crate) fn params(format: &Reader) -> AudioCodecParameters {
        let params = format.tracks()[0].codec_params.as_ref();
        params.and_then(|params| params.audio()).unwrap().clone()
    }

    /// The next packet's first frame and its samples, floats as their bits.
    pub(crate) fn next(format: &mut Reader, decoder: &mut Decoder) -> Option<(usize, Vec<i32>)> {
        let packet = format.next_packet().unwrap()?;
        let decoded = decoder.decode(&packet).unwrap();
        let mut samples = Vec::new();
        if let GenericAudioBufferRef::F32(_) = decoded {
            let mut floats: Vec<f32> = Vec::new();
            decoded.copy_to_vec_interleaved(&mut floats);
            samples.extend(floats.iter().map(|s| s.to_bits() as i32));
        } else {
            decoded.copy_to_vec_interleaved(&mut samples);
        }
        Some((packet.pts.get() as usize, samples))
    }

    fn decode(bytes: Vec<u8>) -> Vec<i32> {
        play(open(bytes).unwrap())
    }

    pub(crate) fn play((mut format, mut decoder): (Reader, Decoder)) -> Vec<i32> {
        let channels = params(&format).channels.unwrap().count();
        let mut out = Vec::new();
        while let Some((at, samples)) = next(&mut format, &mut decoder) {
            // A gap in the file leaves its frames out, and the next packet still knows its place.
            out.resize(at * channels, 0);
            out.extend(samples);
        }
        out
    }

    /// The waves the fixtures were made from. README.md has the same lines in Python.
    pub(crate) fn triangles(frames: i64, channels: i64, bits: u32) -> impl Iterator<Item = i32> {
        let peak = 1i64 << (bits - 3);
        (0..frames).flat_map(move |frame| {
            (0..channels).map(move |channel| {
                let period = 400 + 100 * channel;
                let half = period / 2;
                let at = frame % period;
                let rise = match at < half {
                    true => at * 2 - half,
                    false => 3 * half - 2 * at,
                };
                (peak * rise).div_euclid(half) as i32
            })
        })
    }

    #[test]
    fn a_lossless_file_decodes_to_the_samples_it_was_made_from() {
        let [stereo, surround, float, mono, high] = LOSSLESS.map(|name| decode(bytes(name)));

        assert!(
            stereo
                .into_iter()
                .eq(triangles(22_050, 2, 16).map(|s| s << 16))
        );
        assert!(
            surround
                .into_iter()
                .eq(triangles(2_400, 6, 24).map(|s| s << 8))
        );
        let floats = triangles(6_000, 2, 24).map(|s| (s as f32 / 8_388_608.0).to_bits() as i32);
        assert!(float.into_iter().eq(floats));
        assert!(mono.into_iter().eq(triangles(5_000, 1, 8).map(|s| s << 24)));
        assert!(high.into_iter().eq(triangles(6_000, 2, 32)));
    }

    #[test]
    fn a_lossy_file_stays_close_to_its_source() {
        let lossy = decode(bytes("triangles-hybrid.wv"));
        assert_eq!(lossy.len(), 22_050 * 2);

        let worst = lossy
            .iter()
            .zip(triangles(22_050, 2, 16))
            .map(|(got, want)| ((got >> 16) - want).abs())
            .max();
        assert!(worst > Some(0) && worst < Some(200), "{worst:?}");
    }

    #[test]
    fn the_track_states_its_rate_depth_layout_and_length() {
        let facts = |name| {
            let (format, _) = open(bytes(name)).unwrap();
            let params = params(&format);
            (
                params.sample_rate.unwrap(),
                params.bits_per_sample.unwrap(),
                params.channels.unwrap(),
                format.tracks()[0].num_frames.unwrap(),
            )
        };
        // What symphonia calls the one channel of a mono WAV too.
        let single = Channels::Positioned(Position::FRONT_LEFT);
        let front = Position::FRONT_LEFT | Position::FRONT_RIGHT;
        let stereo = Channels::Positioned(front);
        let surround = Channels::Positioned(
            front
                | Position::FRONT_CENTER
                | Position::LFE1
                | Position::REAR_LEFT
                | Position::REAR_RIGHT,
        );

        let [cd, film, float, mono, high] = LOSSLESS.map(facts);
        assert_eq!(cd, (44_100, 16, stereo.clone(), 22_050));
        assert_eq!(film, (48_000, 24, surround, 2_400));
        assert_eq!(float, (44_100, 32, stereo.clone(), 6_000));
        assert_eq!(mono, (22_050, 8, single, 5_000));
        assert_eq!(high, (96_000, 32, stereo, 6_000));
    }

    fn seeks_land(name: &str, bytes: Vec<u8>, step: usize) {
        let whole = decode(bytes.clone());
        let (mut format, mut decoder) = open(bytes).unwrap();
        let channels = params(&format).channels.unwrap().count();
        let frames = whole.len() / channels;

        // Backwards too, and one frame either side of where blocks meet.
        let targets = (0..frames).step_by(step).chain([4_095, 4_096, 1_999, 0]);
        for target in targets.chain([frames - 1]).filter(|t| *t < frames) {
            for mode in [SeekMode::Accurate, SeekMode::Coarse] {
                let to = SeekTo::Timestamp {
                    ts: Timestamp::from(target as i64),
                    track_id: 0,
                };
                let landed = format.seek(mode, to).unwrap().actual_ts.get() as usize;
                decoder.reset();

                let (at, samples) = next(&mut format, &mut decoder).unwrap();
                let end = at + samples.len() / channels;
                assert_eq!(at, landed);
                assert!((at..end).contains(&target), "{name}: {target}");
                assert!(at == target || mode == SeekMode::Coarse, "{name}: {target}");
                assert_eq!(samples, whole[at * channels..end * channels]);

                // Only the first packet is trimmed.
                if let Some((at, _)) = next(&mut format, &mut decoder) {
                    assert_eq!(at, end);
                }
            }
        }

        let past = SeekTo::Timestamp {
            ts: Timestamp::from(frames as i64 + 1),
            track_id: 0,
        };
        assert!(format.seek(SeekMode::Accurate, past).is_err(), "{name}");
    }

    #[test]
    fn a_seek_lands_on_the_frame_or_on_its_block() {
        for name in LOSSLESS {
            seeks_land(name, bytes(name), 997);
        }
    }

    /// `triangles-16.wv` over and over as one file, 16 seconds long.
    fn long() -> Vec<u8> {
        const TIMES: u32 = 32;
        let good = bytes("triangles-16.wv");
        let starts = blocks(&good);
        let mut out = Vec::new();
        for time in 0..TIMES {
            let mut copy = good.clone();
            for at in &starts {
                let head = Header::parse(copy[*at..].first_chunk().unwrap()).unwrap();
                let index = head.index as u32 + time * 22_050;
                copy[at + 12..at + 16].copy_from_slice(&(TIMES * 22_050).to_le_bytes());
                copy[at + 16..at + 20].copy_from_slice(&index.to_le_bytes());
            }
            out.extend(copy);
        }
        out
    }

    #[test]
    fn a_seek_in_a_long_file_halves_its_way_there() {
        let long = long();
        assert!(long.len() as u64 > 3 * WALK_SPAN);
        seeks_land("long", long, 19_997);
    }

    /// 16-bit samples as a WAV, the way the encoder was given them.
    fn wav(samples: &[i32]) -> Vec<u8> {
        let size = samples.len() as u32 * 2;
        let mut out = b"RIFF".to_vec();
        out.extend((36 + size).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16u32.to_le_bytes());
        for half in [1u16, 2] {
            out.extend(half.to_le_bytes());
        }
        out.extend(44_100u32.to_le_bytes());
        out.extend((44_100u32 * 4).to_le_bytes());
        for half in [4u16, 16] {
            out.extend(half.to_le_bytes());
        }
        out.extend(b"data");
        out.extend(size.to_le_bytes());
        out.extend(
            samples
                .iter()
                .flat_map(|s| ((s >> 16) as i16).to_le_bytes()),
        );
        out
    }

    #[test]
    fn every_analysis_pass_reads_it_like_the_wav_it_was_made_from() {
        let tmp = tempfile::tempdir().unwrap();
        let [packed, plain] = ["long.wv", "long.wav"].map(|name| tmp.path().join(name));
        let long = long();
        std::fs::write(&plain, wav(&decode(long.clone()))).unwrap();
        std::fs::write(&packed, long).unwrap();
        let both = [packed.as_path(), plain.as_path()];

        let [a, b] = both.map(|path| {
            let gain = crate::analysis::measure(path, || true, |_, _| {});
            gain.unwrap().unwrap()
        });
        assert!(a.gain_db().is_some() && a.peak > Some(0.2));
        assert_eq!((a.loudness_lufs, a.peak), (b.loudness_lufs, b.peak));
        assert_eq!((a.frames, a.channels), (b.frames, b.channels));

        let [a, b] = both.map(|path| crate::fingerprint::compute(path, || true).unwrap());
        assert_eq!((a.encoded, a.duration_secs), (b.encoded, b.duration_secs));
        assert_eq!(a.duration_secs, Some(16));

        // What the acoustic models listen to.
        let [a, b] =
            both.map(|path| crate::analysis::decode_mono(path, 0.0, 16.0, || true).unwrap());
        assert!(a.1.len() == 16 * 44_100 && a == b);

        // What the tempo is read from. From the top, since a WAV only seeks to a packet's start.
        let [a, b] = both.map(|path| {
            let file = rox_library::locator::Locator::Local(path.to_path_buf());
            crate::engine::decode_window(&file, 0.0, 22_050, 10 * 22_050).unwrap()[..10 * 44_100]
                .to_vec()
        });
        assert!(a == b);

        let [a, b] = both.map(|path| crate::engine::decode_peaks(path, 300).unwrap());
        assert!(a == b);
    }

    #[test]
    fn the_player_plays_it_and_seeks_in_it() {
        let file = rox_library::locator::Locator::Local(path("triangles-16.wv"));
        let play = |from| crate::engine::decode_window(&file, from, 44_100, 1_000_000).unwrap();

        let whole = play(0.0);
        assert_eq!(whole.len(), 22_050 * 2);
        let source = triangles(22_050, 2, 16).map(|s| s as f32 / 32_768.0);
        assert!(whole.iter().zip(source).all(|(a, b)| (a - b).abs() < 1e-6));
        assert_eq!(play(0.25), whole[22_050..], "a quarter second in, exactly");
    }

    /// Where every block starts.
    fn blocks(bytes: &[u8]) -> Vec<usize> {
        let mut out = Vec::new();
        let mut at = 0;
        while let Some(head) = bytes[at..].first_chunk().and_then(Header::parse) {
            out.push(at);
            at += head.len as usize;
        }
        out
    }

    #[test]
    fn a_damaged_block_costs_only_its_own_frames() {
        let good = bytes("triangles-16.wv");
        let whole = decode(good.clone());
        let starts = blocks(&good);
        let (from, to) = (4_096 * 2, 4_096 * 4);
        let silent = |got: &[i32]| {
            assert_eq!(got.len(), whole.len());
            assert_eq!(got[..from], whole[..from]);
            assert!(got[from..to].iter().all(|s| *s == 0));
            assert_eq!(got[to..], whole[to..]);
        };

        let mut flipped = good.clone();
        flipped[starts[2] - 40] ^= 0x55;
        silent(&decode(flipped));

        let mut missing = good.clone();
        missing.drain(starts[1] + 10..starts[2] - 10);
        silent(&decode(missing));
    }

    #[test]
    fn a_damaged_first_block_costs_only_its_own_frames() {
        // Each byte is enough for its header to be passed over: the magic, the length, the version
        // and the frame count. The WAV header the block holds is then the first thing to match.
        let good = bytes("triangles-16.wv");
        let whole = decode(good.clone());
        for at in [0, 7, 9, 23] {
            let mut damaged = good.clone();
            damaged[at] ^= 0x55;
            let (format, _) = open(damaged.clone()).unwrap();
            assert_eq!(format.format_info().format, FORMAT_ID_WAVPACK, "byte {at}");
            assert_eq!(format.tracks()[0].num_frames, Some(22_050));

            let got = decode(damaged);
            assert_eq!(got.len(), whole.len());
            assert!(got[..4_096 * 2].iter().all(|s| *s == 0), "byte {at}");
            assert_eq!(got[4_096 * 2..], whole[4_096 * 2..]);
        }

        // Back to the start is as far back as the file goes.
        let mut damaged = good;
        damaged[0] ^= 0x55;
        let (mut format, mut decoder) = open(damaged).unwrap();
        for (target, lands) in [(0, 4_096), (5_000, 5_000), (100, 4_096)] {
            let to = SeekTo::Timestamp {
                ts: Timestamp::from(target),
                track_id: 0,
            };
            let landed = format.seek(SeekMode::Accurate, to).unwrap().actual_ts;
            assert_eq!(landed.get(), lands);
            let (at, samples) = next(&mut format, &mut decoder).unwrap();
            assert_eq!(at, lands as usize);
            assert_eq!(samples, whole[at * 2..at * 2 + samples.len()]);
        }
    }

    #[test]
    fn a_stream_that_names_no_format_is_read_the_same() {
        let good = bytes("triangles-16.wv");
        let whole = decode(good.clone());
        let damaged = |edits: &[(Range<usize>, u8)]| {
            let mut out = good.clone();
            for (at, byte) in edits {
                out[at.clone()].fill(*byte);
            }
            out
        };
        // Where the WAV header it was made from starts.
        let riff = good.windows(4).position(|w| w == b"RIFF").unwrap();
        let riff = riff..riff + 4;

        let first_lost = [
            damaged(&[(0..1, 0)]),
            damaged(&[(7..8, 0x55)]),
            damaged(&[(9..10, 0x55)]),
            damaged(&[(23..24, 0x55)]),
            damaged(&[(0..HEADER_LEN, 0)]),
            damaged(&[(0..1, 0), (riff.clone(), 0)]),
        ];
        for (n, bytes) in first_lost.into_iter().chain([good.clone()]).enumerate() {
            for extension in ["", "wv"] {
                let (mut format, mut decoder) = open_as(extension, bytes.clone()).unwrap();
                assert_eq!(format.format_info().format, FORMAT_ID_WAVPACK, "{n}");
                let (at, samples) = next(&mut format, &mut decoder).unwrap();
                assert_eq!(at, if n < 6 { 4_096 } else { 0 }, "{n}");
                assert_eq!(samples, whole[at * 2..at * 2 + samples.len()]);
            }
        }

        // A WAV is still one, with something in front of it too.
        for ahead in [0, 40] {
            let bytes = [vec![0; ahead], wav(&whole)].concat();
            let (format, _) = open_as("", bytes).unwrap();
            assert_eq!(format.format_info().short_name, "wave", "{ahead}");
        }
    }

    #[test]
    fn only_a_wavpack_block_is_taken_for_one() {
        let starts = |bytes: &[u8]| {
            let mut source = MediaSourceStream::new(
                Box::new(std::io::Cursor::new(bytes.to_vec())),
                Default::default(),
            );
            let found = starts(&mut source);
            assert_eq!(source.pos(), 0);
            found
        };
        // The header of the source, after a header that is gone, as WavPack stores each of them.
        for sub in [
            &b"\x21\x16RIFF\0\0\0\0WAVE"[..],
            b"\xa1\x16\x01\0RIFF\0\0\0\0WAVE",
            b"\x63\x1bFORM\0\0\0\0AIFF",
            b"\x23\x41caff\0\x01\0\0desc",
        ] {
            assert!(starts(&[&[0; HEADER_LEN + 6], sub, &[0; 16]].concat()));
        }
        // The same words in the title of an MP3, and a stream too short to hold a block.
        let title = b"ID3\x03\0\0\0\0\x0a\x04TIT2\0\0\0\x40\0\0\0Half a FORM, just a RIFF, a caff";
        assert!(!starts(&[&title[..], &[0; 64]].concat()));
        assert!(!starts(b"wvpk"));
        assert!(!starts(b""));
    }

    #[test]
    fn wavpack_inside_matroska_is_refused_by_name() {
        let error = open_as("mka", bytes("triangles-16.mka")).err();
        let error = error.expect("its blocks have no headers");
        assert!(matches!(error, Error::Unsupported(_)));
        assert!(error.to_string().contains("headers"), "{error}");
    }

    #[test]
    fn a_file_cut_short_plays_up_to_the_cut() {
        let good = bytes("triangles-24-surround.wv");
        let whole = decode(good.clone());
        for cut in [good.len() - 1, good.len() / 2] {
            let got = decode(good[..cut].to_vec());
            assert!(!got.is_empty() && got.len() < whole.len());
            assert!(whole.starts_with(&got));
        }
        assert!(open(good[..100].to_vec()).is_err());
    }

    #[test]
    fn a_tag_behind_the_audio_is_never_played() {
        let good = bytes("triangles-16.wv");
        let whole = decode(good.clone());
        let block = &good[..blocks(&good)[1]];
        for magic in [b"APETAGEX", b"TAG Tiny"] {
            let tagged = [&good[..], magic, &[0; 64], block].concat();
            assert_eq!(decode(tagged), whole);
        }
    }

    #[test]
    fn dsd_is_refused_by_name() {
        let mut dsd = bytes("triangles-16.wv");
        dsd[27] |= 0x80;
        let error = open(dsd).err().expect("DSD has no PCM to hand over");
        assert!(error.to_string().contains("DSD"), "{error}");
    }

    #[test]
    fn a_header_reads_40_bit_counts_and_nothing_implausible() {
        let mut raw: [u8; HEADER_LEN] = *bytes("triangles-16.wv").first_chunk().unwrap();
        let head = Header::parse(&raw).unwrap();
        assert_eq!((head.index, head.total), (0, Some(22_050)));

        raw[10] = 2;
        raw[11] = 1;
        let head = Header::parse(&raw).unwrap();
        assert_eq!(head.index, 2 << 32);
        assert_eq!(head.total, Some(22_050 + (1 << 32) - 1));

        raw[12..16].fill(0xFF);
        assert_eq!(Header::parse(&raw).unwrap().total, None, "unknown length");

        for (at, byte) in [(0, b'W'), (7, 1), (9, 5), (22, 0xFF)] {
            let mut wrong = raw;
            wrong[at] = byte;
            assert_eq!(Header::parse(&wrong), None, "byte {at}");
        }
    }
}
