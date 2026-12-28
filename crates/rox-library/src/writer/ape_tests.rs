use std::path::PathBuf;

use super::super::{
    Failure, GainKind, PicKind, Refusal, ReplayGain, UnknownValue, commit, commit_replay_gain,
    commit_with, picture_kinds, read, read_pictures, read_unknown, replay_gain_additions, scratch,
    takes_tempo, tempo_change, tests::fixture, tmp_path, wavpack_file,
};
use super::*;
use crate::text_tags::TextTag;

const TEXT: u32 = 0;
const BINARY: u32 = 0b010;
const READ_ONLY: u32 = 1;

fn set(field: Field, value: &str) -> Change {
    Change {
        field,
        value: Some(value.to_string()),
    }
}

fn clear(field: Field) -> Change {
    Change { field, value: None }
}

fn custom(key: &str) -> Field {
    Field::Custom(key.into())
}

fn row(key: &str) -> Field {
    Field::Unknown(key.into())
}

fn cover(kind: PicKind, image: Option<Vec<u8>>) -> PicChange {
    PicChange {
        kind,
        data: image.map(|image| (image, "image/jpeg".into())),
    }
}

fn jpeg(marker: u8) -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xE0, marker, 0x2A, 0xFF, 0xD9]
}

type RawItem<'a> = (&'a str, u32, &'a [u8]);

/// A tag built by hand, so the writer isn't checked against its own idea of the layout.
fn tag(items: &[RawItem<'_>], header: bool) -> Vec<u8> {
    let mut body = Vec::new();
    for (key, flags, value) in items {
        body.extend((value.len() as u32).to_le_bytes());
        body.extend(flags.to_le_bytes());
        body.extend(key.as_bytes());
        body.push(0);
        body.extend(*value);
    }

    let frame = |flags: u32| {
        let mut frame = b"APETAGEX".to_vec();
        frame.extend(2000u32.to_le_bytes());
        frame.extend((body.len() as u32 + 32).to_le_bytes());
        frame.extend((items.len() as u32).to_le_bytes());
        frame.extend(flags.to_le_bytes());
        frame.extend([0; 8]);
        frame
    };
    match header {
        true => [frame(0xA000_0000), body.clone(), frame(0x8000_0000)].concat(),
        false => [body.clone(), frame(0)].concat(),
    }
}

fn id3v1(title: &str) -> Vec<u8> {
    let mut out = b"TAG".to_vec();
    out.extend(title.as_bytes());
    out.resize(127, 0);
    out.push(255);
    out
}

/// In version 2.3, each frame with its body.
fn id3v2(frames: &[(&str, &[u8])]) -> Vec<u8> {
    let mut body = Vec::new();
    for (id, value) in frames {
        body.extend(id.as_bytes());
        body.extend((value.len() as u32).to_be_bytes());
        body.extend([0, 0]);
        body.extend(*value);
    }
    let size = body.len();
    let size = [21, 14, 7, 0].map(|shift| (size >> shift & 0x7f) as u8);
    [b"ID3\x03\0\0", &size[..], &body].concat()
}

struct Track {
    path: PathBuf,
    audio: Vec<u8>,
}

impl Track {
    fn new(dir: &Path, name: &str, behind: &[&[u8]]) -> Track {
        let path = wavpack_file(dir, name);
        let audio = fs::read(&path).unwrap();
        Track::around(path, audio, behind)
    }

    /// A Monkey's Audio or Musepack file, with other tags than APE ones in front of it too.
    fn other(dir: &Path, source: &str, front: &[u8], behind: &[&[u8]]) -> Track {
        let audio = fs::read(fixture(source)).unwrap();
        Track::around(dir.join(source), [front, &audio].concat(), behind)
    }

    fn around(path: PathBuf, audio: Vec<u8>, behind: &[&[u8]]) -> Track {
        fs::write(&path, [&audio, &behind.concat()[..]].concat()).unwrap();
        Track { path, audio }
    }

    /// What follows the audio, which every write must leave as it was.
    fn behind(&self) -> Vec<u8> {
        let bytes = fs::read(&self.path).unwrap();
        assert!(bytes.starts_with(&self.audio), "the audio changed");
        bytes[self.audio.len()..].to_vec()
    }

    fn commit(&self, changes: &[Change]) {
        commit(&self.path, changes).unwrap_or_else(|e| panic!("{changes:?}: {e}"));
    }

    fn value(&self, field: &Field) -> Option<String> {
        let fields = read(&self.path).unwrap();
        let mut found = fields.into_iter().filter(|(f, _)| f == field);
        let value = found.next().map(|(_, value)| value);
        assert_eq!(found.next(), None, "one row for {field:?}");
        value
    }

    /// Refused, with the file and its folder as they were.
    fn refuses(&self, changes: &[Change]) -> super::super::WriteError {
        let before = fs::read(&self.path).unwrap();
        let error = commit(&self.path, changes).unwrap_err();
        assert_eq!(fs::read(&self.path).unwrap(), before);
        assert!(!tmp_path(&self.path).exists());
        error
    }
}

fn every_field() -> Vec<(Field, &'static str)> {
    let mut fields = vec![
        (Field::Title, "Élan"),
        (Field::Artist, "Ida Berg"),
        (Field::Album, "Första"),
        (Field::AlbumArtist, "Various"),
        (Field::Genre, "Jazz; Fusion"),
        (Field::Year, "2004-05-06"),
        (Field::OriginalDate, "1977-05-25"),
        (Field::TrackNo, "3"),
        (Field::DiscNo, "2"),
        (Field::Comment, "Two\nlines"),
        (Field::Composer, "Ida Berg; Ola Lund"),
        (Field::TitleSort, "Elan"),
        (Field::ArtistSort, "Berg, Ida"),
        (Field::AlbumArtistSort, "Various"),
        (Field::AlbumSort, "Forsta"),
        (Field::Lyrics, "[00:01.00]One\n[00:02.00]Two"),
        (Field::Rating, "7.5"),
        (Field::ReplayGain(GainKind::TrackDb), "-7.35 dB"),
        (Field::ReplayGain(GainKind::TrackPeak), "0.988553"),
        (Field::ReplayGain(GainKind::AlbumDb), "-8.10 dB"),
        (Field::ReplayGain(GainKind::AlbumPeak), "1.000000"),
        (custom("MY_OWN KEY"), "Anything"),
    ];
    fields.extend(TextTag::SHOWN.map(|tag| (Field::Text(tag), "One")));
    fields
}

#[test]
fn every_field_writes_reads_back_and_clears() {
    let tmp = tempfile::tempdir().unwrap();
    let track = Track::new(&scratch(&tmp, "ape-fields"), "track.wv", &[]);

    let changes: Vec<Change> = (every_field().into_iter())
        .map(|(field, value)| set(field, value))
        .collect();
    track.commit(&changes);
    for (field, value) in every_field() {
        // Gains have no row of their own in the editor.
        if !matches!(field, Field::ReplayGain(_)) {
            assert_eq!(track.value(&field).as_deref(), Some(value), "{field:?}");
        }
    }

    let gone: Vec<Change> = every_field().into_iter().map(|(f, _)| clear(f)).collect();
    track.commit(&gone);
    assert_eq!(read(&track.path).unwrap(), []);
    assert!(track.behind().is_empty(), "an empty tag isn't written");
}

#[test]
fn a_scan_reads_what_a_commit_wrote_beside_the_streams_own_facts() {
    let tmp = tempfile::tempdir().unwrap();
    let track = Track::new(&scratch(&tmp, "ape-scan"), "track.wv", &[]);

    let bare = crate::scanner::read_one(&track.path).unwrap();
    assert_eq!(bare.title, "track", "an untagged file goes by its name");
    assert_eq!(bare.codec, "wavpack");
    assert_eq!((bare.sample_rate_hz, bare.bit_depth), (44_100, 16));
    assert_eq!(bare.duration_ms, 500);
    assert!(bare.bitrate_kbps > 0);

    let mut changes: Vec<Change> = (every_field().into_iter())
        .map(|(field, value)| set(field, value))
        .collect();
    assert!(takes_tempo(&track.path));
    changes.push(tempo_change(127.6));
    track.commit(&changes);

    let found = crate::scanner::read_one(&track.path).unwrap();
    assert_eq!(found.title, "Élan");
    assert_eq!(found.artist, "Ida Berg");
    assert_eq!(found.album, "Första");
    assert_eq!(found.album_artist, "Various");
    assert_eq!(found.genre, "Jazz; Fusion");
    assert_eq!(found.composer, "Ida Berg; Ola Lund");
    assert_eq!((found.year, found.month, found.day), (2004, 5, 6));
    assert_eq!(found.original_date.year, 1977);
    assert_eq!((found.track_no, found.disc_no), (3, 2));
    assert_eq!(found.rating, 75);
    assert_eq!(found.bpm, Some(128.0));
    assert_eq!(found.replay_gain.track_db, Some(-7.35));
    assert_eq!(found.replay_gain.album_peak, Some(1.0));
    assert_eq!(found.text_tags.get(TextTag::Work), "One");
    assert_eq!(found.duration_ms, 500, "the tag doesn't count as audio");
}

#[test]
fn an_edit_keeps_every_other_item_its_bytes_and_its_place() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-kept");
    let kept: [RawItem<'_>; 6] = [
        ("Zebra", TEXT, b"first"),
        ("artist", READ_ONLY, b"Ida Berg\0Ola Lund"),
        ("Cuesheet", TEXT, b"FILE \"a.wv\" WAVE\r\n"),
        ("Dummy", BINARY, &[0, 159, 146, 150]),
        ("Link", 0b100, b"https://example.org"),
        ("Cover Art (Fish)", BINARY, b"fish.jpg\0\xFF\xD8\xFFfish"),
    ];
    let with_title = |title: &'static [u8]| {
        let mut items = kept.to_vec();
        items.insert(2, ("TITLE", TEXT, title));
        items
    };
    let last = id3v1("Old");

    for header in [true, false] {
        let track = Track::new(
            &dir,
            "track.wv",
            &[&tag(&with_title(b"Old"), header), &last],
        );
        track.commit(&[set(Field::Title, "New"), set(Field::Album, "Added")]);

        let mut expected = with_title(b"New");
        expected.push(("Album", TEXT, b"Added"));
        assert_eq!(
            track.behind(),
            [tag(&expected, true), last.clone()].concat()
        );

        track.commit(&[clear(Field::Title), clear(Field::Album)]);
        assert_eq!(track.behind(), [tag(&kept, true), last.clone()].concat());
    }
}

