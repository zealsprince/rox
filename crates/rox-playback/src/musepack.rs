//! Musepack for symphonia, which has neither a reader nor a decoder for it. `oxideav-musepack`
//! reads the coded values of a frame; this finds the frames, seeks, and turns the subbands into
//! samples, which that crate does too slowly to play and scan with.
//!
//! Two layouts share the name. Up to version 7 a file is one run of bits, each frame with its
//! length in front, and the scale of a band can be coded against the last frame that used it, however
//! far back. So the reader keeps track of the scales, and a packet carries those its frame starts
//! from. Version 8 has packets of frames that start over.
//!
//! What a decoder gives starts with [`PRIME`] samples that are only the filterbank filling up.

use std::io::{Seek, SeekFrom};
use std::sync::OnceLock;

use oxideav_musepack::cns::CnsPrng;
use oxideav_musepack::frame_reconstruct::zero_subband_matrix;
use oxideav_musepack::huffman::Sv7BitReader;
use oxideav_musepack::ms_stereo::{StereoSubbandMatrix, undo_ms_stereo_pinned};
use oxideav_musepack::sh_header::StreamHeaderFields;
use oxideav_musepack::sv7_band_header::{SV7_SUBBAND_COUNT, decode_res_header_grounded};
use oxideav_musepack::sv7_header::Sv7HeaderFields;
use oxideav_musepack::sv7_scf_decode::{decode_sv7_band_dscf, decode_sv7_scfi};
use oxideav_musepack::sv7_stereo_frame::{Sv7ScfMemory, decode_sv7_stereo_frame};
use oxideav_musepack::sv7_word_swap::word_swap_sv7_body;
use oxideav_musepack::sv8_band_decode::decode_sv8_band_grounded;
use oxideav_musepack::sv8_band_header::{
    decode_band_resolutions_stereo_grounded, decode_keyframe_max_used_band, decode_log_code,
    decode_nonkey_max_used_band, decode_sv8_ms_flags,
};
use oxideav_musepack::sv8_dscf_loop::decode_sv8_band_scf;
use oxideav_musepack::sv8_scf_header::decode_sv8_scfi;
use oxideav_musepack::sv8_stereo_frame::{Sv8StereoFrameDecode, reconstruct_sv8_stereo_frame};
use oxideav_musepack::synthesis::{SYNTHESIS_PRIME_SAMPLES, SYNTHESIS_WINDOW};
use symphonia::core::audio::sample::SampleFormat;
use symphonia::core::audio::{
    AsGenericAudioBufferRef, AudioBuffer, AudioMut, AudioSpec, GenericAudioBufferRef,
};
use symphonia::core::codecs::audio::well_known::CODEC_ID_MUSEPACK;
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

use crate::wavpack::layout;

const BANDS: usize = SV7_SUBBAND_COUNT;
/// How many samples a frame holds.
const FRAME: u64 = 1152;
const PRIME: u64 = SYNTHESIS_PRIME_SAMPLES as u64;

/// The bits of a version 7 file in front of its first frame, and of the length of each.
const HEADER_BITS: u64 = 200;
const LENGTH_BITS: u32 = 20;
/// Between the last frame and one more an encoder can add, for what the filterbank still holds.
const TRAILER_BITS: u64 = 11;
/// How often the scales are noted, in frames, for a seek to start from.
const STRIDE: u64 = 64;
/// A version 8 packet holds two seconds of sound. A longer one is damage.
const MAX_PACKET_LEN: u64 = 1 << 20;
/// The most frames one can state, in version 8.
const MAX_FRAMES: u64 = 1 << 14;

const MUSEPACK_FORMAT_INFO: FormatInfo = FormatInfo {
    // Symphonia has a codec ID for it but no format ID.
    format: FormatId::new(FourCc::new(*b"MPC ")),
    short_name: "musepack",
    long_name: "Musepack",
};

/// What the decoder is built from, in a track's extra data.
#[derive(Clone, Copy)]
struct Setup {
    version: u8,
    max_band: u8,
    mid_side: bool,
}

impl Setup {
    fn write(self) -> Box<[u8]> {
        [self.version, self.max_band, self.mid_side.into()].into()
    }

    fn read(data: &[u8]) -> Option<Setup> {
        let &[version @ 7..=8, max_band @ 0..32, mid_side] = data else {
            return None;
        };
        Some(Setup {
            version,
            max_band,
            mid_side: mid_side != 0,
        })
    }
}

/// What a packet holds, each behind a `Part`: up to two runs of frames, of which the first can
/// be there for the filterbank alone.
struct Part<'a> {
    /// How many frames to decode. Those past the data come out as what the filterbank still holds.
    frames: u32,
    /// Whether their samples are left out.
    silent: bool,
    /// Where the first one starts in `data`, in bits, and how many bits it has. Version 7 only.
    bit: u8,
    bits: u32,
    /// What it starts from. Version 7 only.
    scales: Option<&'a [u8]>,
    data: &'a [u8],
}

