use std::cell::Cell;
use std::path::Path;
use std::sync::OnceLock;

use symphonia::core::codecs::audio::AudioCodecParameters;
use symphonia::core::codecs::audio::well_known::{
    CODEC_ID_AAC, CODEC_ID_MP3, CODEC_ID_OPUS, CODEC_ID_VORBIS,
};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::{FourCc, Tier};
use symphonia::core::errors::{Result, unsupported_error};
use symphonia::core::formats::probe::{
    Hint, Probe, ProbeFormatData, ProbeableFormat, Score, Scoreable,
};
use symphonia::core::formats::{
    FormatId, FormatInfo, FormatOptions, FormatReader, MediaInfo, SeekMode, SeekTo, SeekedTo, Track,
};
use symphonia::core::io::{MediaSource, MediaSourceStream, ReadBytes, ScopedStream, SeekBuffered};
use symphonia::core::meta::{Metadata, MetadataOptions};
use symphonia::core::packet::Packet;
use symphonia::core::support_format;
use symphonia::default::meta::Id3v2Reader;

use crate::ape::ApeReader;
use crate::musepack::MusepackReader;
use crate::wave_mp3::WaveMp3Reader;
use crate::wavpack::WavPackReader;

/// Every open goes through this, so a container rox adds is read by playback, the analysis and
/// the fingerprint alike. `extension` is empty when nothing names one.
pub fn open<'s>(
    extension: &str,
    mut source: MediaSourceStream<'s>,
) -> Result<Box<dyn FormatReader + 's>> {
    let mut hint = Hint::new();
    if !extension.is_empty() {
        hint.with_extension(extension);
    }
    let probe = if extension.eq_ignore_ascii_case("ape") {
        ape_probe()
    } else if extension.eq_ignore_ascii_case("mpc") {
        musepack_probe()
    } else if extension.eq_ignore_ascii_case("wv") || crate::wavpack::starts(&mut source) {
        wavpack_probe()
    } else if extension.is_empty() {
        FRONT.set(tag_len(&mut source));
        nameless_probe()
    } else {
        probe()
    };
    probe.probe(
        &hint,
        source,
        FormatOptions::default(),
        MetadataOptions::default(),
    )
}

/// [`open`]'s `extension` for a file.
pub fn extension(path: &Path) -> &str {
    path.extension().and_then(|ext| ext.to_str()).unwrap_or("")
}

fn probe() -> &'static Probe {
    static PROBE: OnceLock<Probe> = OnceLock::new();
    PROBE.get_or_init(every_format)
}

fn every_format() -> Probe {
    let mut probe = Probe::default();
    symphonia::default::register_enabled_formats(&mut probe);
    probe.register_format::<ApeReader<'_>>();
    probe.register_format::<MusepackReader<'_>>();
    probe.register_format::<WavPackReader<'_>>();
    // Ahead of the WAV reader, which takes every WAV file and then turns these down.
    probe.register_format_at_tier::<WaveMp3Reader<'_>>(Tier::Preferred);
    probe
}

fn nameless_probe() -> &'static Probe {
    static PROBE: OnceLock<Probe> = OnceLock::new();
    PROBE.get_or_init(|| {
        let mut probe = every_format();
        probe.register_format_at_tier::<Buried>(Tier::Preferred);
        probe
    })
}

thread_local! {
    /// Where the file of the stream being probed starts, for `Buried`, which only sees the stream.
    static FRONT: Cell<u64> = const { Cell::new(0) };
}

/// How long the ID3v2 tag in front of a stream is.
fn tag_len(source: &mut MediaSourceStream<'_>) -> u64 {
    let start = source.pos();
    let mut head = [0; 10];
    source.ensure_seekback_buffer(head.len());
    let read = source.read_buf_exact(&mut head);
    source.seek_buffered(start);
    match (read, head) {
        (Ok(()), [b'I', b'D', b'3', _, _, flags, size @ ..]) => {
            let size = (size.iter()).fold(0, |size, byte| size << 7 | u64::from(byte & 0x7f));
            start + size + if flags & 0x10 != 0 { 20 } else { 10 }
        }
        _ => start,
    }
}

