use std::path::PathBuf;

use super::super::{
    Failure, GainKind, PicKind, UnknownValue, commit, commit_with, picture_kinds, read,
    read_pictures, read_unknown, scratch, takes_tempo, tempo_change, tmp_path, wavpack_file,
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

struct Track {
    path: PathBuf,
    audio: Vec<u8>,
}

impl Track {
    fn new(dir: &Path, name: &str, behind: &[&[u8]]) -> Track {
        let path = wavpack_file(dir, name);
        let audio = fs::read(&path).unwrap();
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
        (footer + 16, 9),
        (footer + 16, 1),
        (32, 400),
    ] {
        let mut broken = whole.clone();
        broken[at..at + 4].copy_from_slice(&value.to_le_bytes());
        Track::new(&dir, "track.wv", &[&broken]).refuses(&[set(Field::Title, "New")]);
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