const PART_LEN: usize = 15;
const SCALES_LEN: usize = 4 * 2 * BANDS;

impl Part<'_> {
    fn write(&self, out: &mut Vec<u8>) {
        for word in [self.frames, self.bits, self.data.len() as u32] {
            out.extend(word.to_le_bytes());
        }
        out.extend([self.silent.into(), self.bit, self.scales.is_some().into()]);
        out.extend(self.scales.unwrap_or_default());
        out.extend(self.data);
    }

    fn read(data: &[u8]) -> Option<(Part<'_>, &[u8])> {
        let (head, rest) = data.split_first_chunk::<PART_LEN>()?;
        let word = |at| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
        let (scales, rest) = rest.split_at_checked(if head[14] != 0 { SCALES_LEN } else { 0 })?;
        let (data, rest) = rest.split_at_checked(word(8) as usize)?;
        let part = Part {
            frames: word(0),
            silent: head[12] != 0,
            bit: head[13],
            bits: word(4),
            scales: (!scales.is_empty()).then_some(scales),
            data,
        };
        Some((part, rest))
    }
}

fn write_scales(scales: &Sv7ScfMemory) -> Vec<u8> {
    let all = (0..2).flat_map(|channel| (0..BANDS).map(move |band| (channel, band)));
    all.flat_map(|(channel, band)| scales.reference(channel, band).to_le_bytes())
        .collect()
}

fn read_scales(raw: &[u8]) -> Sv7ScfMemory {
    let mut scales = Sv7ScfMemory::new();
    for (at, value) in raw.as_chunks::<4>().0.iter().enumerate().take(2 * BANDS) {
        scales.update(at / BANDS, at % BANDS, i32::from_le_bytes(*value));
    }
    scales
}

/// Where the frames of a file are.
enum Frames {
    Seven(Box<Seven>),
    Eight(Eight),
}

/// Up to version 7. Its words are little-endian, and their bits read from the highest.
struct Seven {
    setup: Setup,
    /// Where the file starts, behind a tag, and how long the stream is if it says.
    start: u64,
    end: Option<u64>,
    count: u64,
    /// The frame at `bit`, and the scales it starts from.
    next: u64,
    bit: u64,
    scales: Sv7ScfMemory,
    /// The same for every `STRIDE`th frame that was passed.
    noted: Vec<(u64, Sv7ScfMemory)>,
}

/// A frame as read, before its bits are looked at.
struct Raw {
    bit: u8,
    bits: u32,
    data: Vec<u8>,
}

impl Seven {
    /// Reads whole words from the one that holds `bit`, turned around. Behind the end of the stream
    /// they are zeros.
    fn words(
        &self,
        reader: &mut MediaSourceStream<'_>,
        bit: u64,
        count: usize,
    ) -> std::io::Result<Vec<u8>> {
        let at = self.start + bit / 32 * 4;
        if reader.pos() != at && reader.seek_buffered(at) != at {
            match reader.is_seekable() {
                true => drop(reader.seek(SeekFrom::Start(at))?),
                false => {
                    let left = at.checked_sub(reader.pos());
                    let left = left.ok_or(std::io::ErrorKind::NotSeekable)?;
                    reader.ignore_bytes(left)?;
                }
            }
        }
        let mut raw = vec![0; count * 4];
        reader.ensure_seekback_buffer(raw.len());
        let mut filled = 0;
        while filled < raw.len() {
            match reader.read_buf(&mut raw[filled..]) {
                Ok(0) => break,
                Ok(read) => filled += read,
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(e),
            }
        }
        Ok(word_swap_sv7_body(&raw))
    }

    /// The next frame, which moves on to the one behind it. `None` where the stream ends.
    fn read(&mut self, reader: &mut MediaSourceStream<'_>) -> Result<Option<Raw>> {
        let trailer = if self.next == self.count {
            TRAILER_BITS
        } else {
            0
        };
        let start = self.bit + trailer;
        let over = |bit: u64| {
            self.end
                .is_some_and(|end| self.start + bit.div_ceil(8) > end)
        };
        if over(start + u64::from(LENGTH_BITS)) {
            return Ok(None);
        }
        let head = self.words(reader, start, 2)?;
        let head = u64::from_be_bytes(head[..8].try_into().unwrap());
        let bits = (head << (start % 32) >> (64 - LENGTH_BITS)) as u32;
        let bit = start + u64::from(LENGTH_BITS);
        let next = bit + u64::from(bits);
        if bits == 0 || over(next) {
            return Ok(None);
        }

        // The crate looks 16 bits ahead.
        let count = (bit % 32 + u64::from(bits) + 16).div_ceil(32);
        let raw = Raw {
            bit: (bit % 32) as u8,
            bits,
            data: self.words(reader, bit, count as usize)?,
        };
        if self.next.is_multiple_of(STRIDE) && self.noted.len() as u64 == self.next / STRIDE {
            self.noted.push((self.bit, self.scales.clone()));
        }
        // Damage in it leaves some of the scales as they were, as it does in the decoder.
        let _ = read_over(&raw, self.setup, &mut self.scales);
        self.next += 1;
        self.bit = next;
        Ok(Some(raw))
    }