#[test]
fn an_edit_takes_every_spelling_a_reader_would_find() {
    let tmp = tempfile::tempdir().unwrap();
    let items: [RawItem<'_>; 6] = [
        ("ALBUMARTIST", TEXT, b"Old"),
        ("Publisher", TEXT, b"Old House"),
        ("ORIGINALYEAR", TEXT, b"1977"),
        ("Album Artist", TEXT, b"Older"),
        ("Label", TEXT, b"Older House"),
        ("Originaldate", TEXT, b"1977-05-25"),
    ];
    let track = Track::new(
        &scratch(&tmp, "ape-spellings"),
        "track.wv",
        &[&tag(&items, true)],
    );
    assert_eq!(
        track.value(&Field::OriginalDate).as_deref(),
        Some("1977-05-25")
    );

    track.commit(&[
        set(Field::AlbumArtist, "New"),
        set(Field::Text(TextTag::Label), "New House"),
        set(Field::OriginalDate, "1978"),
    ]);
    let expected: [RawItem<'_>; 3] = [
        ("ALBUMARTIST", TEXT, b"New"),
        ("Publisher", TEXT, b"New House"),
        ("ORIGINALYEAR", TEXT, b"1978"),
    ];
    assert_eq!(track.behind(), tag(&expected, true));
}

