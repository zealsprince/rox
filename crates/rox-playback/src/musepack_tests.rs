use std::io::Cursor;
use std::sync::LazyLock;

use oxideav_musepack::sv7_file_decode::decode_sv7_file;
use oxideav_musepack::sv7_pcm_encode::encode_sv7_from_pcm_s16;
use oxideav_musepack::sv8_decode::decode_sv8_stream;
use oxideav_musepack::sv8_file_encode::encode_sv8_from_pcm_s16;
use symphonia::core::io::ReadOnlySource;

use super::*;
use crate::ape::tests::Stalling;
use crate::wavpack::tests::{Decoder, Reader, bytes, next, open_as, params, play, triangles};

/// Three seconds and a bit, over two packets of version 8.
const LEN: usize = 140_000;

/// The same waves in version 7 and version 8, and in version 8 with one channel. The encoders are
/// the crate's own.
static FILES: LazyLock<[Vec<u8>; 3]> = LazyLock::new(|| {
    // Louder, quieter, then silent, so that bands come and go.
    let loud = |at: usize| 4 - (at / 30_000 % 5) as i32;
    let waves = |channels: usize| -> Vec<i16> {
        let waves = triangles(LEN as i64, channels as i64, 16).enumerate();
        waves
            .map(|(at, wave)| (wave * loud(at / channels) / 4) as i16)
            .collect()
    };
    let old = encode_sv7_from_pcm_s16(&waves(2), 2, 0, &Default::default());
    let new = |channels| {
        encode_sv8_from_pcm_s16(&waves(channels), channels as u8, 0, &Default::default())
    };
    [
        old.unwrap().bytes,
        new(2).unwrap().bytes,
        new(1).unwrap().bytes,
    ]
});

fn open(bytes: Vec<u8>) -> Result<(Reader, Decoder)> {
    open_as("mpc", bytes)
}

fn floats(samples: Vec<i32>) -> Vec<f32> {
    samples.iter().map(|s| f32::from_bits(*s as u32)).collect()
}

fn decode(bytes: Vec<u8>) -> Vec<f32> {
    floats(play(open(bytes).unwrap()))
}

fn seek(format: &mut Reader, decoder: &mut Decoder, frame: usize) -> Result<SeekedTo> {
    let ts = Timestamp::from(frame as i64);
    decoder.reset();
    format.seek(SeekMode::Accurate, SeekTo::Timestamp { ts, track_id: 0 })
}

#[test]
fn a_file_decodes_as_the_crate_has_it_in_one_piece() {
    for (at, file) in FILES.iter().enumerate() {
        let want = match at {
            0 => decode_sv7_file(file).unwrap().pcm,
            _ => decode_sv8_stream(file).unwrap().pcm,
        };
        let got = decode(file.clone());
        assert_eq!(got.len(), want.len());
        let want = want.iter().map(|want| (want / 32_768.0) as f32);
        assert!(got.into_iter().eq(want), "{at}");
    }
}

#[test]
fn what_the_original_encoder_writes_plays() {
    let near = |name, source: Vec<i32>, most: f32| {
        let got = decode(bytes(name));
        assert_eq!(got.len(), source.len(), "{name}");
        let far = |(got, want): (&f32, &i32)| (got * 32_768.0 - *want as f32).abs();
        let worst = got.iter().zip(&source).map(far).fold(0.0, f32::max);
        assert!(worst < most, "{name}: {worst}");
    };
    let mut seed = 10u32;
    let noise = std::iter::repeat_with(|| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        i32::from((seed >> 16) as i16 >> 2)
    });
    near("noise-sv8.mpc", noise.take(1_500 * 2).collect(), 4.0);
    for name in ["triangles-sv7.mpc", "triangles-sv8.mpc"] {
        near(name, triangles(22_050, 2, 16).collect(), 100.0);
    }
}

#[test]
fn the_track_states_its_rate_layout_and_length() {
    for (file, channels) in FILES.iter().zip([2, 2, 1]) {
        for extension in ["mpc", ""] {
            let (format, _) = open_as(extension, file.clone()).unwrap();
            assert_eq!(format.format_info().short_name, "musepack");
            assert_eq!(format.tracks()[0].num_frames, Some(LEN as u64));
            let params = params(&format);
            assert_eq!(params.sample_rate, Some(44_100));
            assert_eq!(params.channels.unwrap().count(), channels);
        }
    }
}

