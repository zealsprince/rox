use std::io::{Cursor, Read, Seek, SeekFrom};

use crate::{Error, Format, Frame, Info, Level, Span};

pub mod encoder;

const LEVELS: [Level; 5] = [
    Level::Fast,
    Level::Normal,
    Level::High,
    Level::ExtraHigh,
    Level::Insane,
];

fn format(version: u16, level: Level, bits: u16, channels: u16) -> Format {
    Format {
        sample_rate: 44_100,
        channels,
        bits,
        float: false,
        level,
        version,
    }
}

/// Two notes and some noise, as loud as the depth allows at `gain` 1.
fn music(blocks: usize, channels: u16, bits: u16, gain: f64) -> Vec<i32> {
    let mut seed = 1u32;
    let peak = f64::from(1u32 << (bits - 1)) - 1.0;
    let mut out = Vec::new();
    for block in 0..blocks {
        for channel in 0..channels {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = f64::from(seed as i32) / 2f64.powi(31);
            let at = block as f64 * (1.0 + f64::from(channel) / 50.0);
            let value = (at / 9.0).sin() * 0.6 + (at / 23.0).sin() * 0.3 + noise * 0.05;
            out.push((value * gain * peak) as i32);
        }
    }
    out
}

/// Full scale both ways every few samples, which 32 bits can't predict without overflowing.
fn harsh(blocks: usize, channels: u16) -> Vec<i32> {
    let noise = music(blocks, channels, 24, 0.1);
    let samples = noise.into_iter().enumerate();
    samples
        .map(|(at, noise)| match at / 5 % 2 {
            0 => 7_500_000 + noise,
            _ => noise - 7_500_000,
        })
        .collect()
}

fn load(file: &[u8], info: &Info, index: u32, frame: &mut Frame) -> Result<Span, Error> {
    let span = info.frame(index).unwrap();
    let mut data = Vec::new();
    let mut reader = Cursor::new(file);
    reader.seek(SeekFrom::Start(span.offset)).unwrap();
    reader.take(span.len).read_to_end(&mut data).unwrap();
    frame.load(&data, span.skip, span.blocks)?;
    Ok(span)
}

/// Every frame, `step` blocks at a time.
fn decode(file: &[u8], step: usize) -> Result<Vec<i32>, Error> {
    let info = Info::read(&mut Cursor::new(file))?;
    let mut frame = Frame::new(info.format);
    let mut out = Vec::new();
    for index in (0..).take_while(|index| info.frame(*index).is_some()) {
        let span = load(file, &info, index, &mut frame)?;
        while frame.done() < span.blocks as usize {
            frame.decode_to(frame.done() + step)?;
        }
        match frame.samples() {
            Some(samples) => out.extend(samples),
            None => out.resize(
                out.len() + frame.blocks() * usize::from(info.format.channels),
                0,
            ),
        }
    }
    Ok(out)
}

#[test]
fn every_version_decodes_to_what_went_in() {
    for version in [3930, 3940, 3950, 3970, 3980, 3990] {
        for level in LEVELS {
            if version < 3950 && level == Level::Insane {
                continue;
            }
            for (bits, channels) in [(8, 1), (16, 1), (16, 2), (24, 1), (24, 2), (32, 2)] {
                if bits == 32 && version < 3990 {
                    continue;
                }
                // Past the point where a filter moves its history.
                let source = music(1_500, channels, bits, 0.9);
                let file = encoder::file(format(version, level, bits, channels), &source, false);
                assert!(
                    decode(&file, 700).unwrap() == source,
                    "{version} {level:?} {bits} bits, {channels} channels"
                );
            }
        }
    }
}