#[test]
fn a_number_and_its_total_edit_apart() {
    let tmp = tempfile::tempdir().unwrap();
    let items: [RawItem<'_>; 2] = [("Track", TEXT, b"03/12"), ("Disc", TEXT, b"1")];
    let track = Track::new(
        &scratch(&tmp, "ape-totals"),
        "track.wv",
        &[&tag(&items, true)],
    );
    let stored = |expected: &[RawItem<'_>]| assert_eq!(track.behind(), tag(expected, true));
    let total = || {
        let rows = read_unknown(&track.path).unwrap();
        rows.into_iter().find(|(key, _)| key == "Track")
    };
    assert_eq!(
        total(),
        Some(("Track".into(), UnknownValue::Text("12".into())))
    );

    track.commit(&[set(Field::TrackNo, "5")]);
    stored(&[("Track", TEXT, b"5/12"), ("Disc", TEXT, b"1")]);

    track.commit(&[set(row("Track"), "14"), set(row("Disc"), "2")]);
    stored(&[("Track", TEXT, b"5/14"), ("Disc", TEXT, b"1/2")]);

    track.commit(&[clear(row("Track")), clear(Field::DiscNo)]);
    stored(&[("Track", TEXT, b"5")]);
    assert_eq!(total(), None);
}

#[test]
fn rows_without_a_field_show_and_edit_by_key() {
    let tmp = tempfile::tempdir().unwrap();
    let items: [RawItem<'_>; 5] = [
        ("Title", TEXT, b"Named"),
        ("ISRC", TEXT, b"SEAYD7601020"),
        ("Artists", TEXT, b"Ida Berg\0Ola Lund"),
        ("Dummy", BINARY, &[0; 4]),
        ("Cover Art (Front)", BINARY, b"a.jpg\0\xFF\xD8\xFF"),
    ];
    let track = Track::new(
        &scratch(&tmp, "ape-rows"),
        "track.wv",
        &[&tag(&items, true)],
    );
    let text = |key: &str, value: &str| (key.to_string(), UnknownValue::Text(value.into()));
    assert_eq!(
        read_unknown(&track.path).unwrap(),
        [
            text("ISRC", "SEAYD7601020"),
            text("Artists", "Ida Berg; Ola Lund"),
            ("Dummy".into(), UnknownValue::Binary(4)),
        ],
        "named fields and covers have places of their own"
    );

    track.commit(&[set(row("ISRC"), "SEAYD7601021"), clear(row("Dummy"))]);
    assert_eq!(
        read_unknown(&track.path).unwrap(),
        [
            text("ISRC", "SEAYD7601021"),
            text("Artists", "Ida Berg; Ola Lund")
        ]
    );
}

#[test]
fn a_rating_reads_from_either_key_and_writes_both() {
    let tmp = tempfile::tempdir().unwrap();
    let items: [RawItem<'_>; 1] = [("RATING", TEXT, b"4")];
    let track = Track::new(
        &scratch(&tmp, "ape-rating"),
        "track.wv",
        &[&tag(&items, true)],
    );
    assert_eq!(crate::rating::read_path(&track.path), Some(80));
    assert_eq!(crate::scanner::read_one(&track.path).unwrap().rating, 80);

    track.commit(&[set(Field::Rating, "5")]);
    let expected: [RawItem<'_>; 2] = [("RATING", TEXT, b"3"), ("FMPS_Rating", TEXT, b"0.50")];
    assert_eq!(track.behind(), tag(&expected, true));
    assert_eq!(crate::rating::read_path(&track.path), Some(50));

    track.commit(&[clear(Field::Rating)]);
    assert!(track.behind().is_empty());
}

#[test]
fn covers_set_replace_and_remove() {
    let tmp = tempfile::tempdir().unwrap();
    let track = Track::new(&scratch(&tmp, "ape-covers"), "track.wv", &[]);
    let save = |changes: &[PicChange]| commit_with(&track.path, &[], changes).unwrap();
    let covers = || -> Vec<(PicKind, Vec<u8>)> {
        let pictures = read_pictures(&track.path).unwrap();
        pictures
            .into_iter()
            .map(|(kind, data, _)| (kind, data))
            .collect()
    };
    assert_eq!(picture_kinds(&track.path), PicKind::ALL);

    track.commit(&[set(Field::Title, "Kept")]);
    save(&PicKind::ALL.map(|kind| cover(kind, Some(jpeg(kind as u8)))));
    assert_eq!(covers(), PicKind::ALL.map(|kind| (kind, jpeg(kind as u8))));

    save(&[
        cover(PicKind::Front, Some(jpeg(9))),
        cover(PicKind::Back, None),
        cover(PicKind::Artist, None),
    ]);
    assert_eq!(
        covers(),
        [(PicKind::Front, jpeg(9)), (PicKind::Media, jpeg(2))]
    );

    let expected: [RawItem<'_>; 3] = [
        ("Title", TEXT, b"Kept"),
        (
            "Cover Art (Front)",
            BINARY,
            &[b"Cover Art (Front).jpg\0", &jpeg(9)[..]].concat(),
        ),
        (
            "Cover Art (Media)",
            BINARY,
            &[b"Cover Art (Media).jpg\0", &jpeg(2)[..]].concat(),
        ),
    ];
    assert_eq!(track.behind(), tag(&expected, true));

    let (image, mime) = crate::art::cover_art(&track.path).unwrap();
    assert_eq!((image, mime.as_str()), (jpeg(9), "image/jpeg"));
}

#[test]
fn a_cover_reads_whatever_the_case_of_its_key_and_without_a_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-cover-shapes");
    let named = [b"front.jpg\0", &jpeg(1)[..]].concat();
    for value in [&named, &jpeg(1)] {
        let items: [RawItem<'_>; 1] = [("COVER ART (FRONT)", BINARY, value)];
        let track = Track::new(&dir, "track.wv", &[&tag(&items, true)]);
        assert_eq!(crate::art::cover_art(&track.path).unwrap().0, jpeg(1));

        commit_with(&track.path, &[], &[cover(PicKind::Front, None)]).unwrap();
        assert!(track.behind().is_empty());
    }
}

#[test]
fn an_id3v1_tag_stays_last() {
    let tmp = tempfile::tempdir().unwrap();
    let last = id3v1("Old");
    let track = Track::new(&scratch(&tmp, "ape-id3v1"), "track.wv", &[&last]);
    assert_eq!(crate::scanner::read_one(&track.path).unwrap().title, "Old");

    track.commit(&[set(Field::Title, "New")]);
    let items: [RawItem<'_>; 1] = [("Title", TEXT, b"New")];
    assert_eq!(track.behind(), [tag(&items, true), last].concat());
    assert_eq!(crate::scanner::read_one(&track.path).unwrap().title, "New");
}

#[test]
fn a_key_or_a_size_the_format_does_not_allow_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let items: [RawItem<'_>; 1] = [("Title", TEXT, b"Old")];
    let track = Track::new(
        &scratch(&tmp, "ape-refusals"),
        "track.wv",
        &[&tag(&items, true)],
    );

    for key in ["A", "OGGS", "Clé", "New\nline"] {
        let error = track.refuses(&[set(custom(key), "value")]);
        assert_eq!(error.failure(), Some(&Failure::Write), "{key:?}: {error}");
    }

    let long = "x".repeat(16 << 20);
    track.refuses(&[set(Field::Comment, &long)]);
}

#[test]
fn a_key_no_writer_should_have_used_stays_and_stops_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let items: [RawItem<'_>; 3] = [
        ("X", TEXT, b"1"),
        ("Clé", TEXT, b"2"),
        ("Title", TEXT, b"Old"),
    ];
    let dir = scratch(&tmp, "ape-odd-keys");
    let track = Track::new(&dir, "track.wv", &[&tag(&items, true)]);
    track.commit(&[set(Field::Title, "New")]);
    let expected = [items[0], items[1], ("Title", TEXT, b"New")];
    assert_eq!(track.behind(), tag(&expected, true));
}

#[test]
fn a_first_ape_tag_takes_over_what_the_others_say() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-first");
    let mut old = id3v1("Old");
    old[33..41].copy_from_slice(b"Ida Berg");
    old[93..97].copy_from_slice(b"1998");
    // Track 7, genre 8.
    old[125..].copy_from_slice(&[0, 7, 8]);
    let track = Track::other(&dir, "triangles-old.ape", &[], &[&old]);
    assert_eq!(track.value(&Field::Artist).as_deref(), Some("Ida Berg"));

    track.commit(&[set(Field::Genre, "Swing")]);
    let found = crate::scanner::read_one(&track.path).unwrap();
    assert_eq!((&found.title[..], &found.artist[..]), ("Old", "Ida Berg"));
    assert_eq!((found.track_no, found.year), (7, 1998));
    assert_eq!(found.genre, "Swing");
    assert!(track.behind().ends_with(&old));

    let picture = [b"\0image/jpeg\0\x03\0", &jpeg(1)[..]].concat();
    let front = id3v2(&[
        ("TIT2", b"\0In front"),
        ("TBPM", b"\x00128"),
        ("TPUB", b"\0Label"),
        ("TRCK", b"\x003/9"),
        ("APIC", &picture),
    ]);
    let track = Track::other(&dir, "triangles-16.ape", &front, &[&old]);
    let before = crate::scanner::read_one(&track.path).unwrap();
    assert_eq!((&before.title[..], before.bpm), ("In front", Some(128.0)));

    track.commit(&[set(Field::Genre, "Swing")]);
    let after = crate::scanner::read_one(&track.path).unwrap();
    assert_eq!((&after.title[..], after.bpm), ("In front", Some(128.0)));
    assert_eq!((after.track_no, &after.genre[..]), (3, "Swing"));
    assert_eq!(after.text_tags, before.text_tags);
    let back = cover(PicKind::Back, Some(jpeg(2)));
    commit_with(&track.path, &[], &[back]).unwrap();
    assert_eq!(read_pictures(&track.path).unwrap().len(), 2);
    assert!(track.behind().ends_with(&old));
}

/// The library reads the covers and the gains of every tag of an MP3.
#[test]
fn the_cover_and_the_gain_of_a_hidden_tag_stay_hidden() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-hidden");
    let picture = [b"\0image/jpeg\0\x03\0", &jpeg(1)[..]].concat();
    let front = id3v2(&[
        ("TXXX", b"\0replaygain_track_gain\x00-3.20 dB"),
        ("APIC", &picture),
    ]);
    let track = Track::other(&dir, "triangles-16.ape", &front, &[]);
    let shown = |track: &Track| {
        let cover = crate::art::cover_art(&track.path).map(|(image, _)| image);
        let row = crate::scanner::read_one(&track.path).unwrap();
        (cover, row.replay_gain.track_db)
    };
    assert_eq!(shown(&track), (Some(jpeg(1)), Some(-3.2)));

    let new = cover(PicKind::Front, Some(jpeg(2)));
    commit_with(&track.path, &[], &[new]).unwrap();
    assert_eq!(shown(&track), (Some(jpeg(2)), Some(-3.2)));
    let none = cover(PicKind::Front, None);
    let gain = clear(Field::ReplayGain(GainKind::TrackDb));
    commit_with(&track.path, &[gain], &[none]).unwrap();
    assert_eq!(shown(&track), (None, None));
}

/// lofty through 0.24 undoes this twice, which eats zeros of the image.
#[test]
fn an_unsynchronised_cover_moves_into_the_first_ape_tag_whole() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-unsync");
    let image = b"\xFF\xD8\xFF\xE0\0\x10\xFF\0\x59\xFF\xD9";
    let stuffed = b"\0image/jpeg\0\x03\0\xFF\xD8\xFF\0\xE0\0\x10\xFF\0\0\x59\xFF\xD9";
    let size = |len: usize| [0, 0, 0, len as u8];
    let front = [
        &b"ID3\x04\0\x80"[..],
        &size(stuffed.len() + 14),
        b"APIC",
        &size(stuffed.len() + 4),
        &[0, 3],
        &size(stuffed.len() - 2),
        stuffed,
    ]
    .concat();
    let track = Track::other(&dir, "triangles-16.ape", &front, &[]);
    let shown = || crate::art::cover_art(&track.path).unwrap().0;
    assert_eq!(shown(), image);
    track.commit(&[set(Field::Title, "New")]);
    assert_eq!(shown(), image);
    assert_eq!(read_pictures(&track.path).unwrap()[0].1, image);
    let new = cover(PicKind::Front, Some(jpeg(2)));
    commit_with(&track.path, &[], &[new]).unwrap();
    assert_eq!(shown(), jpeg(2));
}

#[test]
fn a_first_ape_tag_leaves_out_what_itunes_noted_and_keeps_every_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-itunes");
    let front = id3v2(&[
        ("COMM", b"\0engiTunNORM\0 00000101 00000202"),
        ("COMM", b"\0eng\0Real"),
        ("TPUB", b"\0L1\0L2"),
    ]);
    let track = Track::other(&dir, "triangles-16.ape", &front, &[]);
    let before = crate::scanner::read_one(&track.path).unwrap();
    assert_eq!(before.text_tags.get(TextTag::Label), "L1; L2");
    track.commit(&[set(Field::Title, "New")]);
    let after = crate::scanner::read_one(&track.path).unwrap();
    assert_eq!(after.text_tags, before.text_tags);
    assert_eq!(track.value(&Field::Comment).as_deref(), Some("Real"));
}

