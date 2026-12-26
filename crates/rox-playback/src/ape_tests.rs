use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use symphonia::core::audio::{Channels, Position};

use super::*;
use crate::wavpack::tests::{Decoder, Reader, bytes, next, open_as, params, path, play, triangles};

const FILES: [&str; 10] = [
    "triangles-16.ape",
    "triangles-24-surround.ape",
    "triangles-float.ape",
    "triangles-old.ape",
    "triangles-mono.ape",
    "triangles-32.ape",
    "triangles-4.ape",
    "triangles-8.ape",
    "triangles-quiet.ape",
    "squares-24.ape",
];

/// How many blocks a frame of the first file holds, and of the mono one.
const FRAME: usize = 73_728;

fn open(bytes: Vec<u8>) -> Result<(Reader, Decoder)> {
    open_as("ape", bytes)
}

fn decode(bytes: Vec<u8>) -> Vec<i32> {
    play(open(bytes).unwrap())
}

/// An empty ID3v2 tag of that many bytes behind its header.
fn id3v2(len: usize) -> Vec<u8> {
    let size = [21, 14, 7, 0].map(|shift| (len >> shift & 0x7f) as u8);
    let mut tag = [b"ID3\x04\0\0", &size[..]].concat();
    tag.resize(10 + len, 0);
    tag
}

fn info(file: &[u8]) -> Info {
    Info::read(&mut Cursor::new(file)).unwrap()
}

#[test]
fn a_file_decodes_to_the_samples_it_was_made_from() {
    let [
        stereo,
        surround,
        float,
        old,
        mono,
        deep,
        four,
        eight,
        quiet,
        squares,
    ] = FILES.map(|name| decode(bytes(name)));
    let waves =
        |blocks, channels, bits| triangles(blocks, channels, bits).map(move |s| s << (32 - bits));

    assert!(stereo.into_iter().eq(waves(80_000, 2, 16)));
    assert!(surround.into_iter().eq(waves(2_400, 6, 24)));
    assert!(old.into_iter().eq(waves(6_000, 2, 16)));
    assert!(mono.into_iter().eq(waves(160_000, 1, 8)));
    assert!(deep.into_iter().eq(waves(6_000, 2, 32)));
    assert!(four.into_iter().eq(waves(1_000, 4, 16)));
    assert!(eight.into_iter().eq(waves(800, 8, 24)));
    let sides = waves(76_000, 1, 16).skip(FRAME).flat_map(|s| [s, s]);
    assert!(quiet[..FRAME * 2].iter().all(|s| *s == 0));
    assert!(quiet[FRAME * 2..].iter().copied().eq(sides));
    let floats = triangles(6_000, 2, 24).map(|s| (s as f32 / 8_388_608.0).to_bits() as i32);
    assert!(float.into_iter().eq(floats));
    let square = |block: usize| [7_500_000, -7_500_000][block / 5 % 2] << 8;
    assert!(squares.into_iter().eq((0..6_000usize).map(square)));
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
    let front = Position::FRONT_LEFT | Position::FRONT_RIGHT;
    let rest = Position::FRONT_CENTER | Position::LFE1 | Position::REAR_LEFT | Position::REAR_RIGHT;
    let stereo = Channels::Positioned(front);
    let surround = Channels::Positioned(front | rest);

    let [
        cd,
        high,
        float,
        old,
        mono,
        deep,
        four,
        eight,
        quiet,
        squares,
    ] = FILES.map(facts);
    assert_eq!(cd, (44_100, 16, stereo.clone(), 80_000));
    assert_eq!(high, (48_000, 24, surround, 2_400));
    assert_eq!(float, (44_100, 32, stereo.clone(), 6_000));
    assert_eq!(old, (44_100, 16, stereo.clone(), 6_000));
    let one = Channels::Positioned(Position::FRONT_LEFT);
    assert_eq!(mono, (8_000, 8, one.clone(), 160_000));
    assert_eq!(deep, (96_000, 32, stereo.clone(), 6_000));
    assert_eq!(quiet, (44_100, 16, stereo, 76_000));
    assert_eq!(
        (four.0, four.1, four.2.count(), four.3),
        (44_100, 16, 4, 1_000)
    );
    assert_eq!(
        (eight.0, eight.1, eight.2.count(), eight.3),
        (48_000, 24, 8, 800)
    );
    assert_eq!(squares, (44_100, 24, one, 6_000));
}