#[test]
fn a_file_of_several_frames_states_where_they_are() {
    for version in [3940, 3990] {
        let source = music(73_728 + 1_001, 2, 16, 0.5);
        let file = encoder::file(format(version, Level::Fast, 16, 2), &source, false);
        let info = Info::read(&mut Cursor::new(&file)).unwrap();
        assert_eq!(info.total_blocks(), 74_729);
        assert_eq!(info.frame(0).unwrap().blocks, 73_728);
        let [first, last] = [0, 1].map(|index| info.frame(index).unwrap());
        assert_eq!(last.blocks, 1_001);
        // Version 3.94 of the encoder ended a frame where decoding it still needs what is behind.
        assert!(first.offset + first.len >= last.offset + u64::from(last.skip) + 8);
        assert_eq!(info.frame(2), None);
        assert!(decode(&file, 4_096).unwrap() == source);
    }
}

/// Their README says what they're for.
#[test]
fn the_fixtures_of_other_versions_are_what_the_encoder_makes() {
    let triangle = |block: i32, period: i32| {
        let (half, at) = (period / 2, block % period);
        let rise = if at < half {
            at * 2 - half
        } else {
            3 * half - 2 * at
        };
        ((1 << 13) * rise).div_euclid(half)
    };
    let source: Vec<i32> = (0..6_000)
        .flat_map(|block| [triangle(block, 400), triangle(block, 500)])
        .collect();
    let file = encoder::file(format(3970, Level::High, 16, 2), &source, false);
    let fixture = include_bytes!("../../rox-playback/tests/fixtures/triangles-old.ape");
    assert!(file == fixture);

    let square = |block: i32| [7_500_000, -7_500_000][(block / 5 % 2) as usize];
    let source: Vec<i32> = (0..6_000).map(square).collect();
    let file = encoder::file(format(3990, Level::Insane, 24, 1), &source, true);
    let fixture = include_bytes!("../../rox-playback/tests/fixtures/squares-24.ape");
    assert!(file == fixture);
}

#[test]
fn loud_24_bit_files_of_the_interim_versions_decode_too() {
    for level in LEVELS {
        let source = harsh(3_000, 2);
        let format = format(3990, level, 24, 2);
        let file = encoder::file(format, &source, true);
        assert!(file != encoder::file(format, &source, false), "{level:?}");
        assert!(decode(&file, 512).unwrap() == source, "{level:?}");
    }
}

#[test]
fn what_comes_out_of_a_frame_is_right_until_it_is_in_doubt() {
    for level in LEVELS {
        let mut source = music(3_000, 2, 24, 0.05);
        source.extend(harsh(3_000, 2));
        let file = encoder::file(format(3990, level, 24, 2), &source, true);
        let info = Info::read(&mut Cursor::new(&file)).unwrap();
        let mut frame = Frame::new(info.format);
        load(&file, &info, 0, &mut frame).unwrap();

        let mut block = 0;
        while !frame.is_in_doubt() {
            let sure = frame.samples().unwrap();
            assert!(sure == &source[..sure.len()], "{level:?}: {block}");
            block += 100;
            frame.decode_to(block).unwrap();
        }
        assert!((3_000..6_000).contains(&block), "{level:?}: {block}");
        // As much as a file cut there still plays.
        assert!((2_800..block).contains(&frame.sure()), "{level:?}");

        frame.decode_to(usize::MAX).unwrap();
        assert!(!frame.is_in_doubt());
        assert_eq!(frame.sure(), 6_000);
        assert!(frame.samples().unwrap() == source, "{level:?}");

        // Nothing of it stays behind for one too short to load.
        assert!(frame.load(&file[..6], 0, 6_000).is_err());
        assert_eq!((frame.sure(), frame.is_in_doubt()), (0, false));
    }
}