#[test]
fn a_first_ape_tag_takes_over_a_rating_and_the_fields_a_listener_named() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-custom");
    let front = id3v2(&[
        ("TIT2", b"\0Old"),
        ("POPM", b"Windows Media Player 9 Series\0\xC4\0\0\0\x05"),
        ("TXXX", b"\0Mood\0Calm"),
        ("TXXX", b"\0replaygain_track_gain\0-3.20 dB"),
        // An APE tag can't have a key this short.
        ("TXXX", b"\0X\0lost"),
    ]);
    let track = Track::other(&dir, "triangles-16.ape", &front, &[]);
    let shown = || {
        let row = crate::scanner::read_one(&track.path).unwrap();
        let unknown = read_unknown(&track.path).unwrap();
        (row.rating, row.replay_gain.track_db, unknown)
    };
    let before = shown();
    let mood = ("Mood".to_string(), UnknownValue::Text("Calm".into()));
    assert_eq!(before, (80, Some(-3.2), vec![mood]));

    track.commit(&[set(Field::Title, "New")]);
    assert_eq!(shown(), before);
    let tail = Tail::read(&track.path).unwrap();
    let text = |key| text_of(&tail.items, key);
    assert_eq!(text("Rating").as_deref(), Some("4"));
    assert_eq!(text("Mood").as_deref(), Some("Calm"));
}

