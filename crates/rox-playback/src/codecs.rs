use std::path::Path;
use std::sync::OnceLock;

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