    /// Moves to `frame`, over those it doesn't know the place of yet.
    fn go_to(&mut self, reader: &mut MediaSourceStream<'_>, frame: u64) -> Result<()> {
        if frame < self.next || frame - self.next > STRIDE {
            let known = (frame / STRIDE).min(self.noted.len().saturating_sub(1) as u64);
            if let Some((bit, scales)) = self.noted.get(known as usize)
                && (frame < self.next || known * STRIDE > self.next)
            {
                (self.next, self.bit) = (known * STRIDE, *bit);
                self.scales = scales.clone();
            }
        }
        while self.next < frame && self.read(reader)?.is_some() {}
        Ok(())
    }
}

fn reader_at(raw: &[u8], bit: u8) -> oxideav_musepack::Result<Sv7BitReader<'_>> {
    let mut reader = Sv7BitReader::new(raw);
    for step in [bit.min(16), bit.saturating_sub(16)] {
        if step > 0 {
            reader.read_bits(step)?;
        }
    }
    Ok(reader)
}

/// Goes through the scales of a frame, which are in front of its samples.
fn read_over(raw: &Raw, setup: Setup, scales: &mut Sv7ScfMemory) -> oxideav_musepack::Result<()> {
    let mut reader = reader_at(&raw.data, raw.bit)?;
    let bands = decode_res_header_grounded(&mut reader, setup.max_band, 2, setup.mid_side)?;
    let coded = || {
        let bands = bands.iter().enumerate();
        bands.flat_map(|(at, band)| {
            let channels = (0..2).filter(|channel| band.res[*channel] != 0);
            channels.map(move |channel| (channel, at))
        })
    };
    let methods = coded().map(|_| decode_sv7_scfi(&mut reader));
    let methods = methods.collect::<oxideav_musepack::Result<Vec<_>>>()?;
    for ((channel, band), method) in coded().zip(methods) {
        let before = scales.reference(channel, band);
        let after = decode_sv7_band_dscf(&mut reader, method, before)?;
        scales.update(channel, band, after.last_index());
    }
    Ok(())
}

/// Version 8: packets with a key of two letters and their length, of which `AP` are audio.
struct Eight {
    setup: Setup,
    /// How many frames a packet holds.
    frames: u64,
    /// The audio packet at `at`.
    next: u64,
    at: u64,
    /// Where each one that was passed starts.
    noted: Vec<u64>,
}

/// The key of the packet the reader is on and the length of what it holds, and moves there.
fn next_key(reader: &mut MediaSourceStream<'_>) -> Result<Option<([u8; 2], u64)>> {
    let mut key = [0; 2];
    match reader.read_buf_exact(&mut key) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    // The length counts the key and itself.
    let (mut len, mut own) = (0, 2);
    loop {
        let byte = reader.read_u8()?;
        len = len << 7 | u64::from(byte & 0x7f);
        own += 1;
        if byte & 0x80 == 0 {
            break;
        }
        if own > 11 {
            return decode_error("musepack: malformed packet");
        }
    }
    let sound = key.iter().all(u8::is_ascii_uppercase);
    let left = len.checked_sub(own).filter(|_| sound);
    let left = left.ok_or(Error::DecodeError("musepack: malformed packet"))?;
    Ok(Some((key, left)))
}

impl Eight {
    /// The next packet of audio, read or passed over. `None` where the stream ends.
    fn read(&mut self, reader: &mut MediaSourceStream<'_>, keep: bool) -> Result<Option<Vec<u8>>> {
        if reader.pos() != self.at {
            reader.seek(SeekFrom::Start(self.at))?;
        }
        loop {
            let at = reader.pos();
            // Tags follow the last one, and a file can end without it.
            let Ok(Some((key, len))) = next_key(reader) else {
                return Ok(None);
            };
            match &key {
                b"AP" if len <= MAX_PACKET_LEN => {
                    if self.noted.len() as u64 == self.next {
                        self.noted.push(at);
                    }
                    let mut data = Vec::new();
                    if keep {
                        data.resize(len as usize, 0);
                        match reader.read_buf_exact(&mut data) {
                            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                                return Ok(None);
                            }
                            read => read?,
                        }
                    } else {
                        reader.ignore_bytes(len)?;
                    }
                    self.next += 1;
                    self.at = reader.pos();
                    return Ok(Some(data));
                }
                b"SE" => return Ok(None),
                _ => reader.ignore_bytes(len)?,
            }
        }
    }

    fn go_to(&mut self, reader: &mut MediaSourceStream<'_>, packet: u64) -> Result<()> {
        let known = packet.min(self.noted.len().saturating_sub(1) as u64);
        if let Some(at) = self.noted.get(known as usize)
            && (packet < self.next || known > self.next)
        {
            (self.next, self.at) = (known, *at);
        }
        while self.next < packet && self.read(reader, false)?.is_some() {}
        Ok(())
    }
}