/// The title behind it would come back if the tag went with its last field.
#[test]
fn a_cleared_field_stays_cleared_over_a_tag_of_another_kind() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-cleared");
    let last = id3v1("Old");
    let own = tag(&[("Title", TEXT, b"New")], true);
    for behind in [&[&own[..], &last][..], &[&last]] {
        let track = Track::new(&dir, "track.wv", behind);
        track.commit(&[clear(Field::Title)]);
        assert_eq!(track.behind(), [tag(&[], true), last.clone()].concat());
        assert_eq!(read(&track.path).unwrap(), []);
        assert_eq!(
            crate::scanner::read_one(&track.path).unwrap().title,
            "track"
        );

        track.commit(&[set(Field::Title, "Newer")]);
        let items: [RawItem<'_>; 1] = [("Title", TEXT, b"Newer")];
        assert_eq!(track.behind(), [tag(&items, true), last.clone()].concat());
    }
}

/// Of two items with one key, readers take the last that isn't empty.
#[test]
fn a_number_there_twice_or_with_a_nul_still_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-numbers");
    for items in [
        &[("Track", TEXT, &b"1/9"[..]), ("TRACK", TEXT, b"3/12")][..],
        &[("Track", TEXT, b"3/12"), ("Track", TEXT, b"")],
        &[("Track", TEXT, b"3/12\0")],
        // The NUL and the space of version 1 taggers in Russia.
        &[("Track", TEXT, b"3\xA0/12")],
    ] {
        let track = Track::new(&dir, "track.wv", &[&tag(items, true)]);
        track.commit(&[set(Field::TrackNo, "4")]);
        let found = track.behind();
        let edited: [RawItem<'_>; 1] = [("Track", TEXT, b"4/12")];
        assert_eq!(found, tag(&edited, true));
    }
}

/// 128 bytes before the end, where an ID3v1 tag would start, this one's header says `TAG`.
#[test]
fn an_ape_tag_is_not_taken_for_an_id3v1_one() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-131");
    let title = "x".repeat(131 - 64 - 8 - 6);
    let whole = tag(&[("Title", TEXT, title.as_bytes())], true);
    assert_eq!(whole.len(), 131);
    let files = [
        Track::new(&dir, "track.wv", &[]),
        Track::other(&dir, "triangles-16.ape", &[], &[]),
    ];
    for track in files {
        track.commit(&[set(Field::Title, &title)]);
        assert_eq!(track.behind(), whole);
        let row = crate::scanner::read_one(&track.path).unwrap();
        assert_eq!((&row.title, &row.artist[..]), (&title, ""));
        track.commit(&[clear(Field::Title)]);
        assert!(track.behind().is_empty());
    }
}

#[test]
fn a_damaged_tag_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-damaged");
    let items: [RawItem<'_>; 2] = [("Title", TEXT, b"Old"), ("Artist", TEXT, b"Ida Berg")];
    let whole = tag(&items, true);
    let footer = whole.len() - 32;

    // The footer's size and item count, then the first item's length.
    for (at, value) in [
        (footer + 12, 8),
        (footer + 12, u32::MAX),
        (footer + 16, 1),
        (footer + 16, 9),
        (32, 400),
    ] {
        let mut broken = whole.clone();
        broken[at..at + 4].copy_from_slice(&value.to_le_bytes());
        let files = [
            (Track::new(&dir, "track.wv", &[&broken]), 500),
            (Track::other(&dir, "triangles-32.ape", &[], &[&broken]), 63),
        ];
        for (track, length) in files {
            track.refuses(&[set(Field::Title, "New")]);
            // The library still knows how long it plays.
            let row = crate::scanner::read_one(&track.path).unwrap();
            assert_eq!(row.duration_ms, length);
        }
    }
}