#[test]
fn a_seek_lands_on_the_block_or_on_its_slice() {
    for name in FILES {
        let whole = decode(bytes(name));
        let (mut format, mut decoder) = open(bytes(name)).unwrap();
        let channels = params(&format).channels.unwrap().count();
        let blocks = whole.len() / channels;

        // Backwards too, and either side of where slices and frames meet.
        let edges = [4_095, 4_096, FRAME - 1, FRAME, FRAME + 1, 0, blocks - 1];
        let targets = (0..blocks).step_by(9_973).chain(edges);
        for target in targets.filter(|target| *target < blocks) {
            for mode in [SeekMode::Accurate, SeekMode::Coarse] {
                let to = SeekTo::Timestamp {
                    ts: Timestamp::from(target as i64),
                    track_id: 0,
                };
                let landed = format.seek(mode, to).unwrap().actual_ts.get() as usize;
                decoder.reset();

                let mut at = landed;
                assert!(at == target || mode == SeekMode::Coarse, "{name}: {target}");
                assert!(target - at < SLICE as usize, "{name}: {target}");
                // Over the end of the frame, when there is one.
                for _ in 0..4 {
                    let Some((pts, samples)) = next(&mut format, &mut decoder) else {
                        break;
                    };
                    assert_eq!(pts, at);
                    let end = at + samples.len() / channels;
                    assert!(samples == whole[at * channels..end * channels]);
                    at = end;
                }
            }
        }

        let past = SeekTo::Timestamp {
            ts: Timestamp::from(blocks as i64 + 1),
            track_id: 0,
        };
        assert!(format.seek(SeekMode::Accurate, past).is_err(), "{name}");
    }
}

/// A file on a disk that can stop answering, or behind a server that only sends it whole.
pub(crate) struct Stalling {
    file: Cursor<Vec<u8>>,
    stalled: Arc<AtomicBool>,
    seekable: bool,
}

impl Stalling {
    fn open(name: &str, front: &[u8], seekable: bool) -> (Box<dyn FormatReader>, Arc<AtomicBool>) {
        Stalling::open_as("ape", [front, &bytes(name)].concat(), seekable)
    }

    pub(crate) fn open_as(
        extension: &str,
        file: Vec<u8>,
        seekable: bool,
    ) -> (Box<dyn FormatReader>, Arc<AtomicBool>) {
        let stalled = Arc::new(AtomicBool::new(false));
        let source = Stalling {
            file: Cursor::new(file),
            stalled: Arc::clone(&stalled),
            seekable,
        };
        let source = MediaSourceStream::new(Box::new(source), Default::default());
        (crate::codecs::open(extension, source).unwrap(), stalled)
    }
}

impl Read for Stalling {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        match self.stalled.load(Ordering::Relaxed) {
            true => Err(std::io::ErrorKind::TimedOut.into()),
            false => self.file.read(out),
        }
    }
}

impl Seek for Stalling {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        assert!(self.seekable);
        self.file.seek(to)
    }
}

impl MediaSource for Stalling {
    fn is_seekable(&self) -> bool {
        self.seekable
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.file.get_ref().len() as u64)
    }
}