/// Going far takes threads at these levels, and small steps don't.
#[test]
fn a_frame_decodes_the_same_in_one_go_and_in_steps() {
    let stereo = |blocks, bits| music(blocks, 2, bits, 0.5);
    let twins = |blocks| {
        let mono = music(blocks, 1, 16, 0.5);
        mono.into_iter().flat_map(|sample| [sample; 2]).collect()
    };
    let mut parts = music(50_000, 2, 24, 0.05);
    parts.extend(harsh(10_000, 2));
    let cases = [
        ("mono", 3990, 16, 1, false, music(60_000, 1, 16, 0.5)),
        ("stereo", 3990, 16, 2, false, stereo(60_000, 16)),
        ("one side twice", 3990, 16, 2, false, twins(60_000)),
        ("an old version", 3970, 16, 2, false, stereo(60_000, 16)),
        ("32 bits", 3990, 32, 2, false, stereo(60_000, 32)),
        ("two ways to compute", 3990, 24, 2, true, parts),
    ];
    for (what, version, bits, channels, interim, source) in cases {
        let format = format(version, Level::ExtraHigh, bits, channels);
        let file = encoder::file(format, &source, interim);
        assert!(decode(&file, usize::MAX).unwrap() == source, "{what}");
        assert!(decode(&file, 5_000).unwrap() == source, "{what}");

        let info = Info::read(&mut Cursor::new(&file)).unwrap();
        let start = info.frame(0).unwrap().offset as usize;
        for at in [start + 100, file.len() / 2, file.len() - 300] {
            let mut bad = file.clone();
            bad[at] ^= 0x10;
            let after = |step: usize| {
                let mut frame = Frame::new(info.format);
                load(&bad, &info, 0, &mut frame).unwrap();
                let mut result = Ok(());
                while result.is_ok() && frame.done() < 60_000 {
                    result = frame.decode_to(frame.done().saturating_add(step));
                }
                let samples = frame.samples().unwrap().to_vec();
                (result.unwrap_err().to_string(), frame.done(), samples)
            };
            assert!(after(usize::MAX) == after(5_000), "{what}: damage at {at}");

            let info = Info::read(&mut Cursor::new(&file[..at])).unwrap();
            let mut frame = Frame::new(info.format);
            load(&file[..at], &info, 0, &mut frame).unwrap();
            let result = frame.decode_to(usize::MAX);
            assert!(matches!(result, Err(Error::Truncated)), "{what}: {at}");
            let sure = &frame.samples().unwrap()[..frame.sure() * usize::from(channels)];
            assert!(sure == &source[..sure.len()], "{what}: cut at {at}");
        }
    }
}

#[test]
fn a_frame_loaded_again_keeps_what_is_decoded_of_it() {
    let source = music(3_000, 2, 24, 0.5);
    let file = encoder::file(format(3990, Level::High, 24, 2), &source, false);
    let info = Info::read(&mut Cursor::new(&file)).unwrap();
    let mut frame = Frame::new(info.format);
    load(&file, &info, 0, &mut frame).unwrap();
    frame.decode_to(1_000).unwrap();

    load(&file, &info, 0, &mut frame).unwrap();
    assert_eq!(frame.done(), 1_000);
    frame.decode_to(usize::MAX).unwrap();
    load(&file, &info, 0, &mut frame).unwrap();
    assert!(frame.samples().unwrap() == source);

    // Not when it was computed another way, nor when it failed.
    frame.set_interim(true);
    load(&file, &info, 0, &mut frame).unwrap();
    assert_eq!(frame.done(), 0);
    let mut bad = file.clone();
    *bad.iter_mut().nth_back(200).unwrap() ^= 1;
    for _ in 0..2 {
        load(&bad, &info, 0, &mut frame).unwrap();
        assert_eq!((frame.done(), frame.sure()), (0, 0));
        assert!(frame.decode_to(usize::MAX).is_err());
    }
}

#[test]
fn what_one_frame_finds_out_the_next_one_can_be_told() {
    let source = harsh(3_000, 1);
    let file = encoder::file(format(3990, Level::Normal, 24, 1), &source, true);
    let info = Info::read(&mut Cursor::new(&file)).unwrap();
    let mut frame = Frame::new(info.format);
    load(&file, &info, 0, &mut frame).unwrap();
    frame.decode_to(usize::MAX).unwrap();
    assert!(frame.is_interim());

    let mut told = Frame::new(info.format);
    told.set_interim(true);
    load(&file, &info, 0, &mut told).unwrap();
    told.decode_to(1_000).unwrap();
    assert_eq!(told.samples().unwrap(), &source[..1_000]);
}