/// To the bit, though the scales of a version 7 frame can go back to the start of the file.
#[test]
fn a_seek_lands_on_the_sample_with_what_plays_there_anyway() {
    for (file, channels) in FILES.iter().zip([2, 2, 1]) {
        let whole = decode(file.clone());
        let (mut format, mut decoder) = open(file.clone()).unwrap();
        for target in [
            LEN - 1,
            0,
            5,
            670,
            671,
            672,
            100_000,
            99_999,
            1_151,
            73_727,
            73_728,
        ] {
            let landed = seek(&mut format, &mut decoder, target).unwrap();
            assert_eq!(landed.actual_ts.get(), target as i64);
            let mut at = target;
            for _ in 0..3 {
                let Some((from, samples)) = next(&mut format, &mut decoder) else {
                    assert_eq!(at, LEN);
                    break;
                };
                assert_eq!(from, at);
                assert!(
                    whole[at * channels..].starts_with(&floats(samples.clone())),
                    "{target}"
                );
                at += samples.len() / channels;
            }
        }
        for beyond in [LEN + 1, i64::MAX as usize] {
            assert!(seek(&mut format, &mut decoder, beyond).is_err());
        }
        seek(&mut format, &mut decoder, LEN).unwrap();
        assert!(next(&mut format, &mut decoder).is_none());
    }
}

#[test]
fn a_stream_that_cannot_seek_plays_from_start_to_end() {
    for file in FILES.iter() {
        let source = Box::new(ReadOnlySource::new(Cursor::new(file.clone())));
        let source = MediaSourceStream::new(source, Default::default());
        let mut format = crate::codecs::open("mpc", source).unwrap();
        let registry = crate::codecs::registry();
        let decoder = registry.make_audio_decoder(&params(&format), &Default::default());
        let mut decoder = decoder.unwrap();
        assert!(seek(&mut format, &mut decoder, 5).is_err());
        assert!(floats(play((format, decoder))) == decode(file.clone()));
    }
}

#[test]
fn the_player_plays_it_and_seeks_in_it() {
    let dir = tempfile::tempdir().unwrap();
    for (at, file) in FILES.iter().enumerate().take(2) {
        let path = dir.path().join(format!("{at}.mpc"));
        std::fs::write(&path, file).unwrap();
        let file = rox_library::locator::Locator::Local(path);
        let play = |from| crate::engine::decode_window(&file, from, 44_100, 1_000_000).unwrap();
        let whole = play(0.0);
        assert_eq!(whole.len(), LEN * 2);
        assert!(play(1.5) == whole[66_150 * 2..], "a second and a half in");
    }
}

#[test]
fn a_damaged_frame_plays_as_silence_and_the_rest_goes_on() {
    let good = &FILES[0];
    let whole = decode(good.clone());
    let mut quiet = 0;
    for at in (good.len() / 3..good.len() / 2).step_by(997) {
        let mut bad = good.clone();
        bad[at] ^= 0x55;
        let (mut format, mut decoder) = open(bad).unwrap();
        let mut got = 0;
        while let Some((_, samples)) = next(&mut format, &mut decoder) {
            quiet += usize::from(samples.iter().skip(1_000).all(|s| *s == 0));
            got += samples.len();
        }
        assert!(got <= whole.len());
    }
    assert!(quiet > 0);
}

#[test]
fn damage_anywhere_is_never_worse_than_an_error() {
    for file in FILES.iter() {
        let every = (0..64).chain((64..file.len()).step_by(1_511));
        for (at, bits) in every.flat_map(|at| [(at, 0x55), (at, 0x80), (at, 0xff)]) {
            let mut bad = file[..file.len().min(20_000)].to_vec();
            let Some(byte) = bad.get_mut(at) else {
                break;
            };
            *byte ^= bits;
            let Ok((mut format, mut decoder)) = open(bad) else {
                continue;
            };
            let _ = seek(&mut format, &mut decoder, 50_000);
            for _ in 0..40 {
                let Ok(Some(packet)) = format.next_packet() else {
                    break;
                };
                let _ = decoder.decode(&packet);
            }
        }
    }
}

/// The bits the crate looks ahead for can be behind the end of the file.
#[test]
fn a_file_can_end_with_its_last_bit() {
    let file = bytes("triangles-sv7.mpc");
    let whole = decode(file.clone());
    for cut in 1..=16 {
        let got = decode(file[..file.len() - cut].to_vec());
        assert!(whole.len() - got.len() <= 2 * FRAME as usize, "{cut}");
        assert!(whole.starts_with(&got[..got.len() - 2_000]), "{cut}");
    }
}