/// The header of a WAV, an AIFF or a CAF inside something else. The formats above keep the one of
/// the file they were made from, behind a header of their own, and with that destroyed nothing else
/// tells what they are. It describes a longer file than the one it's in, so past the start of a
/// stream and the tag there it only counts if it ends where the stream does. Refusing it here also
/// stops the probe, which would go on through compressed audio until something looked like a frame
/// of MP3.
enum Buried {}

impl Scoreable for Buried {
    fn score(mut src: ScopedStream<&mut MediaSourceStream<'_>>) -> Result<Score> {
        let (at, len) = (src.inner().pos(), src.inner().byte_len());
        let magic = src.read_quad_bytes()?;
        let size = src.read_quad_bytes()?;
        let size = match (&magic, &src.read_quad_bytes()?) {
            (b"RIFF", b"WAVE") => Some(u32::from_le_bytes(size)),
            (b"FORM", b"AIFF" | b"AIFC") => Some(u32::from_be_bytes(size)),
            // It doesn't say.
            (b"caff", _) if size == [0, 1, 0, 0] => None,
            _ => return Ok(Score::Unsupported),
        };
        let left = size.and_then(|size| len?.checked_sub(at + 8 + u64::from(size)));
        // An ID3v1 tag can follow.
        let whole = left.is_some_and(|left| left <= 128);
        Ok(match at > FRONT.get() && !whole {
            true => Score::Supported(255),
            false => Score::Unsupported,
        })
    }
}

impl<'s> ProbeableFormat<'s> for Buried {
    fn try_probe_new(
        _: MediaSourceStream<'s>,
        _: FormatOptions,
    ) -> Result<Box<dyn FormatReader + 's>> {
        unsupported_error("a damaged file, made from the WAV, AIFF or CAF whose header is left")
    }

    fn probe_data() -> &'static [ProbeFormatData] {
        // The macro names `symphonia_core`; rox only depends on the facade.
        use symphonia::core as symphonia_core;
        const INFO: FormatInfo = FormatInfo {
            format: FormatId::new(FourCc::new(*b"none")),
            short_name: "none",
            long_name: "Damaged file",
        };
        &[support_format!(
            INFO,
            &[],
            &[],
            &[b"RIFF", b"FORM", b"caff"]
        )]
    }
}

/// The probe asks for a reader, but there is never one.
impl FormatReader for Buried {
    fn format_info(&self) -> &FormatInfo {
        match *self {}
    }

    fn media_info(&self) -> &MediaInfo {
        match *self {}
    }

    fn metadata(&mut self) -> Metadata<'_> {
        match *self {}
    }

    fn seek(&mut self, _: SeekMode, _: SeekTo) -> Result<SeekedTo> {
        match *self {}
    }

    fn tracks(&self) -> &[Track] {
        match *self {}
    }

    fn next_packet(&mut self) -> Result<Option<Packet>> {
        match *self {}
    }

    fn into_inner<'s>(self: Box<Self>) -> MediaSourceStream<'s>
    where
        Self: 's,
    {
        match *self {}
    }
}

/// The probe walks past what no reader takes, and WavPack keeps the header of the file it was made
/// from in its first block. With that block damaged, the WAV reader would play the rest as noise.
fn wavpack_probe() -> &'static Probe {
    static PROBE: OnceLock<Probe> = OnceLock::new();
    PROBE.get_or_init(|| {
        let mut probe = Probe::default();
        probe.register_format::<WavPackReader<'_>>();
        probe
    })
}

/// The same goes for Monkey's Audio, where a tag can come first.
fn ape_probe() -> &'static Probe {
    static PROBE: OnceLock<Probe> = OnceLock::new();
    PROBE.get_or_init(|| {
        let mut probe = Probe::default();
        probe.register_format::<ApeReader<'_>>();
        probe.register_metadata::<Id3v2Reader<'_>>();
        probe
    })
}