#[test]
fn tags_and_other_bytes_around_the_file_change_nothing() {
    let mut id3v2 = b"ID3\x04\0\0\0\0\x01\0".to_vec();
    id3v2.resize(10 + 128, 0);
    let tag = |size: u32| {
        let mut footer = b"APETAGEX".to_vec();
        for word in [2000, size, 1, 0, 0, 0] {
            footer.extend(word.to_le_bytes());
        }
        [&1u32.to_le_bytes()[..], &[0; 4], b"ab\0c", &footer].concat()
    };
    let (ape, broken) = (tag(32 + 12), tag(0xF000_0000));
    let mut id3v1 = b"TAG".to_vec();
    id3v1.resize(128, b' ');

    let source = music(2_000, 2, 16, 0.5);
    for version in [3970, 3990] {
        let file = encoder::file(format(version, Level::Normal, 16, 2), &source, false);
        let alone = Info::read(&mut Cursor::new(&file)).unwrap();
        let cases: [(&str, Vec<&[u8]>); 7] = [
            ("an ID3v2 tag", vec![&id3v2, &file]),
            ("two ID3v2 tags", vec![&id3v2, &id3v2, &file]),
            ("junk", vec![b"junk and a MAC of another kind", &file]),
            ("an APE tag", vec![&file, &ape]),
            ("a broken one", vec![&file, &broken]),
            ("an ID3v1 tag", vec![&file, &id3v1]),
            ("all of them", vec![&id3v2, &file, &ape, &id3v1]),
        ];
        for (what, parts) in cases {
            let whole = parts.concat();
            assert!(
                decode(&whole, 4_096).unwrap() == source,
                "{version}: {what}"
            );
            let info = Info::read(&mut Cursor::new(&whole)).unwrap();
            let span = info.frame(0).unwrap();
            // The old layout can't tell, so it reads what is behind the frame too.
            assert_eq!(span.cut, version < 3980, "{what}");
            let more = span.len - alone.frame(0).unwrap().len;
            assert!(more <= 8 || version < 3980, "{what}: {more}");
        }
    }
}

#[test]
fn a_file_cut_short_still_decodes_up_to_the_cut() {
    let source = music(20_000, 2, 16, 0.5);
    for version in [3970, 3990] {
        let file = encoder::file(format(version, Level::High, 16, 2), &source, false);
        let middle = file.len() / 2;
        for end in (middle..middle + 40).chain(file.len() - 40..file.len() - 8) {
            let info = Info::read(&mut Cursor::new(&file[..end])).unwrap();
            let mut frame = Frame::new(info.format);
            assert!(load(&file[..end], &info, 0, &mut frame).unwrap().cut);

            let result = frame.decode_to(usize::MAX);
            assert!(matches!(result, Err(Error::Truncated)), "{end}: {result:?}");
            let most = 20_000 * end / file.len();
            assert!((most - 1_000..20_000).contains(&frame.sure()), "{end}");
            let right = frame.sure() * 2;
            assert!(frame.samples().unwrap()[..right] == source[..right]);
        }
    }
}

/// Version 3.94 of the encoder wrote less behind a frame than decoding it reads.
#[test]
fn a_file_without_what_a_decoder_reads_ahead_at_its_end_loses_nothing() {
    let mut whole = 0;
    for gain in 1..=8 {
        for version in [3930, 3970, 3990] {
            let source = music(3_000, 2, 16, f64::from(gain) / 10.0);
            let file = encoder::file(format(version, Level::Normal, 16, 2), &source, false);
            // Most of the time that's all the last word holds.
            let file = &file[..file.len() - 4];
            let info = Info::read(&mut Cursor::new(file)).unwrap();
            let mut frame = Frame::new(info.format);
            load(file, &info, 0, &mut frame).unwrap();
            match frame.decode_to(usize::MAX) {
                Ok(()) => whole += 1,
                Err(error) => assert!(matches!(error, Error::Truncated), "{error}"),
            }
            let right = frame.sure() * 2;
            assert!(right > 4_000 && frame.samples().unwrap()[..right] == source[..right]);
        }
    }
    assert!(whole > 12, "{whole}");
}