/// A disk that stops answering isn't the end of a file.
#[test]
fn a_read_that_fails_is_an_error_and_the_next_one_goes_on() {
    for (at, file) in FILES.iter().enumerate() {
        let whole = decode(file.clone());
        let (mut format, stalled) = Stalling::open_as("mpc", file.clone(), true);
        let (_, mut decoder) = open(file.clone()).unwrap();
        stalled.store(true, std::sync::atomic::Ordering::Relaxed);
        // What the probe has read ahead still plays.
        let mut got = Vec::new();
        let error = loop {
            match format.next_packet() {
                Ok(Some(packet)) => got.push(packet),
                Ok(None) => panic!("taken for the end"),
                Err(e) => break e,
            }
        };
        assert!(matches!(error, Error::IoError(_)), "{error}");
        // The two packets of version 8 are known by then, and a seek to one reads nothing.
        assert_eq!(seek(&mut format, &mut decoder, LEN - 1).is_err(), at == 0);

        stalled.store(false, std::sync::atomic::Ordering::Relaxed);
        seek(&mut format, &mut decoder, 0).unwrap();
        assert!(floats(play((format, decoder))) == whole);
    }
}

#[test]
fn a_file_cut_short_plays_up_to_the_cut() {
    for file in FILES.iter() {
        let whole = decode(file.clone());
        let got = decode(file[..file.len() * 3 / 4].to_vec());
        assert!(!got.is_empty() && got.len() < whole.len());
        // A packet of version 7 is one frame, and the last can't tell that the next is missing.
        assert!(whole.starts_with(&got[..got.len() - 2_000]));
    }
}

/// The frame an encoder can add behind the last one isn't announced, and a tag there is not it.
#[test]
fn a_tag_around_the_audio_is_never_played() {
    let tag = |id: &[u8]| [id, &[0x5a; 300]].concat();
    for file in FILES.iter() {
        let whole = decode(file.clone());
        for behind in [tag(b"TAG"), tag(b"APETAGEX")] {
            assert!(decode([&file[..], &behind].concat()) == whole);
        }
        let front = [b"ID3\x04\0\0\0\0\x01\0", &[0; 128][..]].concat();
        for extension in ["mpc", ""] {
            let format = open_as(extension, [&front[..], file].concat()).unwrap();
            assert_eq!(format.0.format_info().short_name, "musepack");
            assert!(floats(play(format)) == whole);
        }
    }
}

#[test]
fn a_version_it_cannot_read_is_refused_by_name() {
    let mut old = FILES[0].clone();
    for version in [4, 5, 6, 0x18] {
        old[3] = version;
        let Err(e) = open(old.clone()) else {
            panic!("{version} opened");
        };
        assert!(
            version > 6 || e.to_string().contains("version before 7"),
            "{e}"
        );
    }
}

/// A version 8 file whose header states that length and that silence in front.
fn stating(length: &[u8], silence: &[u8]) -> Vec<u8> {
    let file = bytes("triangles-sv8.mpc");
    // Behind the magic, the packet's key and length, a checksum and the version.
    let (head, rest) = file.split_at(12);
    let rest = rest.strip_prefix(&[0x81, 0xac, 0x22, 0]).unwrap();
    let mut file = [head, length, silence, rest].concat();
    file[6] = file[6] - 4 + (length.len() + silence.len()) as u8;
    file
}

#[test]
fn a_header_without_a_length_is_refused_by_name() {
    let Err(e) = open(stating(&[0], &[0])) else {
        panic!("it opened");
    };
    assert!(e.to_string().contains("leaves out the length"), "{e}");
}

#[test]
fn a_length_out_of_this_world_overflows_nothing() {
    let most = [&[0xff; 8][..], &[0x7f]].concat();
    let nearly = [&[0xff; 8][..], &[0x7e]].concat();
    for silence in [&nearly[..], &[0]] {
        let (mut format, mut decoder) = open(stating(&most, silence)).unwrap();
        for target in [i64::MAX as usize, 5, 0] {
            let _ = seek(&mut format, &mut decoder, target);
            let _ = format.next_packet();
        }
    }
}

/// Matroska and the like have no place for what the reader tells the decoder.
#[test]
fn a_track_from_another_container_is_refused() {
    let mut params = params(&open(FILES[0].clone()).unwrap().0);
    assert!(MusepackDecoder::try_new(&params, &Default::default()).is_ok());
    for extra in [
        None,
        Some(vec![]),
        Some(vec![7, 32, 0]),
        Some(vec![6, 31, 0]),
    ] {
        params.extra_data = extra.map(Vec::into_boxed_slice);
        assert!(MusepackDecoder::try_new(&params, &Default::default()).is_err());
    }
}