pub struct MusepackReader<'s> {
    reader: MediaSourceStream<'s>,
    media_info: MediaInfo,
    metadata: MetadataLog,
    tracks: Vec<Track>,
    frames: Frames,
    /// Where the sound starts and ends in what the decoder gives.
    first: u64,
    last: u64,
    /// Where the next packet's sound starts there.
    next: u64,
    /// The next packet comes behind a seek, and the filterbank has nothing of the frame before.
    cold: bool,
}

impl<'s> MusepackReader<'s> {
    pub fn try_new(mut reader: MediaSourceStream<'s>, opts: FormatOptions) -> Result<Self> {
        let start = reader.pos();
        let mut magic = [0; 4];
        reader.ensure_seekback_buffer(28);
        reader.read_buf_exact(&mut magic)?;
        let (frames, rate, channels, sound) = match &magic {
            b"MPCK" => {
                let head = loop {
                    match next_key(&mut reader)? {
                        Some((key, len)) if &key == b"SH" && len <= MAX_PACKET_LEN => {
                            let mut head = vec![0; len as usize];
                            reader.read_buf_exact(&mut head)?;
                            break head;
                        }
                        Some((key, len)) if &key != b"AP" => reader.ignore_bytes(len)?,
                        _ => return decode_error("musepack: no header"),
                    }
                };
                let Ok(head) = StreamHeaderFields::parse(&head) else {
                    return decode_error("musepack: malformed header");
                };
                if !(1..=2).contains(&head.channels) {
                    return unsupported_error("musepack: channel count");
                }
                let frames = Eight {
                    setup: Setup {
                        version: 8,
                        max_band: head.max_band.min(31),
                        mid_side: head.mid_side,
                    },
                    frames: head.frames_per_audio_packet(),
                    next: 0,
                    at: reader.pos(),
                    noted: Vec::new(),
                };
                let sound = head.beginning_silence..head.sample_count;
                (
                    Frames::Eight(frames),
                    head.sample_rate_hz(),
                    head.channels,
                    sound,
                )
            }
            [b'M', b'P', b'+', _] => {
                let mut head = [0; 28];
                reader.seek_buffered(start);
                reader.read_buf_exact(&mut head)?;
                let Ok(head) = Sv7HeaderFields::parse(&head) else {
                    return unsupported_error("musepack: made by a version before 7");
                };
                let frames = Seven {
                    setup: Setup {
                        version: 7,
                        max_band: head.max_band,
                        mid_side: head.mid_side,
                    },
                    start,
                    end: reader.byte_len(),
                    count: head.frame_count.into(),
                    next: 0,
                    bit: HEADER_BITS,
                    scales: Sv7ScfMemory::new(),
                    noted: Vec::new(),
                };
                let sound = 0..head.effective_total_samples();
                (
                    Frames::Seven(Box::new(frames)),
                    head.sample_rate_hz(),
                    2,
                    sound,
                )
            }
            _ => return unsupported_error("musepack: made by a version before 7"),
        };
        let Some(rate) = rate.and_then(std::num::NonZero::new) else {
            return unsupported_error("musepack: no sample rate");
        };
        if sound.is_empty() {
            return unsupported_error("musepack: no audio");
        }

        let setup = match &frames {
            Frames::Seven(seven) => seven.setup,
            Frames::Eight(eight) => eight.setup,
        };
        let mut params = AudioCodecParameters::new();
        params
            .for_codec(CODEC_ID_MUSEPACK)
            .with_sample_rate(rate.get())
            .with_sample_format(SampleFormat::F32)
            .with_channels(layout(channels.into(), 0))
            .with_extra_data(setup.write());
        let mut track = Track::new(0);
        track
            .with_time_base(TimeBase::from_recip(rate))
            .with_num_frames(sound.end - sound.start)
            .with_flags(TrackFlags::DEFAULT)
            .with_codec_params(CodecParameters::Audio(params));

        Ok(MusepackReader {
            reader,
            media_info: MediaInfo::default(),
            metadata: opts.external_data.metadata.unwrap_or_default(),
            tracks: vec![track],
            frames,
            first: PRIME + sound.start,
            last: PRIME + sound.end,
            next: PRIME + sound.start,
            cold: false,
        })
    }