#[test]
fn a_stream_that_cannot_seek_plays_from_start_to_end() {
    for name in FILES {
        for front in [&b""[..], &id3v2(200_000)] {
            let (mut format, _) = Stalling::open(name, front, false);
            let (_, mut decoder) = open(bytes(name)).unwrap();
            let mut got = Vec::new();
            while let Some((_, samples)) = next(&mut format, &mut decoder) {
                got.extend(samples);
            }
            assert!(got == decode(bytes(name)), "{name}");
            let to = SeekTo::Timestamp {
                ts: Timestamp::from(0),
                track_id: 0,
            };
            assert!(format.seek(SeekMode::Accurate, to).is_err());
        }
    }
}

/// The player can call off a seek that waits on the disk, but not a packet.
#[test]
fn a_seek_reads_all_that_the_packet_behind_it_needs() {
    let whole = decode(bytes("triangles-16.ape"));
    let (mut format, stalled) = Stalling::open("triangles-16.ape", b"", true);
    let (_, mut decoder) = open(bytes("triangles-16.ape")).unwrap();
    let seek = |format: &mut Box<dyn FormatReader>, block: usize| {
        let ts = Timestamp::from(block as i64);
        format.seek(SeekMode::Accurate, SeekTo::Timestamp { ts, track_id: 0 })
    };
    let (_, first) = next(&mut format, &mut decoder).unwrap();
    assert!(first == whole[..first.len()]);

    stalled.store(true, Ordering::Relaxed);
    assert!(seek(&mut format, FRAME).is_err());
    stalled.store(false, Ordering::Relaxed);
    let (at, second) = next(&mut format, &mut decoder).unwrap();
    assert_eq!(at, SLICE as usize, "a seek that failed moves nothing");
    assert!(second == whole[at * 2..][..second.len()]);

    seek(&mut format, FRAME).unwrap();
    decoder.reset();
    stalled.store(true, Ordering::Relaxed);
    let (at, behind) = next(&mut format, &mut decoder).unwrap();
    assert_eq!(at, FRAME);
    assert!(behind == whole[at * 2..][..behind.len()]);
}

#[test]
fn a_frame_that_cannot_be_read_ahead_takes_nothing_from_the_one_that_plays() {
    let whole = decode(bytes("triangles-mono.ape"));
    let (mut format, stalled) = Stalling::open("triangles-mono.ape", b"", true);
    let (_, mut decoder) = open(bytes("triangles-mono.ape")).unwrap();
    let mut got = next(&mut format, &mut decoder).unwrap().1;
    stalled.store(true, Ordering::Relaxed);
    while got.len() < FRAME {
        got.extend(next(&mut format, &mut decoder).unwrap().1);
    }
    assert!(got == whole[..FRAME]);
    assert!(format.next_packet().is_err(), "its turn has come");

    stalled.store(false, Ordering::Relaxed);
    while let Some((_, samples)) = next(&mut format, &mut decoder) {
        got.extend(samples);
    }
    assert!(got == whole);
}

#[test]
fn a_seek_keeps_what_is_decoded_of_a_frame() {
    let source = Cursor::new(bytes("triangles-16.ape"));
    let source = MediaSourceStream::new(Box::new(source), Default::default());
    let mut format = ApeReader::try_new(source, Default::default()).unwrap();
    let params = codec_params(&format.info.format);
    let mut decoder = ApeDecoder::try_new(&params, &Default::default()).unwrap();
    decoder.eager = true;

    // How much of the frame a packet leaves decoded.
    let mut land = |block: usize| {
        let ts = Timestamp::from(block as i64);
        let to = SeekTo::Timestamp { ts, track_id: 0 };
        format.seek(SeekMode::Accurate, to).unwrap();
        decoder.reset();
        decoder
            .decode(&format.next_packet().unwrap().unwrap())
            .unwrap();
        (decoder.now.index, decoder.now.frame.done())
    };
    let near = 0..FRAME / 2;
    assert!(near.contains(&land(0).1));
    assert!(!near.contains(&land(60_000).1));
    assert!(!near.contains(&land(1_000).1));
    assert_eq!(land(FRAME).0, Some(1));
    let (frame, done) = land(1_000);
    assert!(frame == Some(0) && !near.contains(&done));
}