/// An MP3 reader finds something to play in any noise.
fn musepack_probe() -> &'static Probe {
    static PROBE: OnceLock<Probe> = OnceLock::new();
    PROBE.get_or_init(|| {
        let mut probe = Probe::default();
        probe.register_format::<MusepackReader<'_>>();
        probe.register_metadata::<Id3v2Reader<'_>>();
        probe
    })
}

pub fn registry() -> &'static CodecRegistry {
    static REGISTRY: OnceLock<CodecRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut reg = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut reg);
        reg.register_audio_decoder::<crate::ape::ApeDecoder>();
        reg.register_audio_decoder::<crate::musepack::MusepackDecoder>();
        reg.register_audio_decoder::<crate::opus::OpusDecoder>();
        reg.register_audio_decoder::<crate::wavpack::WavPackDecoder>();
        reg
    })
}

/// MP3 frames draw on up to 255 bytes of the ones before them, which is a quarter second of an
/// 8 kbps file.
const MP3_LEAD_SECS: f64 = 0.4;

/// RFC 7845 asks for 80 ms, which still left samples off by up to 0.08 on real music. By half a
/// second they matched a straight decode.
const OPUS_LEAD_SECS: f64 = 0.6;

const AAC_LEAD_FRAMES: f64 = 2048.0;

/// Vorbis's longest block.
const VORBIS_LEAD_FRAMES: f64 = 8192.0;

/// Past the end of a Matroska file's first cluster. Muxers start a new one every five seconds.
const CLUSTER_SECS: f64 = 6.0;

/// Where a reader has to come down for what's decoded from a frame on to be what a decode from
/// the start gives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LeadIn {
    secs: f64,
    /// The earliest time the reader takes. Under zero where the encoder's delay is.
    earliest: f64,
    pub matroska: bool,
    /// What the decoder drops off the front of the stream.
    dropped: f64,
    /// The first packet's timestamp.
    first_stamp: f64,
}

impl LeadIn {
    pub fn of(params: &AudioCodecParameters, delay: u32, rate: u32, matroska: bool) -> LeadIn {
        let rate = f64::from(rate.max(1));
        let plain = LeadIn {
            matroska,
            ..LeadIn::default()
        };

        match params.codec {
            CODEC_ID_MP3 => LeadIn {
                secs: MP3_LEAD_SECS,
                earliest: -f64::from(delay.saturating_sub(1)) / rate,
                ..plain
            },

            CODEC_ID_AAC => LeadIn {
                secs: AAC_LEAD_FRAMES / rate,
                ..plain
            },

            CODEC_ID_VORBIS => LeadIn {
                secs: VORBIS_LEAD_FRAMES / rate,
                ..plain
            },

            CODEC_ID_OPUS => LeadIn {
                secs: OPUS_LEAD_SECS,
                dropped: crate::opus::pre_skip(params) as f64 / rate,
                ..plain
            },

            _ => plain,
        }
    }

    pub fn first_stamped(&mut self, stamp: f64) {
        self.first_stamp = stamp;
    }

    /// Symphonia 0.6 counts a Matroska cluster found through the cues from zero, so a time inside the
    /// first cluster's length can match in a later one. Those are read from the start.
    pub fn from_the_start(&self, secs: f64) -> bool {
        self.matroska && secs < CLUSTER_SECS
    }

    /// Where to come down for audio at `secs`.
    pub fn before(&self, secs: f64) -> f64 {
        secs - self.secs
    }

    /// The time to ask the reader for.
    pub fn stamp(&self, secs: f64) -> f64 {
        match secs <= 0.0 {
            true => self.earliest,
            false => secs + self.ahead(),
        }
    }

    /// Where in the audio a timestamp is.
    pub fn heard(&self, stamp: f64) -> f64 {
        (stamp - self.ahead()).max(0.0)
    }