#[test]
fn a_file_cut_where_two_frames_meet_loses_only_the_second() {
    for gain in [0.2, 0.3, 0.4, 0.5] {
        let source = music(73_728 + 100, 1, 16, gain);
        let file = encoder::file(format(3990, Level::Fast, 16, 1), &source, false);
        let info = Info::read(&mut Cursor::new(&file)).unwrap();
        let next = info.frame(1).unwrap();
        let start = next.offset as usize + usize::from(next.skip);
        for end in start..start + 5 {
            let info = Info::read(&mut Cursor::new(&file[..end])).unwrap();
            let mut frame = Frame::new(info.format);
            // Told apart from a damaged one, in case it does lose its last word.
            assert!(load(&file[..end], &info, 0, &mut frame).unwrap().cut);
            frame.decode_to(usize::MAX).unwrap();
            assert!(frame.samples().unwrap() == &source[..73_728]);
        }
    }
}

#[test]
fn a_damaged_frame_is_told_from_a_good_one_and_does_not_spoil_the_next() {
    let source = music(5_000, 2, 24, 0.7);
    let file = encoder::file(format(3990, Level::ExtraHigh, 24, 2), &source, false);
    let info = Info::read(&mut Cursor::new(&file)).unwrap();
    let mut frame = Frame::new(info.format);
    for at in (info.frame(0).unwrap().offset as usize..file.len() - 8).step_by(997) {
        let mut bad = file.clone();
        bad[at] ^= 0x10;
        let damaged = load(&bad, &info, 0, &mut frame).and_then(|_| frame.decode_to(usize::MAX));
        assert!(damaged.is_err(), "a flipped bit at {at}");
        assert!(!frame.is_interim());

        load(&file, &info, 0, &mut frame).unwrap();
        frame.decode_to(usize::MAX).unwrap();
        assert!(frame.samples().unwrap() == source);
    }
}

#[test]
fn versions_and_shapes_it_cannot_decode_are_refused() {
    let source = music(100, 2, 16, 0.5);
    let file = encoder::file(format(3990, Level::Normal, 16, 2), &source, false);
    let read = |at: usize, value: u16| {
        let mut bad = file.clone();
        bad[at..at + 2].copy_from_slice(&value.to_le_bytes());
        Info::read(&mut Cursor::new(bad))
    };

    assert!(matches!(read(4, 3920), Err(Error::Version(3920))));
    assert_eq!(
        read(4, 3920).unwrap_err().to_string(),
        "made with version 3.92"
    );
    assert!(matches!(read(4, 4000), Err(Error::Version(4000))));
    assert!(read(4, 4110).is_ok());
    assert!(
        matches!(read(52, 1500), Err(Error::Unsupported(_))),
        "level"
    );
    assert!(matches!(read(68, 20), Err(Error::Unsupported(_))), "depth");
    assert!(
        matches!(read(70, 33), Err(Error::Unsupported(_))),
        "channels"
    );
    assert!(matches!(read(72, 0), Err(Error::Header(_))), "sample rate");
    assert!(matches!(read(0, 0), Err(Error::NotApe)));
    assert!(matches!(
        Info::read(&mut Cursor::new(b"")),
        Err(Error::NotApe)
    ));
}

/// Nothing a file holds may panic, take memory it has no bytes for, or decode for long.
#[test]
fn random_damage_never_panics() {
    let mut seed = 7u32;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % below
    };
    for (version, bits, channels) in [(3940, 16, 2), (3970, 24, 1), (3990, 24, 2), (3990, 32, 1)] {
        let source = music(600, channels, bits, 0.8);
        let file = encoder::file(format(version, Level::High, bits, channels), &source, false);
        for case in 0..400 {
            let mut bad = file.clone();
            // The header half of the time, since most of the ways to go wrong are there.
            let reach = if case % 2 == 0 { 90 } else { bad.len() };
            for _ in 0..1 + random(4) {
                let at = random(reach);
                bad[at] = random(256) as u8;
            }
            if case % 5 == 0 {
                bad.truncate(random(bad.len()));
            }
            if let Ok(samples) = decode(&bad, 4_096) {
                assert!(samples.len() <= 40_000_000);
            }
        }
    }
}