#[test]
fn the_player_plays_it_and_seeks_in_it() {
    let file = rox_library::locator::Locator::Local(path("triangles-16.ape"));
    let play = |from| crate::engine::decode_window(&file, from, 44_100, 1_000_000).unwrap();

    let whole = play(0.0);
    assert_eq!(whole.len(), 80_000 * 2);
    let source = triangles(80_000, 2, 16).map(|s| s as f32 / 32_768.0);
    assert!(whole.iter().zip(source).all(|(a, b)| (a - b).abs() < 1e-6));
    assert!(play(1.5) == whole[66_150 * 2..], "a second and a half in");
}

/// Done at once, decoding it would empty the player's buffer, and reading it hold up a slow disk.
#[test]
fn the_next_frame_is_read_and_decoded_along_the_way() {
    for start in [0, FRAME / 2, FRAME - 1] {
        let source = Cursor::new(bytes("triangles-mono.ape"));
        let source = MediaSourceStream::new(Box::new(source), Default::default());
        let mut format = ApeReader::try_new(source, Default::default()).unwrap();
        let params = codec_params(&format.info.format);
        let mut decoder = ApeDecoder::try_new(&params, &Default::default()).unwrap();
        let ts = Timestamp::from(start as i64);
        let to = SeekTo::Timestamp { ts, track_id: 0 };
        format.seek(SeekMode::Accurate, to).unwrap();

        let len = format.info.frame(1).unwrap().len as usize;
        let (mut read, mut done) = (0, 0);
        for _ in start / SLICE as usize..FRAME / SLICE as usize {
            let packet = format.next_packet().unwrap().unwrap();
            decoder.decode(&packet).unwrap();
            let so_far = match format.unsent {
                1 => format.coming.len(),
                _ => len,
            };
            assert!((1..=len / 4).contains(&(so_far - read)) || read == len);
            read = so_far;
            let so_far = match decoder.ahead.index {
                Some(1) => decoder.ahead.frame.done(),
                _ => 0,
            };
            assert!(so_far - done <= FRAME / 4);
            done = so_far;
        }
        assert_eq!(done == FRAME, start < FRAME - 1, "ready if there was time");
    }
}

#[test]
fn only_a_first_frame_at_the_highest_level_plays_before_it_is_checked() {
    let eager = |name| {
        open(bytes(name)).map(|(format, _)| {
            let decoder = ApeDecoder::try_new(&params(&format), &Default::default());
            decoder.unwrap().eager
        })
    };
    assert!(eager("triangles-float.ape").unwrap());
    assert!(!eager("triangles-16.ape").unwrap());

    // Unless it takes the checksum to know what's in it.
    for (name, done) in [("triangles-float.ape", 4_096), ("squares-24.ape", 6_000)] {
        let file = bytes(name);
        let info = info(&file);
        let span = info.frame(0).unwrap();
        let mut held = Held::new(info.format);
        held.load(&Part {
            frame: 0,
            skip: span.skip,
            cut: span.cut,
            blocks: span.blocks,
            data: &file[span.offset as usize..][..span.len as usize],
        });
        held.play_to(4_096);
        assert_eq!(held.frame.done(), done, "{name}");
    }
}

#[test]
fn damage_in_a_frame_that_plays_before_it_is_checked_goes_quiet_early() {
    let mut file = bytes("triangles-16.ape");
    let second = info(&file).frame(1).unwrap().offset as usize;
    file[second - 5_000] ^= 0x55;
    let (mut format, _) = open(file).unwrap();
    let mut decoder = ApeDecoder::try_new(&params(&format), &Default::default()).unwrap();
    decoder.eager = true;

    let mut loud = 0;
    for packet in 0..FRAME / SLICE as usize {
        let next = format.next_packet().unwrap().unwrap();
        let mut samples: Vec<i32> = Vec::new();
        let decoded = decoder.decode(&next).unwrap();
        decoded.copy_to_vec_interleaved(&mut samples);
        if samples.iter().any(|sample| *sample != 0) {
            loud = packet;
        }
    }
    // About a quarter of the frame's eighteen packets.
    assert!((1..5).contains(&loud), "{loud}");
}