    fn ahead(&self) -> f64 {
        self.dropped + self.first_stamp
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use symphonia::core::codecs::audio::well_known::{CODEC_ID_FLAC, CODEC_ID_OPUS};
    use symphonia::core::io::MediaSourceStream;

    use crate::wavpack::tests::bytes;

    #[test]
    fn the_registry_holds_opus_beside_the_built_in_codecs() {
        let reg = super::registry();
        assert!(
            reg.get_audio_decoder(CODEC_ID_OPUS).is_some(),
            "the whole reason this registry exists"
        );
        assert!(
            reg.get_audio_decoder(CODEC_ID_FLAC).is_some(),
            "and symphonia's own codecs are still there"
        );
    }

    /// A WAV and an AIFF of 100 frames, and what their readers go by.
    fn files() -> [(&'static str, Vec<u8>); 2] {
        let audio = [0; 200];
        let wav = [
            &b"RIFF\xec\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0"[..],
            &[0x40, 0x1f, 0, 0, 0x80, 0x3e, 0, 0, 2, 0, 16, 0],
            b"data\xc8\0\0\0",
            &audio,
        ];
        let aiff = [
            &b"FORM\0\0\0\xf6AIFFCOMM\0\0\0\x12\0\x01\0\0\0\x64\0\x10"[..],
            &[0x40, 0x0b, 0xfa, 0, 0, 0, 0, 0, 0, 0],
            b"SSND\0\0\0\xd0\0\0\0\0\0\0\0\0",
            &audio,
        ];
        [("wave", wav.concat()), ("aiff", aiff.concat())]
    }

    fn opened(extension: &str, bytes: &[u8]) -> Option<&'static str> {
        let source = Box::new(Cursor::new(bytes.to_vec()));
        let source = MediaSourceStream::new(source, Default::default());
        let format = super::open(extension, source).ok()?;
        Some(format.format_info().short_name)
    }

    #[test]
    fn a_wav_with_something_in_front_opens_as_long_as_it_is_whole() {
        let id3v2 = [&b"ID3\x04\0\0\0\0\x01\0"[..], &[0; 128]].concat();
        let id3v1 = [&b"TAG"[..], &[0; 125]].concat();
        for (name, file) in files() {
            for front in [&b""[..], b"\0", &[b'x'; 200], &id3v2] {
                for behind in [&b""[..], &id3v1] {
                    let bytes = [front, &file, behind].concat();
                    assert_eq!(opened("", &bytes), Some(name));
                }
            }
        }
        // Right behind a tag nothing has to be whole: a stream can't say how long it will be.
        let [(_, wav), (_, aiff)] = files();
        let mut endless = wav.clone();
        endless[4..8].fill(0xff);
        for (name, file) in [
            ("wave", &wav[..wav.len() - 50]),
            ("wave", &endless),
            ("wave", &[&wav[..], &[0; 300]].concat()),
            ("aiff", &[&aiff[..], &[0; 300]].concat()),
        ] {
            assert_eq!(opened("", &[&id3v2, file].concat()), Some(name));
        }
        // One cut short is still one, as is one that something names.
        let (name, file) = &files()[0];
        let cut = &file[..file.len() - 50];
        assert_eq!(opened("", cut), Some(*name));
        assert_eq!(opened("wav", &[b"xx", cut].concat()), Some(*name));
    }

    #[test]
    fn the_header_a_damaged_file_was_made_from_is_not_taken_for_its_own() {
        let caf = b"caff\0\x01\0\0desc\0\0\0\0\0\0\0\x20".to_vec();
        for (_, file) in files().into_iter().chain([("caf", caf)]) {
            for front in [32, 36, 76, 5_000] {
                // Less audio than it says, then a cover.
                let packed = [&[0x55; 100][..], &[0; 3_000]].concat();
                let kept = &file[..file.len().min(60)];
                let bytes = [&vec![0x55; front][..], kept, &packed].concat();
                assert_eq!(opened("", &bytes), None, "{front}");
            }
        }
    }

    /// Whatever is left of it.
    #[test]
    fn a_wavpack_stream_with_its_start_destroyed_is_never_a_wav() {
        let whole = bytes("triangles-16.wv");
        let riff = whole.windows(4).position(|magic| magic == b"RIFF").unwrap();
        for from in 0..riff {
            for fill in [0, 0x55, 0xff] {
                let mut bad = whole.clone();
                bad[from..riff].fill(fill);
                assert!(matches!(opened("", &bad), Some("wavpack") | None), "{from}");
            }
        }
    }
}