    /// How many samples a packet decodes to.
    fn step(&self) -> u64 {
        match &self.frames {
            Frames::Seven(_) => FRAME,
            Frames::Eight(eight) => FRAME * eight.frames,
        }
    }

    /// Adds what decodes to the `at`th step to a packet, and says how many samples that is. The sound
    /// can end a little behind the last frame, with what the filterbank still holds.
    fn add(&mut self, at: u64, silent: bool, out: &mut Vec<u8>) -> Result<Option<u64>> {
        let step = self.step() / FRAME;
        let frames = (self.last.div_ceil(FRAME))
            .saturating_sub(at * step)
            .min(step);
        let coded = (self.last - PRIME).div_ceil(FRAME);
        let mut part = Part {
            frames: frames as u32,
            silent,
            bit: 0,
            bits: 0,
            scales: None,
            data: &[],
        };

        let (raw, scales);
        let there = match &mut self.frames {
            Frames::Seven(seven) => {
                seven.go_to(&mut self.reader, at)?;
                scales = write_scales(&seven.scales);
                raw = match seven.next == at {
                    true => seven.read(&mut self.reader)?,
                    false => None,
                };
                if let Some(raw) = &raw {
                    (part.bit, part.bits) = (raw.bit, raw.bits);
                    (part.scales, part.data) = (Some(&scales[..]), &raw.data);
                }
                raw.is_some()
            }
            Frames::Eight(eight) => {
                eight.go_to(&mut self.reader, at)?;
                raw = match eight.next == at {
                    true => eight.read(&mut self.reader, true)?,
                    false => None,
                }
                .map(|data| Raw {
                    bit: 0,
                    bits: 0,
                    data,
                });
                if let Some(raw) = &raw {
                    part.data = &raw.data;
                }
                raw.is_some()
            }
        };
        // A file cut short ends there.
        if !there && at * step < coded {
            return Ok(None);
        }
        part.write(out);
        Ok(Some(frames * FRAME))
    }
}

impl Scoreable for MusepackReader<'_> {
    fn score(mut src: ScopedStream<&mut MediaSourceStream<'_>>) -> Result<Score> {
        let magic = src.read_quad_bytes()?;
        // Older versions too, so the reason given is the version.
        let sound = match &magic {
            b"MPCK" => {
                let key = src.read_double_bytes()?;
                key.iter().all(u8::is_ascii_uppercase)
            }
            [b'M', b'P', b'+', version] => (4..=7).contains(&(version & 0xf)),
            _ => false,
        };
        Ok(match sound {
            true => Score::Supported(255),
            false => Score::Unsupported,
        })
    }
}

impl<'s> ProbeableFormat<'s> for MusepackReader<'_> {
    fn try_probe_new(
        mss: MediaSourceStream<'s>,
        opts: FormatOptions,
    ) -> Result<Box<dyn FormatReader + 's>> {
        Ok(Box::new(MusepackReader::try_new(mss, opts)?))
    }

    fn probe_data() -> &'static [ProbeFormatData] {
        // The macro names `symphonia_core`; rox only depends on the facade.
        use symphonia::core as symphonia_core;
        &[support_format!(
            MUSEPACK_FORMAT_INFO,
            &["mpc", "mp+"],
            &["audio/x-musepack", "audio/musepack"],
            &[b"MPCK", b"MP+"]
        )]
    }
}

impl FormatReader for MusepackReader<'_> {
    fn format_info(&self) -> &FormatInfo {
        &MUSEPACK_FORMAT_INFO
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
        if self.next >= self.last {
            return Ok(None);
        }
        let step = self.step();
        let at = self.next / step;
        let mut data = Vec::new();
        if self.cold && at > 0 {
            self.add(at - 1, true, &mut data)?;
        }
        let Some(len) = self.add(at, false, &mut data)? else {
            return Ok(None);
        };
        let (from, to) = (at * step, at * step + len);
        let end = to.min(self.last);

        let mut packet = Packet::new(
            0,
            Timestamp::from((self.next - self.first) as i64),
            Duration::from(end - self.next),
            data.into_boxed_slice(),
        );
        packet.trim_start = Duration::from(self.next - from);
        packet.trim_end = Duration::from(to - end);
        (self.next, self.cold) = (end, false);
        Ok(Some(packet))
    }

    fn seek(&mut self, _: SeekMode, to: SeekTo) -> Result<SeekedTo> {
        let track = &self.tracks[0];
        let required_ts = match to {
            SeekTo::Timestamp { ts, .. } => ts,
            SeekTo::Time { time, .. } => track
                .time_base
                .and_then(|base| base.calc_timestamp(time))
                .ok_or(Error::SeekError(SeekErrorKind::OutOfRange))?,
        };
        let sample = u64::try_from(required_ts.get())
            .ok()
            .map(|sample| self.first + sample)
            .filter(|sample| *sample <= self.last)
            .ok_or(Error::SeekError(SeekErrorKind::OutOfRange))?;
        if !self.reader.is_seekable() {
            return seek_error(SeekErrorKind::Unseekable);
        }

        // The way there is walked here because the player can call off a seek, but not a packet.
        let at = (sample / self.step()).saturating_sub(1);
        match &mut self.frames {
            Frames::Seven(seven) => seven.go_to(&mut self.reader, at)?,
            Frames::Eight(eight) => eight.go_to(&mut self.reader, at)?,
        }
        (self.next, self.cold) = (sample, true);
        Ok(SeekedTo {
            track_id: 0,
            required_ts,
            actual_ts: required_ts,
        })
    }

    fn into_inner<'s>(self: Box<Self>) -> MediaSourceStream<'s>
    where
        Self: 's,
    {
        self.reader
    }
}

