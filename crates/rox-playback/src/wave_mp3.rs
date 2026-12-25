//! MP3 in a WAV envelope. Some rippers wrote one and named it `.mp3`. Symphonia's WAV reader
//! turns it down, so this steps over the envelope and hands what's inside to the MP3 reader.

use symphonia::core::errors::{Result, unsupported_error};
use symphonia::core::formats::probe::{ProbeFormatData, ProbeableFormat, Score, Scoreable};
use symphonia::core::formats::well_known::FORMAT_ID_WAVE;
use symphonia::core::formats::{
    FormatInfo, FormatOptions, FormatReader, MediaInfo, SeekMode, SeekTo, SeekedTo, Track,
};
use symphonia::core::io::{MediaSourceStream, ReadBytes, ScopedStream};
use symphonia::core::meta::{ChapterGroup, Metadata};
use symphonia::core::packet::Packet;
use symphonia::core::support_format;
use symphonia::default::formats::MpaReader;

const WAVE_FORMAT_MPEGLAYER3: u16 = 0x55;

/// The MP3 reader, past the envelope. Everything it answers is about the MP3.
pub struct WaveMp3Reader<'s>(MpaReader<'s>);

/// Leaves the reader at the first byte of the `data` chunk, if the `fmt ` chunk ahead of it says
/// it holds MP3.
fn enter(reader: &mut impl ReadBytes) -> Result<bool> {
    if reader.read_quad_bytes()? != *b"RIFF" {
        return Ok(false);
    }
    reader.ignore_bytes(4)?;
    if reader.read_quad_bytes()? != *b"WAVE" {
        return Ok(false);
    }

    let mut mp3 = false;
    loop {
        let id = reader.read_quad_bytes()?;
        let len = u64::from(reader.read_u32()?);
        let rest = match &id {
            b"data" => return Ok(mp3),
            b"fmt " if len >= 2 => {
                mp3 = reader.read_u16()? == WAVE_FORMAT_MPEGLAYER3;
                len - 2
            }
            _ => len,
        };

        // Chunks start on even offsets.
        reader.ignore_bytes(rest + len % 2)?;
    }
}

impl Scoreable for WaveMp3Reader<'_> {
    fn score(mut src: ScopedStream<&mut MediaSourceStream<'_>>) -> Result<Score> {
        // Running out of bytes here only means another reader takes the file.
        Ok(match enter(&mut src) {
            Ok(true) => Score::Supported(255),
            _ => Score::Unsupported,
        })
    }
}

impl<'s> ProbeableFormat<'s> for WaveMp3Reader<'_> {
    fn try_probe_new(
        mut mss: MediaSourceStream<'s>,
        opts: FormatOptions,
    ) -> Result<Box<dyn FormatReader + 's>> {
        if !enter(&mut mss)? {
            return unsupported_error("wave: not mp3");
        }
        Ok(Box::new(WaveMp3Reader(MpaReader::try_new(mss, opts)?)))
    }

    fn probe_data() -> &'static [ProbeFormatData] {
        // The macro names `symphonia_core`; rox only depends on the facade.
        use symphonia::core as symphonia_core;
        const INFO: FormatInfo = FormatInfo {
            format: FORMAT_ID_WAVE,
            short_name: "wave-mp3",
            long_name: "MP3 in a WAV envelope",
        };
        &[support_format!(INFO, &["wav"], &["audio/wav"], &[b"RIFF"])]
    }
}

impl FormatReader for WaveMp3Reader<'_> {
    fn format_info(&self) -> &FormatInfo {
        self.0.format_info()
    }

    fn media_info(&self) -> &MediaInfo {
        self.0.media_info()
    }

    fn chapters(&self) -> Option<&ChapterGroup> {
        self.0.chapters()
    }

    fn metadata(&mut self) -> Metadata<'_> {
        self.0.metadata()
    }

    fn tracks(&self) -> &[Track] {
        self.0.tracks()
    }

    fn next_packet(&mut self) -> Result<Option<Packet>> {
        self.0.next_packet()
    }

    fn seek(&mut self, mode: SeekMode, to: SeekTo) -> Result<SeekedTo> {
        self.0.seek(mode, to)
    }

    fn into_inner<'s>(self: Box<Self>) -> MediaSourceStream<'s>
    where
        Self: 's,
    {
        Box::new(self.0).into_inner()
    }
}

#[cfg(test)]
mod tests {
    use symphonia::core::units::Timestamp;

    use super::*;

    /// 128 kbit/s frames with nothing in them, which decode to silence.
    fn mp3(frames: usize) -> Vec<u8> {
        let mut frame = vec![0xFF, 0xFB, 0x90, 0x00];
        frame.resize(417, 0);
        frame.repeat(frames)
    }

    fn wave(code: u8, audio: &[u8]) -> Vec<u8> {
        let mut format = vec![code, 0, 2, 0];
        format.extend(44_100u32.to_le_bytes());
        format.extend(16_000u32.to_le_bytes());
        format.extend([4, 0, 16, 0]);
        if code != 1 {
            format.extend([12, 0]);
            format.extend([0; 12]);
        }

        // An odd length, so the next chunk starts one byte later.
        let mut out = b"WAVEjunk\x03\0\0\0abc\0".to_vec();
        for (id, body) in [(b"fmt ", &format[..]), (b"data", audio)] {
            out.extend(id);
            out.extend((body.len() as u32).to_le_bytes());
            out.extend(body);
        }
        [b"RIFF", &(out.len() as u32).to_le_bytes()[..], &out].concat()
    }

    fn open(bytes: &[u8]) -> Result<Box<dyn FormatReader>> {
        let source = Box::new(std::io::Cursor::new(bytes.to_vec()));
        crate::codecs::open("mp3", MediaSourceStream::new(source, Default::default()))
    }

    /// Each packet's timestamp and bytes, from `frame` on.
    fn packets(bytes: &[u8], frame: i64) -> Vec<(i64, Box<[u8]>)> {
        let mut format = open(bytes).unwrap();
        if frame > 0 {
            let ts = Timestamp::new(frame);
            let to = SeekTo::Timestamp { ts, track_id: 0 };
            format.seek(SeekMode::Accurate, to).unwrap();
        }
        let mut out = Vec::new();
        while let Some(packet) = format.next_packet().unwrap() {
            out.push((packet.pts.get(), packet.data));
        }
        out
    }

    #[test]
    fn it_plays_and_seeks_like_the_mp3_inside() {
        let audio = mp3(100);
        let bare = packets(&audio, 0);
        assert!(bare.len() >= 99, "{}", bare.len());

        let wrapped = wave(0x55, &audio);
        let tagged = [b"ID3\x04\0\0\0\0\0\x0a", &[0; 10][..], &wrapped].concat();
        for file in [wrapped, tagged] {
            assert_eq!(packets(&file, 0), bare);
            assert_eq!(packets(&file, 60_000), packets(&audio, 60_000));
        }
    }

    #[test]
    fn other_wav_files_keep_their_own_reader() {
        let samples = open(&wave(1, &[0; 64])).unwrap();
        assert_eq!(samples.format_info().short_name, "wave");
        assert!(
            open(&wave(0x31, &mp3(10))).is_err(),
            "GSM is still turned down"
        );
    }
}