/// Each of them opens a file by itself.
#[test]
fn the_passes_over_a_library_read_it_too() {
    let file = path("triangles-mono.ape");
    let (rate, samples) = crate::analysis::decode_mono(&file, 8.192, 5.0, || true).unwrap();
    let wave: Vec<f32> = triangles(160_000, 1, 8).map(|s| s as f32 / 128.0).collect();
    assert_eq!(rate, 8_000);
    assert!(samples.len() >= 40_000 && wave[65_536..].starts_with(&samples));

    let measured = crate::analysis::measure(&file, || true, |_, _| {});
    let measured = measured.unwrap().unwrap();
    // Between samples a little more than on them.
    assert!((0.25..0.3).contains(&measured.peak.unwrap()));
    assert!(measured.gain_db().is_some());

    let print = crate::fingerprint::compute(&file, || true).unwrap();
    assert_eq!(print.duration_secs, Some(20));

    let lanes = crate::engine::decode_peaks(&file, 100).unwrap();
    assert_eq!(lanes.len(), 1);
    assert!(lanes[0].iter().all(|bin| bin.lo < -0.99 && bin.hi > 0.99));
}

#[test]
fn a_damaged_frame_plays_as_silence_and_the_rest_goes_on() {
    let good = bytes("triangles-16.ape");
    let whole = decode(good.clone());
    let second = info(&good).frame(1).unwrap().offset as usize;

    let mut first = good.clone();
    first[second - 5_000] ^= 0x55;
    let got = decode(first);
    assert_eq!(got.len(), whole.len());
    assert!(got[..FRAME * 2].iter().all(|s| *s == 0));
    assert!(got[FRAME * 2..] == whole[FRAME * 2..]);

    let mut last = good;
    last[second + 1_000] ^= 0x55;
    let got = decode(last);
    assert!(got[..FRAME * 2] == whole[..FRAME * 2]);
    assert!(got[FRAME * 2..].iter().all(|s| *s == 0));
}

/// It holds the header of the WAV it was made from, and what follows would play as noise.
#[test]
fn a_damaged_header_opens_as_nothing_else() {
    for name in FILES {
        for front in [Vec::new(), id3v2(256), id3v2(200_000)] {
            let whole = [&front[..], &bytes(name)].concat();
            let opens = |extension, bad: Vec<u8>| {
                let opened = open_as(extension, bad).ok()?;
                Some(opened.0.format_info().short_name)
            };
            assert_eq!(opens("", whole.clone()), Some("ape"), "{name}");
            for at in 0..60 {
                let mut bad = whole.clone();
                bad[front.len() + at] ^= 0x55;
                let mut worse = whole.clone();
                worse[front.len() + at..][..16].fill(0);
                for (extension, bad) in [("ape", &bad), ("", &bad), ("", &worse)] {
                    let found = opens(extension, bad.clone());
                    assert!(matches!(found, Some("ape") | None), "{name}: {at}");
                }
            }
            // Nothing is left of it here but the name, or not even that.
            let mut bad = whole;
            let riff = bad.windows(4).position(|magic| magic == b"RIFF");
            bad[front.len()..riff.unwrap_or(front.len() + 76)].fill(0);
            for extension in ["APE", ""] {
                assert_eq!(opens(extension, bad.clone()), None, "{name}");
            }
        }
    }

    // A WAV still opens as one, whatever is in front of it.
    let mut wav = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    for word in [
        8_000,
        16_000,
        0x0010_0002,
        u32::from_le_bytes(*b"data"),
        8,
        0,
        0,
    ] {
        wav.extend(word.to_le_bytes());
    }
    for front in [Vec::new(), vec![0; 1], vec![b'x'; 128], id3v2(256)] {
        for extension in ["wav", ""] {
            let format = open_as(extension, [front.clone(), wav.clone()].concat());
            assert_eq!(format.unwrap().0.format_info().short_name, "wave");
        }
    }
}