#[test]
fn the_check_catches_an_item_that_changed_on_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-check");
    let last = id3v1("Old");
    let before: [RawItem<'_>; 2] = [("Title", TEXT, b"Old"), ("Artist", TEXT, b"Ida Berg")];
    let track = Track::new(&dir, "before.wv", &[&tag(&before, true), &last]);
    let before = Tail::read(&track.path).unwrap();
    let verdict = |items: &[RawItem<'_>], last: &[u8]| {
        let after = Track::new(&dir, "after.wv", &[&tag(items, true), last]);
        verify_ape(&before, &after.path, &[set(Field::Title, "New")], &[])
    };

    let artist: RawItem<'_> = ("Artist", TEXT, b"Ida Berg");
    verdict(&[("Title", TEXT, b"New"), artist], &last).unwrap();
    for (wrong, last) in [
        (vec![("Title", TEXT, &b"New"[..])], &last),
        (vec![("Artist", TEXT, b"Ida")], &last),
        (vec![("Artist", READ_ONLY, b"Ida Berg")], &last),
        (vec![artist, ("Extra", TEXT, b"value")], &last),
        (vec![artist], &id3v1("New")),
    ] {
        verdict(&wrong, last).unwrap_err();
    }
}

/// Monkey's Audio of integers, of floats, which start with another magic, and from 2002, with the
/// older header. Then Musepack in its two versions.
const OTHERS: [(&str, u8, u32); 5] = [
    ("triangles-16.ape", 16, 1_814),
    ("triangles-float.ape", 32, 136),
    ("triangles-old.ape", 16, 136),
    ("triangles-sv7.mpc", 0, 522),
    ("triangles-sv8.mpc", 0, 500),
];

#[test]
fn a_file_of_another_kind_takes_every_field() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "monkeys-fields");
    for (source, depth, length) in OTHERS {
        let track = Track::other(&dir, source, &[], &[]);
        let bare = crate::scanner::read_one(&track.path).unwrap();
        let (name, extension) = source.split_once('.').unwrap();
        assert_eq!(bare.title, name);
        let codec = match extension {
            "mpc" => "musepack",
            other => other,
        };
        assert_eq!(bare.codec, codec);
        assert_eq!((bare.sample_rate_hz, bare.bit_depth), (44_100, depth));
        assert_eq!(bare.duration_ms, length);
        assert!(bare.bitrate_kbps > 0);

        let mut changes: Vec<Change> = (every_field().into_iter())
            .map(|(field, value)| set(field, value))
            .collect();
        changes.push(tempo_change(127.6));
        track.commit(&changes);
        for (field, value) in every_field() {
            if !matches!(field, Field::ReplayGain(_)) {
                assert_eq!(track.value(&field).as_deref(), Some(value), "{field:?}");
            }
        }

        let found = crate::scanner::read_one(&track.path).unwrap();
        assert_eq!(
            (found.title, found.artist),
            ("Élan".into(), "Ida Berg".into())
        );
        assert_eq!((found.track_no, found.disc_no, found.year), (3, 2, 2004));
        assert_eq!((found.rating, found.bpm), (75, Some(128.0)));
        assert_eq!(found.replay_gain.track_db, Some(-7.35));
        assert_eq!(found.duration_ms, length, "the tag isn't audio");

        let gone: Vec<Change> = every_field().into_iter().map(|(f, _)| clear(f)).collect();
        track.commit(&gone);
        track.commit(&[clear(Field::Tempo)]);
        assert_eq!(read(&track.path).unwrap(), []);
        assert!(track.behind().is_empty(), "an empty tag isn't written");
    }
}

#[test]
fn a_file_of_another_kind_takes_covers() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "monkeys-covers");
    for (source, ..) in OTHERS {
        let track = Track::other(&dir, source, &[], &[]);
        assert_eq!(picture_kinds(&track.path), PicKind::ALL);
        let all = PicKind::ALL.map(|kind| cover(kind, Some(jpeg(kind as u8))));
        commit_with(&track.path, &[], &all).unwrap();
        let found: Vec<_> = read_pictures(&track.path).unwrap();
        let found = found.into_iter().map(|(kind, data, _)| (kind, data));
        assert!(found.eq(PicKind::ALL.map(|kind| (kind, jpeg(kind as u8)))));
        let (image, _) = crate::art::cover_art(&track.path).unwrap();
        assert_eq!(image, jpeg(PicKind::Front as u8));

        let none = PicKind::ALL.map(|kind| cover(kind, None));
        commit_with(&track.path, &[], &none).unwrap();
        assert!(track.behind().is_empty());
        assert_eq!(crate::art::cover_art(&track.path), None);
    }
}

