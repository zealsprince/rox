use std::path::Path;
use std::sync::OnceLock;

use symphonia::core::codecs::audio::AudioCodecParameters;
use symphonia::core::codecs::audio::well_known::{
    CODEC_ID_AAC, CODEC_ID_MP3, CODEC_ID_OPUS, CODEC_ID_VORBIS,
};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Result;
use symphonia::core::formats::probe::{Hint, Probe};
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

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
    let wavpack = extension.eq_ignore_ascii_case("wv") || crate::wavpack::starts(&mut source);
    let probe = match wavpack {
        true => wavpack_probe(),
        false => probe(),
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
    PROBE.get_or_init(|| {
        let mut probe = Probe::default();
        symphonia::default::register_enabled_formats(&mut probe);
        probe.register_format::<WavPackReader<'_>>();
        probe
    })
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

pub fn registry() -> &'static CodecRegistry {
    static REGISTRY: OnceLock<CodecRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut reg = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut reg);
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
    use symphonia::core::codecs::audio::well_known::{CODEC_ID_FLAC, CODEC_ID_OPUS};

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
}