/// The filterbank of one channel, that of MPEG-1 Audio: 32 bands in, 32 samples out.
struct Synthesis {
    /// The latest 16 rows of 64, each in front of the one before it, around `at`.
    rows: Box<[f32; 1024]>,
    at: usize,
}

/// The cosines a row is made of, less the half that mirrors the others.
fn cosines() -> &'static [[f32; BANDS]; 32] {
    static COSINES: OnceLock<Box<[[f32; BANDS]; 32]>> = OnceLock::new();
    COSINES.get_or_init(|| {
        Box::new(std::array::from_fn(|row| {
            std::array::from_fn(|band| {
                let turn = (33 + row) * (2 * band + 1);
                (turn as f64 * std::f64::consts::PI / 64.0).cos() as f32
            })
        }))
    })
}

fn window() -> &'static [f32; 512] {
    static WINDOW: OnceLock<Box<[f32; 512]>> = OnceLock::new();
    WINDOW.get_or_init(|| Box::new(SYNTHESIS_WINDOW.map(|weight| weight as f32)))
}

impl Synthesis {
    fn new() -> Self {
        Synthesis {
            rows: Box::new([0.0; 1024]),
            at: 0,
        }
    }

    fn reset(&mut self) {
        self.rows.fill(0.0);
    }

    fn run(&mut self, bands: &[f32; BANDS], out: &mut [f32]) {
        self.at = (self.at + 1024 - 64) % 1024;
        let row = &mut self.rows[self.at..self.at + 64];
        // Those from 17 to 48. 16 is nil, 0 to 15 mirror 32 to 17 with the sign turned, and 49 to 63
        // mirror 47 to 33.
        for (value, cosines) in row[17..49].iter_mut().zip(cosines()) {
            let products = bands
                .as_chunks::<8>()
                .0
                .iter()
                .zip(cosines.as_chunks::<8>().0);
            let mut sums = [0.0; 8];
            for (bands, cosines) in products {
                for ((sum, band), cosine) in sums.iter_mut().zip(bands).zip(cosines) {
                    *sum += band * cosine;
                }
            }
            *value = sums.iter().sum();
        }
        row[16] = 0.0;
        for back in 1..=16 {
            row[16 - back] = -row[16 + back];
        }
        for back in 1..16 {
            row[48 + back] = row[48 - back];
        }

        out.fill(0.0);
        for (at, window) in window().as_chunks::<64>().0.iter().enumerate() {
            let near = (self.at + at * 128) % 1024;
            let far = (near + 96) % 1024;
            let near = &self.rows[near..near + 32];
            let far = &self.rows[far..far + 32];
            for (at, out) in out.iter_mut().enumerate() {
                *out += near[at] * window[at] + far[at] * window[32 + at];
            }
        }
    }
}

/// What the frame before says that one of version 8 is coded against.
#[derive(Default)]
struct Before {
    bands: u8,
    scales: [[Option<i32>; BANDS]; 2],
}