/// With that many seek elements, the bytes in front of the WAV's header are those of a WavPack
/// sub-block that keeps one.
#[test]
fn an_old_file_without_a_name_is_not_taken_for_wavpack() {
    let mut file = bytes("triangles-old.ape");
    let whole = decode(file.clone());
    file[36..40].copy_from_slice(&161u32.to_le_bytes());
    let table = 40 + 44;
    let first = u32::from_le_bytes(file[table..table + 4].try_into().unwrap());
    file[table..table + 4].copy_from_slice(&(first + 640).to_le_bytes());
    file.splice(table + 4..table + 4, [0; 640]);
    assert!(play(open_as("", file).unwrap()) == whole);
}

/// Matroska and the like have no place for what the reader tells the decoder.
#[test]
fn a_track_from_another_container_is_refused() {
    let (format, _) = open(bytes("triangles-16.ape")).unwrap();
    let mut params = params(&format).clone();
    assert!(ApeDecoder::try_new(&params, &Default::default()).is_ok());
    for extra in [None, Some(vec![]), Some(vec![0; 4]), Some(vec![1; 20])] {
        params.extra_data = extra.map(Vec::into_boxed_slice);
        assert!(ApeDecoder::try_new(&params, &Default::default()).is_err());
    }
}

#[test]
fn a_file_cut_short_plays_up_to_the_cut() {
    for name in FILES {
        let good = bytes(name);
        let whole = decode(good.clone());
        for cut in [good.len() - 1_000, good.len() / 2] {
            // The packets behind the cut are empty.
            let (mut format, mut decoder) = open(good[..cut].to_vec()).unwrap();
            let mut got = Vec::new();
            while let Some((_, samples)) = next(&mut format, &mut decoder) {
                got.extend(samples);
            }
            assert!(whole.starts_with(&got) && got.len() < whole.len(), "{name}");
            // Without its checksum, nothing tells how the last one was computed.
            assert!(
                got.len() > whole.len() / 5 || name == "squares-24.ape",
                "{name}"
            );
        }
        assert!(open(good[..40].to_vec()).is_err());
    }
}

#[test]
fn a_tag_around_the_audio_is_never_played() {
    for name in FILES {
        let good = bytes(name);
        let whole = decode(good.clone());
        let mut id3v1 = b"TAG".to_vec();
        id3v1.resize(128, 0);
        assert!(
            decode([&id3v2(256)[..], &good, &id3v1].concat()) == whole,
            "{name}"
        );
    }
}

#[test]
fn a_version_it_cannot_read_is_refused_by_name() {
    let mut ancient = bytes("triangles-16.ape");
    ancient[4..6].copy_from_slice(&3_920u16.to_le_bytes());
    let error = open(ancient).err().expect("3.92 is coded another way");
    assert!(error.to_string().contains("3.93"), "{error}");
}

#[test]
fn a_packet_that_makes_no_sense_is_an_error() {
    let (mut format, mut decoder) = open(bytes("triangles-16.ape")).unwrap();
    let first = format.next_packet().unwrap().unwrap();
    let second = format.next_packet().unwrap().unwrap();
    assert!(decoder.decode(&second).is_err(), "its frame never came");
    decoder.decode(&first).unwrap();
    decoder.decode(&second).unwrap();

    for len in 0..40 {
        let data = first.data[..len].to_vec().into_boxed_slice();
        let packet = Packet::new(0, first.pts, first.dur, data);
        decoder.reset();
        assert!(decoder.decode(&packet).is_err(), "{len} bytes");
    }
}