#[test]
fn tags_of_other_kinds_around_a_monkeys_audio_file_stay_as_they_are() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "monkeys-others");
    let front = id3v2(&[("TIT2", b"\0In front")]);
    let last = id3v1("Behind");

    for (source, ..) in OTHERS {
        let items: [RawItem<'_>; 1] = [("Dummy", BINARY, &[1, 2])];
        let track = Track::other(&dir, source, &front, &[&tag(&items, true), &last]);
        track.commit(&[set(Field::Title, "New")]);
        let expected: [RawItem<'_>; 2] = [items[0], ("Title", TEXT, b"New")];
        assert_eq!(
            track.behind(),
            [tag(&expected, true), last.clone()].concat()
        );
        assert_eq!(crate::scanner::read_one(&track.path).unwrap().title, "New");
    }
}

/// It had no header, and its text the encoding of the system and a NUL at the end.
#[test]
fn the_first_version_of_the_tag_reads_and_becomes_the_second() {
    let tmp = tempfile::tempdir().unwrap();
    let image = [b"front.jpg\0", &jpeg(1)[..]].concat();
    let items: [RawItem<'_>; 7] = [
        ("Title", TEXT, b"\xC9lan\0"),
        ("Artist", TEXT, b"L\x92\xCEle\0"),
        ("Track", TEXT, b"3/12\0"),
        ("Year", TEXT, b"2002\0"),
        ("Cover Art (Front)", TEXT, &image),
        // Windows-1250 and 1251, which it takes for others.
        ("Composer", TEXT, b"\x8Da\x9Ek\xFD\0"),
        ("Comment", TEXT, b"\xCF\xE5\xF1\xED\xFF\0"),
    ];
    let mut old = tag(&items, false);
    let version = old.len() - 24;
    old[version..version + 4].copy_from_slice(&1000u32.to_le_bytes());

    let dir = scratch(&tmp, "monkeys-first");
    let track = Track::other(&dir, "triangles-old.ape", &[], &[&old, &id3v1("lan")]);
    let found = crate::scanner::read_one(&track.path).unwrap();
    assert_eq!((&found.title[..], &found.artist[..]), ("Élan", "L’Île"));
    assert_eq!((found.track_no, found.year), (3, 2002));
    assert_eq!(found.duration_ms, 136);

    track.commit(&[set(Field::Album, "Première")]);
    let expected: [RawItem<'_>; 8] = [
        ("Title", TEXT, b"\xC9lan"),
        ("Artist", TEXT, b"L\x92\xCEle"),
        ("Track", TEXT, b"3/12"),
        ("Year", TEXT, b"2002"),
        ("Cover Art (Front)", BINARY, &image),
        ("Composer", TEXT, b"\x8Da\x9Ek\xFD"),
        ("Comment", TEXT, b"\xCF\xE5\xF1\xED\xFF"),
        ("Album", TEXT, "Première".as_bytes()),
    ];
    assert_eq!(
        track.behind(),
        [tag(&expected, true), id3v1("lan")].concat()
    );
    let after = crate::scanner::read_one(&track.path).unwrap();
    assert_eq!((after.title, after.artist), (found.title, found.artist));
}

/// The bytes of one alphabet read as another make words of neither.
#[test]
fn a_tag_reads_in_the_alphabet_it_was_written_in_before_and_after_an_edit() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-alphabet");
    let russian: [RawItem<'_>; 3] = [
        ("Title", TEXT, b"\xCF\xE5\xF1\xED\xFF"),
        ("Artist", TEXT, b"\xCA\xE8\xED\xEE"),
        (
            "Album",
            TEXT,
            b"\xC3\xF0\xF3\xEF\xEF\xE0 \xEA\xF0\xEE\xE2\xE8",
        ),
    ];
    let czech: [RawItem<'_>; 3] = [
        ("Title", TEXT, b"P\xF8\xEDhody li\x9Aky Bystrou\x9Aky"),
        ("Artist", TEXT, b"Leo\x9A Jan\xE1\xE8ek"),
        ("Album", TEXT, b"M\xECs\xED\xE8ku na nebi"),
    ];
    for (items, read) in [
        (russian, ["Песня", "Кино", "Группа крови"]),
        (
            czech,
            [
                "Příhody lišky Bystroušky",
                "Leoš Janáček",
                "Měsíčku na nebi",
            ],
        ),
    ] {
        let track = Track::new(&dir, "track.wv", &[&tag(&items, true)]);
        let shown = || {
            let row = crate::scanner::read_one(&track.path).unwrap();
            [row.title, row.artist, row.album]
        };
        assert_eq!(shown(), read);
        track.commit(&[set(Field::Title, "Новая")]);
        assert_eq!(shown(), ["Новая", read[1], read[2]]);
        let mut expected = items;
        expected[0].2 = "Новая".as_bytes();
        assert_eq!(track.behind(), tag(&expected, true));
    }
}

/// The one text left in the old encoding is too short to tell by itself.
#[test]
fn a_title_reads_the_same_once_the_artist_beside_it_is_edited() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-alphabet-artist");
    let titles: [(&[u8], &str); 3] = [
        (
            b"M\xECs\xED\xE8ku na nebi hlubok\xE9m",
            "Měsíčku na nebi hlubokém",
        ),
        (b"V\xE8elka M\xE1ja", "Včelka Mája"),
        (b"T\xF8i sestry", "Tři sestry"),
    ];
    for (stored, title) in titles {
        let items: [RawItem<'_>; 2] = [
            ("Title", TEXT, stored),
            ("Artist", TEXT, b"Leo\x9A Jan\xE1\xE8ek"),
        ];
        let track = Track::new(&dir, "track.wv", &[&tag(&items, true)]);
        assert_eq!(track.value(&Field::Title).as_deref(), Some(title));
        assert_eq!(track.value(&Field::Artist).as_deref(), Some("Leoš Janáček"));

        for artist in ["Leoš Janáček", "Antonín Dvořák"] {
            track.commit(&[set(Field::Artist, artist)]);
            assert_eq!(track.value(&Field::Title).as_deref(), Some(title));
            assert_eq!(track.value(&Field::Artist).as_deref(), Some(artist));
        }
    }
}

#[test]
fn a_byte_order_mark_is_not_part_of_a_text() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-mark");
    let items: [RawItem<'_>; 3] = [
        ("Title", TEXT, b"\xEF\xBB\xBFPlain"),
        ("Artist", TEXT, "\u{feff}Élan".as_bytes()),
        ("Album", TEXT, b"\xFF\xFEO\0n\0e\0"),
    ];
    let track = Track::new(&dir, "track.wv", &[&tag(&items, true)]);
    let row = crate::scanner::read_one(&track.path).unwrap();
    assert_eq!([row.title, row.artist, row.album], ["Plain", "Élan", "One"]);
    track.commit(&[set(Field::Genre, "Rock")]);
    let expected = [&items[..], &[("Genre", TEXT, b"Rock")]].concat();
    assert_eq!(track.behind(), tag(&expected, true));
}