/// A frame of version 8. The crate has this in one piece, but only with its own `mid_side_bands`.
fn read_eight(
    reader: &mut Sv7BitReader<'_>,
    setup: Setup,
    first: bool,
    before: &mut Before,
    noise: &mut CnsPrng,
) -> oxideav_musepack::Result<Sv8StereoFrameDecode> {
    let count = match first {
        true => decode_keyframe_max_used_band(reader, setup.max_band)?,
        false => decode_nonkey_max_used_band(reader, before.bands)?,
    };
    before.bands = count;
    let bands = usize::from(count);
    let res = decode_band_resolutions_stereo_grounded(reader, count)?;
    let coded = |band: usize| {
        let used = res[band].map(|res| res != 0);
        (0..2).filter(move |channel| used[*channel])
    };

    let mut ms_flags = vec![false; bands];
    if setup.mid_side {
        let used = (0..bands).filter(|band| coded(*band).count() > 0);
        let used: Vec<usize> = used.collect();
        for (band, flag) in used.iter().zip(mid_side_bands(reader, used.len() as u8)?) {
            ms_flags[*band] = flag;
        }
    }

    let mut scfi = vec![[0; 2]; bands];
    for (band, scfi) in scfi.iter_mut().enumerate() {
        let channels = coded(band).count() as u8;
        if channels > 0 {
            let both = decode_sv8_scfi(reader, channels)?;
            *scfi = match channels {
                2 => [both.left, both.right],
                _ => [both.left; 2],
            };
        }
    }
    let mut granule_scf = vec![[[0; 3]; 2]; bands];
    for (band, scales) in granule_scf.iter_mut().enumerate() {
        for channel in coded(band) {
            let last = &mut before.scales[channel][band];
            let (new, from) = (first || last.is_none(), last.unwrap_or(0));
            scales[channel] = decode_sv8_band_scf(reader, scfi[band][channel], new, from)?;
            *last = Some(scales[channel][2]);
        }
    }
    let mut levels = vec![[[0; 36]; 2]; bands];
    for (band, levels) in levels.iter_mut().enumerate() {
        for channel in coded(band) {
            decode_sv8_band_grounded(reader, res[band][channel], noise, &mut levels[channel])?;
        }
    }
    Ok(Sv8StereoFrameDecode {
        nbands: count,
        ms_flags,
        scfi,
        granule_scf,
        levels,
        res,
    })
}

/// Which of `count` bands are mid and side. That's how many, then their number among all the ways to
/// pick as many. For 16 out of 32, the original encoder writes that number in 30 whole bits. The
/// crate reads 29 and loses the packet (OxideAV/oxideav-musepack#7).
fn mid_side_bands(reader: &mut Sv7BitReader<'_>, count: u8) -> oxideav_musepack::Result<Vec<bool>> {
    let mut ahead = reader.clone();
    if count < 32 || decode_log_code(&mut ahead, 33)? != 16 {
        return decode_sv8_ms_flags(reader, count);
    }
    *reader = ahead;
    let mut number = u64::from(reader.read_bits(15)?) << 15;
    number |= u64::from(reader.read_bits(15)?);

    let ways =
        |of: u64, pick: u64| (0..pick).fold(1, |ways, at| ways * of.saturating_sub(at) / (at + 1));
    let mut pick = 16;
    let picked = (0..32).rev().map(|band| {
        let without = ways(band, pick);
        let picked = pick > 0 && number >= without;
        if picked {
            number -= without;
            pick -= 1;
        }
        picked
    });
    Ok(picked.collect())
}

pub struct MusepackDecoder {
    params: AudioCodecParameters,
    setup: Setup,
    channels: usize,
    scales: Sv7ScfMemory,
    before: Before,
    noise: CnsPrng,
    filters: [Synthesis; 2],
    out: AudioBuffer<f32>,
    spec: AudioSpec,
}

impl MusepackDecoder {
    pub fn try_new(params: &AudioCodecParameters, _: &AudioDecoderOptions) -> Result<Self> {
        let setup = params.extra_data.as_deref().and_then(Setup::read);
        let (Some(setup), Some(rate), Some(channels)) =
            (setup, params.sample_rate, params.channels.clone())
        else {
            return unsupported_error("musepack: incomplete codec parameters");
        };
        let spec = AudioSpec::new(rate, channels);
        if spec.channels().count() > 2 {
            return unsupported_error("musepack: channel count");
        }
        Ok(MusepackDecoder {
            params: params.clone(),
            setup,
            channels: spec.channels().count(),
            scales: Sv7ScfMemory::new(),
            before: Before::default(),
            noise: CnsPrng::new(),
            filters: [Synthesis::new(), Synthesis::new()],
            out: AudioBuffer::new(spec.clone(), 0),
            spec,
        })
    }

    fn decode_inner(&mut self, mut data: &[u8]) -> Result<()> {
        let mut parts = Vec::new();
        while let Some((part, rest)) = Part::read(data) {
            parts.push(part);
            data = rest;
        }
        let sound = parts.iter().filter(|part| !part.silent);
        let frames: u64 = sound.map(|part| u64::from(part.frames)).sum();
        if frames == 0 || frames > MAX_FRAMES || !data.is_empty() {
            return decode_error("musepack: malformed packet");
        }

        let len = (frames * FRAME) as usize;
        if self.out.capacity() < len {
            self.out = AudioBuffer::new(self.spec.clone(), len);
        }
        self.out.clear();
        self.out.render_uninit(Some(len));
        let mut at = 0;
        for part in &parts {
            self.decode_part(part, &mut at);
        }
        Ok(())
    }