/// Taggers did write it into version 2, which is UTF-8 by its own rules.
#[test]
fn text_that_is_not_utf_8_reads_and_keeps_its_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-text");
    let image = [b"front.jpg\0", &jpeg(1)[..]].concat();
    let items: [RawItem<'_>; 4] = [
        ("Title", TEXT, b"M\xE9lodies"),
        ("Artist", TEXT, "Élan".as_bytes()),
        ("Album", TEXT, b"\x83\x81\x83\x8D\x83\x66\x83\x42"),
        ("Cover Art (Front)", BINARY, &image),
    ];
    for source in ["track.wv", "triangles-16.ape", "triangles-sv7.mpc"] {
        let behind = tag(&items, true);
        let track = match source.ends_with("wv") {
            true => Track::new(&dir, source, &[&behind]),
            false => Track::other(&dir, source, &[], &[&behind]),
        };
        let found = crate::scanner::read_one(&track.path).unwrap();
        assert_eq!(
            [&found.title[..], &found.artist, &found.album],
            ["Mélodies", "Élan", "メロディ"]
        );
        assert!(found.duration_ms > 0, "{source}");
        assert_eq!(read_pictures(&track.path).unwrap().len(), 1, "{source}");

        track.commit(&[set(Field::Artist, "Ida Berg")]);
        let mut expected = items;
        expected[1].2 = b"Ida Berg";
        assert_eq!(track.behind(), tag(&expected, true), "{source}");
    }
}

#[test]
fn a_file_behind_two_id3v2_tags_shows_the_last_and_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "ape-two");
    let front = [
        id3v2(&[("TIT2", b"\0First")]),
        id3v2(&[("TIT2", b"\0Second"), ("TPE1", b"\0Ida Berg")]),
    ];
    for source in [
        "triangles-16.ape",
        "triangles-float.ape",
        "triangles-sv7.mpc",
    ] {
        let track = Track::other(&dir, source, &front.concat(), &[]);
        assert_eq!(track.value(&Field::Title).as_deref(), Some("Second"));
        track.commit(&[set(Field::Album, "New")]);
        for (field, value) in [
            (Field::Title, "Second"),
            (Field::Artist, "Ida Berg"),
            (Field::Album, "New"),
        ] {
            assert_eq!(track.value(&field).as_deref(), Some(value), "{source}");
        }
    }
}

/// Musepack's own tools put it there, version 7 as a gain and version 8 as how loud it is.
#[test]
fn the_gain_in_a_musepack_header_shows_until_a_tag_has_one() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "musepack-gain");
    for source in ["triangles-sv7.mpc", "triangles-sv8.mpc"] {
        let track = Track::other(&dir, source, &id3v2(&[("TIT2", b"\0Song")]), &[]);
        assert!(!read_gain(&track.path).any());

        let mut file = fs::read(&track.path).unwrap();
        let find = |magic: &[u8]| file.windows(magic.len()).position(|at| at == magic);
        let (at, stored) = match find(b"MP+") {
            Some(start) => (
                start + 12,
                [0x4000u16.to_le(), (-735i16 as u16).to_le(), 0, 0],
            ),
            None => {
                let loud = ((64.82 + 7.35) * 256.0f32).round() as u16;
                let peak = (16_384f32.log10() * 20.0 * 256.0).round() as u16;
                (find(b"RG").unwrap() + 4, [loud.to_be(), peak.to_be(), 0, 0])
            }
        };
        file[at..at + 8].copy_from_slice(&stored.map(u16::to_ne_bytes).concat());
        fs::write(&track.path, &file).unwrap();
        let near = |found: Option<f32>, value: f32| (found.unwrap() - value).abs() < 0.01;
        let gain = read_gain(&track.path);
        assert!(
            near(gain.track_db, -7.35) && near(gain.track_peak, 0.5),
            "{gain:?}"
        );
        assert_eq!((gain.album_db, gain.album_peak), (None, None));

        let album = ReplayGain {
            album_db: Some(-3.0),
            ..ReplayGain::default()
        };
        commit(&track.path, &replay_gain_additions(&track.path, album)).unwrap();
        let gain = read_gain(&track.path);
        assert!(
            near(gain.track_db, -7.35) && near(gain.album_db, -3.0),
            "{gain:?}"
        );

        commit_replay_gain(&track.path, album).unwrap();
        assert_eq!(read_gain(&track.path), album);
    }
}

/// A library can be on a server, where each byte of the audio has to come over the network.
#[test]
fn the_gain_of_a_musepack_file_reads_without_the_audio() {
    let mut file = fs::read(fixture("triangles-sv8.mpc")).unwrap();
    let find = |key: &[u8]| file.windows(2).position(|at| at == key).unwrap();
    let (gain, audio) = (find(b"RG"), find(b"AP"));
    file[gain + 4..gain + 6].copy_from_slice(&(70u16 * 256).to_be_bytes());
    file.truncate(audio + 3);

    let mut file = std::io::Cursor::new(file);
    let found = crate::ape::musepack_gain(&mut file).unwrap();
    assert!((found.track_db.unwrap() + 5.18).abs() < 0.01, "{found:?}");

    // One that says nothing of it is known from the first audio packet on.
    let mut file = file.into_inner();
    file[gain] = b'X';
    let mut file = std::io::Cursor::new(file);
    assert_eq!(crate::ape::musepack_gain(&mut file), None);
    assert_eq!(file.position(), audio as u64 + 3);
}

/// They have no magic, and the first bytes that look like a frame make lofty take one for an MP3.
#[test]
fn a_musepack_file_from_before_version_7_reads_and_takes_no_edit() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "musepack-old");
    for version in 4..=6u32 {
        // 180 kbit/s, 26 bands and 200 frames, then audio with what an MP3 frame starts with.
        let head = 180 << 23 | version << 11 | 26 << 6 | 1;
        let frames: u32 = if version < 5 { 200 << 16 } else { 200 };
        let mut file = [head, frames].map(u32::to_le_bytes).concat();
        file.resize(100, 0x5a);
        file.extend([0xff, 0xfb, 0x90, 0]);
        file.resize(20_000, 0x5a);
        let items: [RawItem<'_>; 1] = [("Title", TEXT, b"Old")];
        file.extend(tag(&items, true));
        let path = dir.join("old.mpc");
        fs::write(&path, &file).unwrap();

        let row = crate::scanner::read_one(&path).unwrap();
        assert_eq!((&row.title[..], &row.codec[..]), ("Old", "musepack"));
        let refused = commit(&path, &[set(Field::Title, "New")]).unwrap_err();
        assert_eq!(refused.refusal(), Some(&Refusal::OldMusepack));
        assert!(fs::read(&path).unwrap() == file);
    }
}

fn read_gain(path: &Path) -> ReplayGain {
    crate::scanner::read_one(path).unwrap().replay_gain
}