    /// Fills the buffer from `at` on. A frame that makes no sense is silent, as are those behind it in
    /// the packet, whose place it doesn't tell.
    fn decode_part(&mut self, part: &Part<'_>, at: &mut usize) {
        if let Some(scales) = part.scales {
            self.scales = read_scales(scales);
        }
        self.before = Before::default();
        // Version 8 looks 16 bits ahead too.
        let padded = [part.data, &[0; 2]].concat();
        let mut reader = reader_at(&padded, part.bit).ok();
        for frame in 0..part.frames {
            let bands = reader.as_mut().and_then(|reader| self.bands(reader, part));
            if bands.is_none() {
                reader = None;
            }
            let bands = bands.unwrap_or_else(|| [zero_subband_matrix(), zero_subband_matrix()]);
            if part.silent && frame + 1 < part.frames {
                continue;
            }

            let mut samples = [0.0; FRAME as usize];
            for (channel, filter) in self.filters.iter_mut().enumerate().take(self.channels) {
                for (slot, out) in samples.as_chunks_mut::<BANDS>().0.iter_mut().enumerate() {
                    // From the scale of 16-bit samples to that of floats.
                    let bands = bands[channel]
                        .each_ref()
                        .map(|band| (band[slot] / 32_768.0) as f32);
                    filter.run(&bands, out);
                }
                if !part.silent
                    && let Some(plane) = self.out.plane_mut(channel)
                {
                    plane[*at..*at + samples.len()].copy_from_slice(&samples);
                }
            }
            if !part.silent {
                *at += samples.len();
            }
        }
    }

    /// The next frame's bands. `None` past the last one, or if it's damaged.
    fn bands(
        &mut self,
        reader: &mut Sv7BitReader<'_>,
        part: &Part<'_>,
    ) -> Option<StereoSubbandMatrix> {
        let left = reader.bits_remaining();
        let decoded = if self.setup.version == 7 {
            if part.bits == 0 {
                return None;
            }
            let frame = decode_sv7_stereo_frame(
                reader,
                self.setup.max_band,
                self.setup.mid_side,
                &mut self.scales,
                &mut self.noise,
            );
            frame
                .ok()
                .filter(|_| left - reader.bits_remaining() == u64::from(part.bits))
                .map(|frame| (frame.channels, frame.ms_flags))
        } else {
            // The bits that fill the last byte, and the 16 behind it.
            if left < 16 + 8 {
                return None;
            }
            let first = left == 8 * part.data.len() as u64 + 16;
            let frame = read_eight(reader, self.setup, first, &mut self.before, &mut self.noise);
            let bands = |frame| Some((reconstruct_sv8_stereo_frame(&frame).ok()?, frame.ms_flags));
            frame.ok().and_then(bands)
        };
        let Some((mut bands, flags)) = decoded else {
            log::debug!("musepack: a damaged frame");
            return None;
        };
        undo_ms_stereo_pinned(&mut bands, &flags).ok()?;
        Some(bands)
    }
}

impl AudioDecoder for MusepackDecoder {
    fn reset(&mut self) {
        self.filters.iter_mut().for_each(Synthesis::reset);
        self.scales.reset();
        self.out.clear();
    }

    fn codec_info(&self) -> &CodecInfo {
        &Self::supported_codecs().first().unwrap().info
    }

    fn codec_params(&self) -> &AudioCodecParameters {
        &self.params
    }

    fn decode_ref(&mut self, packet: &PacketRef<'_>) -> Result<GenericAudioBufferRef<'_>> {
        if let Err(e) = self.decode_inner(packet.data) {
            self.out.clear();
            return Err(e);
        }
        let (start, end) = (packet.trim_start.get(), packet.trim_end.get());
        self.out.trim(start as usize, end as usize);
        Ok(self.out.as_generic_audio_buffer_ref())
    }

    fn finalize(&mut self) -> FinalizeResult {
        Default::default()
    }

    fn last_decoded(&self) -> GenericAudioBufferRef<'_> {
        self.out.as_generic_audio_buffer_ref()
    }
}

impl RegisterableAudioDecoder for MusepackDecoder {
    fn try_registry_new(
        params: &AudioCodecParameters,
        opts: &AudioDecoderOptions,
    ) -> Result<Box<dyn AudioDecoder>>
    where
        Self: Sized,
    {
        Ok(Box::new(MusepackDecoder::try_new(params, opts)?))
    }

    fn supported_codecs() -> &'static [SupportedAudioCodec] {
        use symphonia::core as symphonia_core;
        &[support_audio_codec!(
            CODEC_ID_MUSEPACK,
            "musepack",
            "Musepack"
        )]
    }
}

#[cfg(test)]
#[path = "musepack_tests.rs"]
mod tests;
