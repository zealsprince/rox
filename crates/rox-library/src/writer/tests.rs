use super::commit::{STALE_CLONE, commit_linked, stale_clone};
use super::id3::{PlainFrame, plain_frame, verify_id3};
use super::mp4::{ITUNES_MEAN, atom_children, ilst_key, is_fmps_atom, verify_mp4};
use super::numbers::{numbers, verify_numbers};
use super::read::embedded_pictures;
use super::*;
use crate::embed_tag;
use lofty::id3::v2::Frame;
use lofty::mp4::Ilst;
use lofty::ogg::OggPictureStorage;
use std::borrow::Cow;

pub(crate) fn scratch(tmp: &tempfile::TempDir, name: &str) -> PathBuf {
    let dir = tmp.path().join(format!("rox-writer-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn set(field: Field, value: &str) -> Change {
    Change {
        field,
        value: Some(value.to_string()),
    }
}

fn clear(field: Field) -> Change {
    Change { field, value: None }
}

fn mpeg_audio() -> Vec<u8> {
    let mut audio = Vec::new();
    for frame in 0..3u32 {
        audio.extend([0xFF, 0xFB, 0x90, 0x00]);
        audio.extend((0..413u32).map(|i| ((frame * 413 + i) * 7 % 251) as u8));
    }
    audio
}

pub(crate) fn mp3_file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, mpeg_audio()).unwrap();
    path
}

pub(crate) fn flac_file(dir: &Path, name: &str) -> PathBuf {
    let mut bytes = b"fLaC".to_vec();
    bytes.extend([0x80, 0, 0, 34]);
    let mut info = [0u8; 34];
    info[..4].copy_from_slice(&[0x10, 0x00, 0x10, 0x00]);
    info[10..18].copy_from_slice(&[0x0A, 0xC4, 0x42, 0xF0, 0, 0, 0, 0]);
    bytes.extend(info);
    bytes.extend((0..600u32).map(|i| (i * 11 % 253) as u8));
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn opus_fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../rox-playback/tests/fixtures/tone-440.opus")
}

pub(crate) fn opus_file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::copy(opus_fixture(), &path).unwrap();
    path
}

pub(crate) fn wavpack_file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::copy(fixture("triangles-16.wv"), &path).unwrap();
    path
}

pub(crate) fn ape_file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::copy(fixture("triangles-16.ape"), &path).unwrap();
    path
}

pub(crate) fn musepack_file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::copy(fixture("triangles-sv7.mpc"), &path).unwrap();
    path
}

pub(super) fn fixture(name: &str) -> PathBuf {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rox-playback/tests/fixtures");
    fixtures.join(name)
}

fn m4a_atom(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

fn m4a_audio() -> Vec<u8> {
    (0..1024u32).map(|i| (i * 13 % 251) as u8).collect()
}

fn m4a_mvhd() -> Vec<u8> {
    let mut payload = vec![0u8; 100];
    payload[12..16].copy_from_slice(&44_100u32.to_be_bytes());
    m4a_atom(b"mvhd", &payload)
}

fn m4a_bytes(moov_children: &[Vec<u8>]) -> Vec<u8> {
    let mut moov = Vec::new();
    for child in moov_children {
        moov.extend_from_slice(child);
    }
    let mut out = m4a_atom(b"ftyp", b"M4A \0\0\0\0M4A mp42isom");
    out.extend(m4a_atom(b"moov", &moov));
    out.extend(m4a_atom(b"mdat", &m4a_audio()));
    out
}

pub(crate) fn m4a_file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, m4a_bytes(&[m4a_mvhd()])).unwrap();
    path
}

fn m4a_moof(tfhd_flags: u32) -> Vec<u8> {
    let mut tfhd = tfhd_flags.to_be_bytes().to_vec();
    tfhd.extend_from_slice(&1u32.to_be_bytes());
    if tfhd_flags & 1 != 0 {
        tfhd.extend_from_slice(&[0u8; 8]);
    }
    m4a_atom(b"moof", &m4a_atom(b"traf", &m4a_atom(b"tfhd", &tfhd)))
}

fn m4a_fragmented_bytes(tfhd_flags: u32) -> Vec<u8> {
    let mvex = m4a_atom(b"mvex", &m4a_atom(b"mehd", &[0, 0, 0, 0, 0, 1, 0, 0]));
    let mut moov = m4a_mvhd();
    moov.extend(mvex);
    let mut out = m4a_atom(b"ftyp", b"isom\0\0\0\0iso5");
    out.extend(m4a_atom(b"moov", &moov));
    out.extend(m4a_moof(tfhd_flags));
    out.extend(m4a_atom(b"mdat", &m4a_audio()));
    out
}

fn atoms_under(path: &Path, key: &str) -> Vec<String> {
    parse_mp4(path)
        .unwrap()
        .ilst()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|atom| ilst_key(atom.ident()) == key)
        .flat_map(|atom| atom.into_data())
        .filter_map(|data| atom_text(&data))
        .collect()
}

fn value_of(fields: &[(Field, String)], field: &Field) -> Option<String> {
    fields
        .iter()
        .find(|(f, _)| f == field)
        .map(|(_, v)| v.clone())
}

fn unknown_of(rows: &[(String, UnknownValue)], key: &str) -> Option<UnknownValue> {
    rows.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

fn text_of(rows: &[(String, UnknownValue)], key: &str) -> Option<String> {
    match unknown_of(rows, key) {
        Some(UnknownValue::Text(text)) => Some(text),
        _ => None,
    }
}

#[test]
fn mp3_unknown_tags_cover_the_three_tiers() {
    use lofty::TextEncoding;
    use lofty::id3::v2::{
        BinaryFrame, ExtendedTextFrame, FrameId, Id3v2Tag, PrivateFrame, TextInformationFrame,
    };

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "mp3-unknown");
    let path = mp3_file(&dir, "track.mp3");
    let txxx = |description: &str, content: &str| {
        Frame::UserText(ExtendedTextFrame::new(
            TextEncoding::UTF8,
            description.to_string(),
            content.to_string(),
        ))
    };
    let mut tag = Id3v2Tag::default();
    tag.insert(Frame::Text(TextInformationFrame::new(
        FrameId::Valid(Cow::Borrowed("TIT2")),
        TextEncoding::UTF8,
        "Known",
    )));
    tag.insert(txxx("MY NOTE", "kept"));
    tag.insert(Frame::Text(TextInformationFrame::new(
        FrameId::Valid(Cow::Borrowed("TBPM")),
        TextEncoding::UTF8,
        "128",
    )));
    tag.insert(txxx("MusicBrainz Artist Id", "f4ab-1"));
    tag.insert(txxx("REPLAYGAIN_TRACK_GAIN", "-7.35 dB"));
    tag.insert(txxx(rating::FMPS_KEY, "0.8"));
    tag.insert(txxx(&embed_tag::key("test-model"), "v1;dim=2;f16;AAAA"));
    tag.insert(Frame::Private(PrivateFrame::new(
        "rox.test",
        vec![7u8; 1500],
    )));
    tag.insert(Frame::Binary(BinaryFrame::new(
        FrameId::Valid(Cow::Borrowed("GEOB")),
        vec![3u8; 2048],
    )));
    tag.save_to_path(&path, WriteOptions::default()).unwrap();

    let rows = read_unknown(&path).unwrap();
    assert_eq!(text_of(&rows, "MY NOTE").as_deref(), Some("kept"));
    assert_eq!(text_of(&rows, "TBPM").as_deref(), Some("128"));
    assert_eq!(
        text_of(&rows, "MusicBrainz Artist Id").as_deref(),
        Some("f4ab-1")
    );
    assert_eq!(
        unknown_of(&rows, "PRIV:rox.test"),
        Some(UnknownValue::Binary(1500))
    );
    assert_eq!(unknown_of(&rows, "GEOB"), Some(UnknownValue::Binary(2048)));
    assert_eq!(
        unknown_of(&rows, "PRIV:rox.test").unwrap().display(),
        "1.5 KB binary"
    );
    for key in [
        "TIT2",
        "REPLAYGAIN_TRACK_GAIN",
        rating::FMPS_KEY,
        &embed_tag::key("test-model"),
    ] {
        assert!(
            unknown_of(&rows, key).is_none(),
            "{key} must stay out of the unknown list"
        );
    }
}

#[test]
fn flac_unknown_tags_cover_the_tiers_and_exclusions() {
    use lofty::ogg::VorbisComments;

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "flac-unknown");
    let path = flac_file(&dir, "track.flac");
    let mut tag = VorbisComments::default();
    tag.push("TITLE".into(), "Known".into());
    tag.push("MY NOTE".into(), "kept".into());
    tag.push("BPM".into(), "128".into());
    tag.push("MUSICBRAINZ_ARTISTID".into(), "f4ab-1".into());
    tag.push("REPLAYGAIN_TRACK_GAIN".into(), "-7.35 dB".into());
    tag.push(rating::FMPS_KEY.into(), "0.8".into());
    tag.push("RATING:rox@example.com".into(), "196".into());
    tag.push(embed_tag::key("test-model"), "v1;dim=2;f16;AAAA".into());
    tag.save_to_path(&path, WriteOptions::default()).unwrap();

    let rows = read_unknown(&path).unwrap();
    assert_eq!(text_of(&rows, "MY NOTE").as_deref(), Some("kept"));
    assert_eq!(text_of(&rows, "BPM").as_deref(), Some("128"));
    assert_eq!(
        text_of(&rows, "MUSICBRAINZ_ARTISTID").as_deref(),
        Some("f4ab-1")
    );
    for key in [
        "TITLE",
        "REPLAYGAIN_TRACK_GAIN",
        rating::FMPS_KEY,
        "RATING:rox@example.com",
        &embed_tag::key("test-model"),
        "ENCODER",
    ] {
        assert!(
            unknown_of(&rows, key).is_none(),
            "{key} must stay out of the unknown list"
        );
    }
}

#[test]
fn mp3_unknown_edits_address_every_tier() {
    use lofty::TextEncoding;
    use lofty::id3::v2::{
        ExtendedTextFrame, FrameId, Id3v2Tag, PrivateFrame, TextInformationFrame,
    };

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "mp3-unknown-edit");
    let path = mp3_file(&dir, "track.mp3");
    let mut tag = Id3v2Tag::default();
    tag.insert(Frame::UserText(ExtendedTextFrame::new(
        TextEncoding::UTF8,
        "MY NOTE".to_string(),
        "old".to_string(),
    )));
    tag.insert(Frame::Text(TextInformationFrame::new(
        FrameId::Valid(Cow::Borrowed("TBPM")),
        TextEncoding::UTF8,
        "128",
    )));
    tag.insert(Frame::Private(PrivateFrame::new("rox.test", vec![7u8; 64])));
    tag.save_to_path(&path, WriteOptions::default()).unwrap();

    commit(
        &path,
        &[
            set(Field::Unknown("MY NOTE".into()), "new"),
            set(Field::Unknown("TBPM".into()), "90"),
        ],
    )
    .unwrap();
    let rows = read_unknown(&path).unwrap();
    assert_eq!(text_of(&rows, "MY NOTE").as_deref(), Some("new"));
    assert_eq!(text_of(&rows, "TBPM").as_deref(), Some("90"));
    let tag = parse_mpeg(&path).unwrap().id3v2().cloned().unwrap();
    assert!(
        tag.get_user_text("TBPM").is_none(),
        "a mapped set must not leave a TXXX twin"
    );

    commit(
        &path,
        &[
            clear(Field::Unknown("MY NOTE".into())),
            clear(Field::Unknown("TBPM".into())),
            clear(Field::Unknown("PRIV:rox.test".into())),
        ],
    )
    .unwrap();
    let rows = read_unknown(&path).unwrap();
    for key in ["MY NOTE", "TBPM", "PRIV:rox.test"] {
        assert!(unknown_of(&rows, key).is_none(), "{key} should be gone");
    }
}

#[test]
fn flac_unknown_edits_write_and_clear_by_key() {
    use lofty::ogg::VorbisComments;

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "flac-unknown-edit");
    let path = flac_file(&dir, "track.flac");
    let mut tag = VorbisComments::default();
    tag.push("MY NOTE".into(), "old".into());
    tag.push("BPM".into(), "128".into());
    tag.save_to_path(&path, WriteOptions::default()).unwrap();

    commit(
        &path,
        &[
            set(Field::Unknown("MY NOTE".into()), "new"),
            set(Field::Unknown("BPM".into()), "90"),
        ],
    )
    .unwrap();
    let rows = read_unknown(&path).unwrap();
    assert_eq!(text_of(&rows, "MY NOTE").as_deref(), Some("new"));
    assert_eq!(text_of(&rows, "BPM").as_deref(), Some("90"));

    commit(
        &path,
        &[
            clear(Field::Unknown("MY NOTE".into())),
            clear(Field::Unknown("BPM".into())),
        ],
    )
    .unwrap();
    let rows = read_unknown(&path).unwrap();
    for key in ["MY NOTE", "BPM"] {
        assert!(unknown_of(&rows, key).is_none(), "{key} should be gone");
    }
}

/// The value of a row whatever case its key is in.
fn text_any_case(rows: &[(String, UnknownValue)], key: &str) -> Option<String> {
    rows.iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .and_then(|(_, v)| match v {
            UnknownValue::Text(text) => Some(text.clone()),
            UnknownValue::Binary(_) => None,
        })
}

#[test]
fn a_name_the_format_spells_its_own_way_still_saves() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "unknown-mapped-case");
    let files = [
        mp3_file(&dir, "track.mp3"),
        flac_file(&dir, "track.flac"),
        m4a_file(&dir, "track.m4a"),
    ];

    for path in &files {
        for name in ["Mood", "Language", "Situation"] {
            let field = Field::Unknown(name.to_string());

            commit(path, &[set(field.clone(), "one")])
                .unwrap_or_else(|e| panic!("{name} into {path:?}: {e:?}"));
            let rows = read_unknown(path).unwrap();
            assert_eq!(text_any_case(&rows, name).as_deref(), Some("one"));

            // Over itself it replaces, where a second spelling would make a second row.
            commit(path, &[set(field.clone(), "two")])
                .unwrap_or_else(|e| panic!("{name} again into {path:?}: {e:?}"));
            let rows = read_unknown(path).unwrap();
            assert_eq!(text_any_case(&rows, name).as_deref(), Some("two"));

            commit(path, &[clear(field)])
                .unwrap_or_else(|e| panic!("clearing {name} in {path:?}: {e:?}"));
            let rows = read_unknown(path).unwrap();
            assert!(text_any_case(&rows, name).is_none(), "{name} in {path:?}");
        }
    }
}

#[test]
fn unknown_tags_refuse_an_unsupported_format() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "unknown-unsupported");
    let path = dir.join("track.wav");
    let mut bytes = b"RIFF".to_vec();
    bytes.extend(36u32.to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend([1, 0, 1, 0]);
    bytes.extend(44100u32.to_le_bytes());
    bytes.extend(88200u32.to_le_bytes());
    bytes.extend([2, 0, 16, 0]);
    bytes.extend(b"data");
    bytes.extend(0u32.to_le_bytes());
    fs::write(&path, bytes).unwrap();

    assert!(!supported(&path));
    assert!(read_unknown(&path).is_err());
}

#[test]
fn mp3_fields_round_trip_over_untouched_audio() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "mp3-round-trip");
    let path = mp3_file(&dir, "track.mp3");
    commit(
        &path,
        &[
            set(Field::Title, "Ninety"),
            set(Field::Artist, "Nine"),
            set(Field::Year, "2020"),
            set(Field::Custom("ROX_TEST".into()), "kept"),
        ],
    )
    .unwrap();
    let fields = read(&path).unwrap();
    assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some("Ninety"));
    assert_eq!(value_of(&fields, &Field::Artist).as_deref(), Some("Nine"));
    assert_eq!(value_of(&fields, &Field::Year).as_deref(), Some("2020"));
    assert_eq!(
        value_of(&fields, &Field::Custom("ROX_TEST".into())).as_deref(),
        Some("kept")
    );
    let bytes = fs::read(&path).unwrap();
    assert!(bytes.ends_with(&mpeg_audio()), "audio must survive whole");
}

#[test]
fn flac_fields_round_trip_over_untouched_audio() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "flac-round-trip");
    let path = flac_file(&dir, "track.flac");
    commit(
        &path,
        &[
            set(Field::Title, "Stream"),
            set(Field::AlbumArtist, "Info"),
            set(Field::Custom("ROX_TEST".into()), "kept"),
        ],
    )
    .unwrap();
    let fields = read(&path).unwrap();
    assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some("Stream"));
    assert_eq!(
        value_of(&fields, &Field::AlbumArtist).as_deref(),
        Some("Info")
    );
    assert_eq!(
        value_of(&fields, &Field::Custom("ROX_TEST".into())).as_deref(),
        Some("kept")
    );
    let audio: Vec<u8> = (0..600u32).map(|i| (i * 11 % 253) as u8).collect();
    assert!(fs::read(&path).unwrap().ends_with(&audio));
}

#[test]
fn zero_padded_numbers_verify_as_their_integer() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "zero-padded");
    let files = [
        mp3_file(&dir, "track.mp3"),
        flac_file(&dir, "track.flac"),
        m4a_file(&dir, "track.m4a"),
    ];
    for path in &files {
        commit(path, &[set(Field::TrackNo, "01"), set(Field::DiscNo, "02")])
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        // ID3 keeps the text as typed. The others read the number back as an integer.
        let mpeg = path.extension().is_some_and(|e| e == "mp3");
        let (track, disc) = if mpeg { ("01", "02") } else { ("1", "2") };
        let fields = read(path).unwrap();
        assert_eq!(value_of(&fields, &Field::TrackNo).as_deref(), Some(track));
        assert_eq!(value_of(&fields, &Field::DiscNo).as_deref(), Some(disc));
    }
}

#[test]
fn sort_names_round_trip_on_both_carriers() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "sort-names");
    let fields = [
        (Field::TitleSort, "Lemon"),
        (Field::ArtistSort, "Yonezu, Kenshi"),
        (Field::AlbumArtistSort, "Yonezu, Kenshi"),
        (Field::AlbumSort, "Bootleg"),
    ];
    for path in [mp3_file(&dir, "track.mp3"), flac_file(&dir, "track.flac")] {
        let changes: Vec<Change> = fields
            .iter()
            .map(|(field, value)| set(field.clone(), value))
            .collect();
        commit(&path, &changes).unwrap();
        let read_back = read(&path).unwrap();
        for (field, value) in &fields {
            assert_eq!(
                value_of(&read_back, field).as_deref(),
                Some(*value),
                "{field:?} on {}",
                path.display()
            );
        }

        let cleared: Vec<Change> = fields
            .iter()
            .map(|(field, _)| clear(field.clone()))
            .collect();
        commit(&path, &cleared).unwrap();
        let read_back = read(&path).unwrap();
        for (field, _) in &fields {
            assert_eq!(
                value_of(&read_back, field),
                None,
                "{field:?} must clear on {}",
                path.display()
            );
        }
    }
}

#[test]
fn m4a_fields_round_trip_over_untouched_audio() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-round-trip");
    let path = m4a_file(&dir, "track.m4a");
    let fields = [
        (Field::Title, "Lemon"),
        (Field::Artist, "米津玄師"),
        (Field::Album, "Bootleg"),
        (Field::AlbumArtist, "米津玄師"),
        (Field::Genre, "J-Pop"),
        (Field::Year, "2018"),
        (Field::OriginalDate, "1977-05-25"),
        (Field::TrackNo, "3"),
        (Field::DiscNo, "1"),
        (Field::Comment, "kept"),
        (Field::Composer, "Kenshi Yonezu"),
        (Field::TitleSort, "Lemon"),
        (Field::ArtistSort, "Yonezu, Kenshi"),
        (Field::AlbumArtistSort, "Yonezu, Kenshi"),
        (Field::AlbumSort, "Bootleg"),
        (Field::Lyrics, "夢ならばどれほどよかったでしょう"),
        (Field::Custom("ROX_TEST".into()), "kept"),
    ];

    let changes: Vec<Change> = fields
        .iter()
        .map(|(field, value)| set(field.clone(), value))
        .collect();
    commit(&path, &changes).unwrap();
    let read_back = read(&path).unwrap();
    for (field, value) in &fields {
        assert_eq!(
            value_of(&read_back, field).as_deref(),
            Some(*value),
            "{field:?} must read back off the atom it was written to"
        );
    }
    assert!(
        fs::read(&path).unwrap().ends_with(&m4a_audio()),
        "the mdat moved, but its bytes are the same bytes"
    );
    assert_eq!(atoms_under(&path, "©lyr").len(), 1);

    let cleared: Vec<Change> = fields
        .iter()
        .map(|(field, _)| clear(field.clone()))
        .collect();
    commit(&path, &cleared).unwrap();
    let read_back = read(&path).unwrap();
    for (field, _) in &fields {
        assert_eq!(value_of(&read_back, field), None, "{field:?} must clear");
    }
}

#[test]
fn m4a_custom_edits_change_one_atom_rather_than_growing_a_twin() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-custom");
    let path = m4a_file(&dir, "track.m4a");
    let bare = Field::Custom("ROX_TEST".into());
    let owned = Field::Custom("com.rox.test:NOTE".into());

    commit(
        &path,
        &[set(bare.clone(), "first"), set(owned.clone(), "a")],
    )
    .unwrap();
    commit(
        &path,
        &[set(bare.clone(), "second"), set(owned.clone(), "b")],
    )
    .unwrap();

    assert_eq!(atoms_under(&path, "ROX_TEST"), vec!["second".to_string()]);
    assert_eq!(
        atoms_under(&path, "com.rox.test:NOTE"),
        vec!["b".to_string()]
    );
    let fields = read(&path).unwrap();
    assert_eq!(value_of(&fields, &bare).as_deref(), Some("second"));
    assert_eq!(value_of(&fields, &owned).as_deref(), Some("b"));

    commit(&path, &[clear(bare.clone()), clear(owned.clone())]).unwrap();
    assert!(atoms_under(&path, "ROX_TEST").is_empty());
    assert!(atoms_under(&path, "com.rox.test:NOTE").is_empty());
}

#[test]
fn m4a_unknown_tags_read_and_edit_under_one_key() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-unknown");
    let path = m4a_file(&dir, "track.m4a");
    let freeform = |name: &str, value: &str| {
        Atom::new(
            AtomIdent::Freeform {
                mean: Cow::Borrowed(ITUNES_MEAN),
                name: Cow::Owned(name.to_string()),
            },
            AtomData::UTF8(value.to_string()),
        )
    };
    let mut tag = Ilst::default();
    tag.insert(freeform("ISRC", "JPX000000001"));
    tag.insert(Atom::new(
        AtomIdent::Fourcc(*b"\xa9st3"),
        AtomData::UTF8("Sound engineer".to_string()),
    ));
    tag.insert(freeform(rating::FMPS_KEY, "0.8"));
    tag.insert(freeform("replaygain_track_gain", "-7.35 dB"));
    tag.insert(freeform(&embed_tag::key("test-model"), "v1;dim=2;f16;AAAA"));
    tag.save_to_path(&path, WriteOptions::default()).unwrap();

    let rows = read_unknown(&path).unwrap();
    assert_eq!(text_of(&rows, "ISRC").as_deref(), Some("JPX000000001"));
    assert_eq!(text_of(&rows, "©st3").as_deref(), Some("Sound engineer"));
    for key in [
        rating::FMPS_KEY,
        "replaygain_track_gain",
        &embed_tag::key("test-model"),
    ] {
        assert!(
            unknown_of(&rows, key).is_none(),
            "{key} must stay out of the unknown list"
        );
    }

    commit(
        &path,
        &[
            set(Field::Unknown("ISRC".into()), "JPX000000002"),
            set(Field::Unknown("©st3".into()), "Mastering engineer"),
        ],
    )
    .unwrap();
    let rows = read_unknown(&path).unwrap();
    assert_eq!(text_of(&rows, "ISRC").as_deref(), Some("JPX000000002"));
    assert_eq!(
        text_of(&rows, "©st3").as_deref(),
        Some("Mastering engineer")
    );
    assert_eq!(atoms_under(&path, "ISRC").len(), 1);
    assert_eq!(atoms_under(&path, "©st3").len(), 1);

    commit(&path, &[clear(Field::Unknown("©st3".into()))]).unwrap();
    assert!(atoms_under(&path, "©st3").is_empty());
}

#[test]
fn m4a_rating_round_trips_through_fmps_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-rating");
    let path = m4a_file(&dir, "track.m4a");

    commit(&path, &[set(Field::Rating, "7.5")]).unwrap();
    let fields = read(&path).unwrap();
    assert_eq!(value_of(&fields, &Field::Rating).as_deref(), Some("7.5"));
    assert_eq!(rating::read_path(&path), Some(75));
    assert_eq!(
        atoms_under(&path, rating::FMPS_KEY),
        vec!["0.75".to_string()]
    );
    assert_eq!(
        value_of(&fields, &Field::Custom(rating::FMPS_KEY.into())),
        None
    );

    commit(&path, &[clear(Field::Rating)]).unwrap();
    assert_eq!(rating::read_path(&path), None);
    assert!(atoms_under(&path, rating::FMPS_KEY).is_empty());
}

#[test]
fn m4a_rating_edits_a_foreign_mean_fmps_atom_in_place() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-rating-mean");
    let path = m4a_file(&dir, "track.m4a");
    let mut tag = Ilst::default();
    tag.insert(Atom::new(
        AtomIdent::Freeform {
            mean: Cow::Borrowed("org.example.tagger"),
            name: Cow::Borrowed(rating::FMPS_KEY),
        },
        AtomData::UTF8("0.60".to_string()),
    ));
    tag.save_to_path(&path, WriteOptions::default()).unwrap();

    let fields = read(&path).unwrap();
    assert_eq!(value_of(&fields, &Field::Rating).as_deref(), Some("6"));
    assert!(
        !fields.iter().any(|(f, _)| matches!(f, Field::Custom(_))),
        "the rating atom must not surface as a custom row: {fields:?}"
    );
    assert!(read_unknown(&path).unwrap().is_empty());

    commit(&path, &[set(Field::Rating, "7.5")]).unwrap();
    assert_eq!(rating::read_path(&path), Some(75));
    assert_eq!(fmps_atoms(&path), vec!["0.75".to_string()]);
}

fn fmps_atoms(path: &Path) -> Vec<String> {
    parse_mp4(path)
        .unwrap()
        .ilst()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|atom| is_fmps_atom(atom.ident()))
        .flat_map(|atom| atom.into_data())
        .filter_map(|data| atom_text(&data))
        .collect()
}

#[test]
fn m4a_cover_round_trips() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-cover");
    let path = m4a_file(&dir, "track.m4a");

    commit_with(&path, &[], &[set_pic(PicKind::Front, jpeg(0x11))]).unwrap();
    let pictures = read_pictures(&path).unwrap();
    assert_eq!(pictures.len(), 1);
    assert_eq!(pictures[0].0, PicKind::Front);
    assert_eq!(pictures[0].1, jpeg(0x11));

    commit_with(
        &path,
        &[],
        &[PicChange {
            kind: PicKind::Front,
            data: None,
        }],
    )
    .unwrap();
    assert!(read_pictures(&path).unwrap().is_empty());
    assert!(fs::read(&path).unwrap().ends_with(&m4a_audio()));
}

/// An ID3v2.4 tag holding one title, the way some rippers put it in front of a FLAC.
fn id3_prefix() -> Vec<u8> {
    let body = [&[3u8][..], b"Front tag"].concat();
    let mut frame = b"TIT2".to_vec();
    frame.extend(synch(body.len() as u32));
    frame.extend([0, 0]);
    frame.extend(&body);

    let mut tag = b"ID3\x04\x00\x00".to_vec();
    tag.extend(synch(frame.len() as u32));
    tag.extend(frame);
    tag
}

#[test]
fn a_flac_behind_an_id3_tag_takes_an_edit_and_keeps_the_tag_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "flac-id3");
    let path = flac_file(&dir, "track.flac");
    let flac = fs::read(&path).unwrap();
    let prefix = id3_prefix();
    fs::write(&path, [prefix.clone(), flac.clone()].concat()).unwrap();

    commit(&path, &[set(Field::Title, "Edited")]).unwrap();

    let after = fs::read(&path).unwrap();
    assert!(
        after.starts_with(&prefix),
        "the ID3 block stays byte for byte"
    );
    assert!(
        after.ends_with(&flac[flac.len() - 600..]),
        "and the audio too"
    );
    assert_eq!(
        value_of(&read(&path).unwrap(), &Field::Title).as_deref(),
        Some("Edited")
    );
}

fn png() -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend([0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);
    out
}

/// The raw `ilst` children named `name`.
fn ilst_children_named(path: &Path, name: &[u8; 4]) -> Vec<Vec<u8>> {
    crate::mp4::ilst_children(path)
        .unwrap()
        .into_iter()
        .filter(|raw| raw.get(4..8) == Some(&name[..]))
        .collect()
}

fn data_children(raw: &[u8]) -> usize {
    atom_children(&raw[8..])
        .unwrap()
        .iter()
        .filter(|(kind, _)| *kind == b"data")
        .count()
}

#[test]
fn m4a_takes_two_genres_in_one_atom() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-genres");
    let path = m4a_file(&dir, "track.m4a");

    commit(&path, &[set(Field::Genre, "Rock; Pop")]).unwrap();

    assert_eq!(
        value_of(&read(&path).unwrap(), &Field::Genre).as_deref(),
        Some("Rock; Pop")
    );
    let genres = ilst_children_named(&path, b"\xa9gen");
    assert_eq!(genres.len(), 1);
    assert_eq!(data_children(&genres[0]), 2);
}

#[test]
fn m4a_reads_every_genre_an_atom_holds_and_keeps_it_through_an_edit() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-genre-atom");
    let genre = m4a_atom(
        b"\xa9gen",
        &[ilst_data(1, b"Rock"), ilst_data(1, b"Pop")].concat(),
    );
    let path = m4a_with(
        &dir,
        "track.m4a",
        &[m4a_atom(b"\xa9nam", &ilst_data(1, b"Old")), genre.clone()],
    );

    assert_eq!(
        value_of(&read(&path).unwrap(), &Field::Genre).as_deref(),
        Some("Rock; Pop")
    );

    commit(&path, &[set(Field::Title, "New")]).unwrap();
    assert_eq!(ilst_children_named(&path, b"\xa9gen"), [genre]);
}

#[test]
fn m4a_with_two_covers_keeps_the_second_when_the_front_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-covers");
    let covers = m4a_atom(
        b"covr",
        &[ilst_data(13, &jpeg(0x11)), ilst_data(14, &png())].concat(),
    );
    let path = m4a_with(&dir, "track.m4a", std::slice::from_ref(&covers));

    commit(&path, &[set(Field::Title, "New")]).unwrap();
    assert_eq!(ilst_children_named(&path, b"covr"), [covers]);

    commit_with(&path, &[], &[set_pic(PicKind::Front, jpeg(0x22))]).unwrap();
    let stored = ilst_children_named(&path, b"covr");
    assert_eq!(stored.len(), 1);
    assert_eq!(
        data_children(&stored[0]),
        2,
        "the second cover is still stored"
    );

    let images: Vec<Vec<u8>> = embedded_pictures(&path, FileType::Mp4)
        .unwrap()
        .into_iter()
        .map(|(_, data, _)| data)
        .collect();
    assert_eq!(images, [jpeg(0x22), png()]);
    assert_eq!(read_pictures(&path).unwrap()[0].1, jpeg(0x22));
}

#[test]
fn each_format_says_which_cover_kinds_it_takes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "picture-kinds");

    for path in [
        mp3_file(&dir, "a.mp3"),
        flac_file(&dir, "a.flac"),
        opus_file(&dir, "a.opus"),
    ] {
        assert_eq!(picture_kinds(&path), PicKind::ALL, "{}", path.display());
    }
    assert_eq!(picture_kinds(&m4a_file(&dir, "a.m4a")), [PicKind::Front]);

    // A WAV the writer refuses whole, and a file that isn't audio, take nothing.
    let mut wav = b"RIFF".to_vec();
    wav.extend(40u32.to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend([1, 0, 1, 0]);
    wav.extend(8000u32.to_le_bytes());
    wav.extend(16000u32.to_le_bytes());
    wav.extend([2, 0, 16, 0]);
    wav.extend(b"data");
    wav.extend(4u32.to_le_bytes());
    wav.extend([0, 0, 0, 0]);
    let wav_path = dir.join("a.wav");
    fs::write(&wav_path, wav).unwrap();
    assert!(picture_kinds(&wav_path).is_empty());

    let text = dir.join("notes.txt");
    fs::write(&text, b"not audio").unwrap();
    assert!(picture_kinds(&text).is_empty());
}

#[test]
fn m4a_refuses_a_cover_kind_it_cannot_store() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-back");
    let path = m4a_file(&dir, "track.m4a");
    commit_with(&path, &[], &[set_pic(PicKind::Front, jpeg(0x11))]).unwrap();
    let before = fs::read(&path).unwrap();

    let refused = commit_with(&path, &[], &[set_pic(PicKind::Back, png())]).unwrap_err();

    assert_eq!(refused.refusal(), Some(&Refusal::Mp4CoverKind));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn m4a_audio_hashes_the_same_after_the_tag_moves_it() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-span");
    let path = m4a_file(&dir, "track.m4a");
    let before = crate::mp4::stream_spans(&path).unwrap();

    commit(&path, &[set(Field::Comment, &"padding ".repeat(512))]).unwrap();

    let after = crate::mp4::stream_spans(&path).unwrap();
    assert_eq!(after.len(), 1);
    assert!(
        after[0].start > before[0].start + 4000,
        "the tag has to actually move the audio: {} to {}",
        before[0].start,
        after[0].start
    );
    assert_eq!(after[0].end - after[0].start, m4a_audio().len() as u64);
    let bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[after[0].start as usize..], &m4a_audio()[..]);
}

#[test]
fn fragmented_m4a_with_relative_offsets_commits() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-fragmented-relative");
    let path = dir.join("track.m4a");
    fs::write(&path, m4a_fragmented_bytes(0x02_0000)).unwrap();
    let before = crate::mp4::stream_spans(&path).unwrap();
    assert_eq!(before.len(), 2);

    assert!(supported(&path));
    commit(
        &path,
        &[
            set(Field::Title, "Yesterwynde"),
            set(Field::Comment, &"padding ".repeat(512)),
        ],
    )
    .unwrap();

    let fields = read(&path).unwrap();
    assert!(fields.contains(&(Field::Title, "Yesterwynde".into())));
    let after = crate::mp4::stream_spans(&path).unwrap();
    assert_eq!(after.len(), 2);
    assert!(
        after[0].start > before[0].start + 4000,
        "the tag has to actually move the fragment: {} to {}",
        before[0].start,
        after[0].start
    );
    let bytes = fs::read(&path).unwrap();
    let moof = m4a_moof(0x02_0000);
    assert_eq!(
        &bytes[after[0].start as usize..after[0].end as usize],
        &moof[8..]
    );
    assert!(bytes.ends_with(&m4a_audio()));
}

#[test]
fn fragmented_m4a_with_absolute_offsets_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-fragmented-absolute");
    let offset = dir.join("offset.m4a");
    fs::write(&offset, m4a_fragmented_bytes(0x02_0001)).unwrap();
    let indexed = dir.join("indexed.m4a");
    let mut bytes = m4a_fragmented_bytes(0x02_0000);
    bytes.extend(m4a_atom(b"sidx", &[0u8; 32]));
    fs::write(&indexed, &bytes).unwrap();

    for path in [&offset, &indexed] {
        assert!(!supported(path), "{}", path.display());
        let error = commit(path, &[set(Field::Title, "Nope")]).unwrap_err();
        assert_eq!(error.refusal(), Some(&Refusal::FragmentedMp4), "{error}");
        assert!(read(path).is_err());
    }
    assert!(fs::read(&offset).unwrap().ends_with(&m4a_audio()));
    assert_eq!(fs::read(&indexed).unwrap(), bytes);
}

#[test]
fn replaygain_survives_a_field_edit() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "replaygain-kept");

    for path in [mp3_file(&dir, "track.mp3"), flac_file(&dir, "track.flac")] {
        commit(
            &path,
            &[
                set(Field::Custom("REPLAYGAIN_TRACK_GAIN".into()), "-7.35 dB"),
                set(Field::Custom("REPLAYGAIN_TRACK_PEAK".into()), "0.987654"),
            ],
        )
        .unwrap();
        commit(&path, &[set(Field::Title, "Levelled")]).unwrap();

        let rg = crate::scanner::read_one(&path).unwrap().replay_gain;
        assert_eq!(rg.track_db, Some(-7.35), "{}", path.display());
        assert_eq!(rg.track_peak, Some(0.987654), "{}", path.display());
    }
}

#[test]
fn a_vector_written_into_a_file_outlives_its_database_row() {
    use crate::embeddings;

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "embedding-round-trip");
    let vec: Vec<f32> = (0..64)
        .map(|i| (i as f32 - 32.0) * 0.37 + (i as f32) * (i as f32) * 0.02)
        .collect();

    let conn = rusqlite::Connection::open_in_memory().unwrap();
    crate::store::init_schema(&conn).unwrap();

    for path in [
        mp3_file(&dir, "track.mp3"),
        flac_file(&dir, "track.flac"),
        wavpack_file(&dir, "track.wv"),
        ape_file(&dir, "track.ape"),
        musepack_file(&dir, "track.mpc"),
    ] {
        let name = path.display().to_string();
        commit_embedding(&path, "builtin-v1", &vec).unwrap();

        let fields = read(&path).unwrap();
        assert!(
            !fields
                .iter()
                .any(|(f, _)| matches!(f, Field::Custom(k) if embed_tag::is_key(k))),
            "the vector must stay out of the field list, {name}"
        );

        conn.execute(
            "INSERT INTO tracks (path, title, artist, album, genre, year, track_no,
                    duration_ms, size, mtime)
                 VALUES (?1, 'T', 'A', 'Al', 'g', 0, 1, 200000, 0, 0)",
            rusqlite::params![name],
        )
        .unwrap();
        let id = conn.last_insert_rowid();
        embeddings::upsert(&conn, id, "builtin-v1", &vec).unwrap();
        embeddings::clear(&conn, "builtin-v1").unwrap();
        assert_eq!(embeddings::vector(&conn, id, "builtin-v1").unwrap(), None);

        let recovered = embed_tag::read(&path, "builtin-v1", vec.len())
            .unwrap_or_else(|| panic!("no vector came back off {name}"));
        embeddings::upsert(&conn, id, "builtin-v1", &recovered).unwrap();
        let stored = embeddings::vector(&conn, id, "builtin-v1")
            .unwrap()
            .unwrap();
        assert_eq!(stored.len(), vec.len(), "{name}");
        for (a, b) in vec.iter().zip(&stored) {
            let tolerance = (a.abs() * 1e-3).max(1e-6);
            assert!((a - b).abs() <= tolerance, "{a} came back as {b}, {name}");
        }

        assert!(embed_tag::read(&path, "panns-cnn10", vec.len()).is_none());
        assert!(embed_tag::read(&path, "builtin-v1", vec.len() + 1).is_none());
    }
}

fn generic_tag(path: &Path) -> Tag {
    match file_type(path).unwrap() {
        FileType::Mpeg => {
            parse_mpeg(path)
                .unwrap()
                .id3v2()
                .cloned()
                .unwrap_or_default()
                .split_tag()
                .1
        }
        FileType::Flac => {
            parse_flac(path)
                .unwrap()
                .vorbis_comments()
                .cloned()
                .unwrap_or_default()
                .split_tag()
                .1
        }
        _ => unreachable!("the fixtures are mp3 and flac"),
    }
}

#[test]
fn replay_gain_writes_the_four_tags_and_clears_on_none() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "replay-gain-write");
    for path in [mp3_file(&dir, "track.mp3"), flac_file(&dir, "track.flac")] {
        let file = path.display().to_string();
        commit(
            &path,
            &[
                set(Field::Title, "Measured"),
                set(Field::Custom("MOOD_ROX".into()), "calm"),
            ],
        )
        .unwrap();

        commit_replay_gain(
            &path,
            ReplayGain {
                track_db: Some(-6.5),
                track_peak: Some(0.998762),
                album_db: Some(-8.1),
                album_peak: Some(1.023),
            },
        )
        .unwrap();

        let tag = generic_tag(&path);
        assert_eq!(
            tag.get_string(ItemKey::ReplayGainTrackGain),
            Some("-6.50 dB"),
            "{file}"
        );
        assert_eq!(
            tag.get_string(ItemKey::ReplayGainTrackPeak),
            Some("0.998762"),
            "{file}"
        );
        assert_eq!(
            tag.get_string(ItemKey::ReplayGainAlbumGain),
            Some("-8.10 dB"),
            "{file}"
        );
        assert_eq!(
            tag.get_string(ItemKey::ReplayGainAlbumPeak),
            Some("1.023000"),
            "{file}"
        );

        let rg = replaygain::read(&tag);
        assert_eq!(rg.track_db, Some(-6.5), "{file}");
        assert_eq!(rg.track_peak, Some(0.998762), "{file}");
        assert_eq!(rg.album_db, Some(-8.1), "{file}");
        assert_eq!(rg.album_peak, Some(1.023), "{file}");

        let fields = read(&path).unwrap();
        assert_eq!(
            value_of(&fields, &Field::Title).as_deref(),
            Some("Measured"),
            "{file}"
        );
        assert_eq!(
            value_of(&fields, &Field::Custom("MOOD_ROX".into())).as_deref(),
            Some("calm"),
            "{file}"
        );

        commit_replay_gain(
            &path,
            ReplayGain {
                track_db: Some(-6.0),
                ..ReplayGain::default()
            },
        )
        .unwrap();
        let rg = replaygain::read(&generic_tag(&path));
        assert_eq!(rg.track_db, Some(-6.0), "{file}");
        assert_eq!(rg.track_peak, None, "{file}");
        assert_eq!(rg.album_db, None, "{file}");
        assert_eq!(rg.album_peak, None, "{file}");

        commit_replay_gain(&path, ReplayGain::default()).unwrap();
        assert_eq!(
            replaygain::read(&generic_tag(&path)),
            ReplayGain::default(),
            "{file}"
        );
        assert_eq!(
            value_of(&read(&path).unwrap(), &Field::Title).as_deref(),
            Some("Measured"),
            "{file}"
        );
    }
}

#[test]
fn replay_gain_replaces_a_differently_cased_tag() {
    let mut body = vec![0x00];
    body.extend(b"replaygain_track_gain\0");
    body.extend(b"-3.00 dB");
    let mut frames = b"TXXX".to_vec();
    frames.extend(synch(body.len() as u32));
    frames.extend([0x00, 0x00]);
    frames.extend(&body);
    let mut bytes = b"ID3\x04\x00\x00".to_vec();
    bytes.extend(synch(frames.len() as u32));
    bytes.extend(&frames);
    bytes.extend(mpeg_audio());

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "replay-gain-case");
    let path = dir.join("track.mp3");
    fs::write(&path, bytes).unwrap();
    assert_eq!(
        replaygain::read(&generic_tag(&path)).track_db,
        Some(-3.0),
        "the fixture starts out levelled"
    );

    commit_replay_gain(
        &path,
        ReplayGain {
            track_db: Some(-9.25),
            ..ReplayGain::default()
        },
    )
    .unwrap();
    assert_eq!(replaygain::read(&generic_tag(&path)).track_db, Some(-9.25));
    let raw = parse_mpeg(&path).unwrap().id3v2().cloned().unwrap();
    let descriptions: Vec<String> = (&raw)
        .into_iter()
        .filter_map(|frame| match frame {
            Frame::UserText(f) => Some(f.description.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(descriptions, ["REPLAYGAIN_TRACK_GAIN"]);

    commit_replay_gain(&path, ReplayGain::default()).unwrap();
    assert_eq!(replaygain::read(&generic_tag(&path)), ReplayGain::default());
    assert!(fs::read(&path).unwrap().ends_with(&mpeg_audio()));
}

#[test]
fn genre_list_round_trips_as_native_multiples() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "genre-multi");

    let mp3 = mp3_file(&dir, "track.mp3");
    commit(&mp3, &[set(Field::Genre, "Electronic; Ambient")]).unwrap();
    let fields = read(&mp3).unwrap();
    assert_eq!(
        value_of(&fields, &Field::Genre).as_deref(),
        Some("Electronic; Ambient")
    );
    let generic = parse_mpeg(&mp3)
        .unwrap()
        .id3v2()
        .unwrap()
        .clone()
        .split_tag()
        .1;
    let parts: Vec<&str> = generic.get_strings(ItemKey::Genre).collect();
    assert_eq!(parts, ["Electronic", "Ambient"]);

    let flac = flac_file(&dir, "track.flac");
    commit(&flac, &[set(Field::Genre, " Electronic ;; Ambient")]).unwrap();
    let fields = read(&flac).unwrap();
    assert_eq!(
        value_of(&fields, &Field::Genre).as_deref(),
        Some("Electronic; Ambient")
    );
    let vorbis = parse_flac(&flac)
        .unwrap()
        .vorbis_comments()
        .unwrap()
        .clone();
    let parts: Vec<&str> = vorbis.get_all("GENRE").collect();
    assert_eq!(parts, ["Electronic", "Ambient"]);

    commit(&flac, &[set(Field::Genre, "Jazz")]).unwrap();
    let vorbis = parse_flac(&flac)
        .unwrap()
        .vorbis_comments()
        .unwrap()
        .clone();
    assert_eq!(vorbis.get_all("GENRE").count(), 1);
    commit(&flac, &[set(Field::Genre, " ; ")]).unwrap();
    assert_eq!(value_of(&read(&flac).unwrap(), &Field::Genre), None);
}

#[test]
fn unrelated_commit_keeps_other_fields() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "retention");
    let path = mp3_file(&dir, "track.mp3");
    commit(
        &path,
        &[
            set(Field::Title, "Original"),
            set(Field::Custom("MOOD_ROX".into()), "calm"),
        ],
    )
    .unwrap();
    commit(&path, &[set(Field::Artist, "Someone")]).unwrap();
    let fields = read(&path).unwrap();
    assert_eq!(
        value_of(&fields, &Field::Title).as_deref(),
        Some("Original")
    );
    assert_eq!(
        value_of(&fields, &Field::Custom("MOOD_ROX".into())).as_deref(),
        Some("calm")
    );
}

#[test]
fn rating_round_trips_with_half_points() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "rating");
    for path in [mp3_file(&dir, "track.mp3"), flac_file(&dir, "track.flac")] {
        commit(&path, &[set(Field::Rating, "7.5")]).unwrap();
        let fields = read(&path).unwrap();
        assert_eq!(value_of(&fields, &Field::Rating).as_deref(), Some("7.5"));
        assert!(
            !fields.iter().any(
                |(f, _)| matches!(f, Field::Custom(k) if k.eq_ignore_ascii_case("FMPS_Rating"))
            ),
            "the FMPS carrier reads as the rating, not a custom"
        );
        assert_eq!(crate::rating::read_path(&path), Some(75));

        commit(&path, &[clear(Field::Rating)]).unwrap();
        assert_eq!(value_of(&read(&path).unwrap(), &Field::Rating), None);
        assert_eq!(crate::rating::read_path(&path), None);
    }
}

#[test]
fn a_half_star_rating_round_trips_in_every_format() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "half-star");
    for value in [50u8, 70, 90] {
        for path in [
            mp3_file(&dir, &format!("{value}.mp3")),
            flac_file(&dir, &format!("{value}.flac")),
            opus_file(&dir, &format!("{value}.opus")),
            m4a_file(&dir, &format!("{value}.m4a")),
            wavpack_file(&dir, &format!("{value}.wv")),
            ape_file(&dir, &format!("{value}.ape")),
            musepack_file(&dir, &format!("{value}.mpc")),
        ] {
            commit(&path, &[set(Field::Rating, &crate::rating::display(value))]).unwrap();
            assert_eq!(crate::rating::read_path(&path), Some(value), "{path:?}");
        }
    }
}

#[test]
fn unrelated_flac_commit_keeps_a_bare_rating() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "bare-rating");
    let path = flac_file(&dir, "track.flac");
    commit(&path, &[set(Field::Custom("RATING".into()), "80")]).unwrap();
    commit(&path, &[set(Field::Title, "Untouched rating")]).unwrap();
    assert_eq!(
        value_of(&read(&path).unwrap(), &Field::Rating).as_deref(),
        Some("8")
    );
}

#[test]
fn clearing_removes_the_field() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "clear");
    let path = mp3_file(&dir, "track.mp3");
    commit(&path, &[set(Field::Comment, "temporary")]).unwrap();
    commit(&path, &[clear(Field::Comment)]).unwrap();
    assert_eq!(value_of(&read(&path).unwrap(), &Field::Comment), None);
}

#[test]
fn failure_leaves_the_original_and_no_clone() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "failure");
    let path = dir.join("bad.mp3");
    fs::write(&path, b"nothing resembling an audio stream").unwrap();
    let before = fs::read(&path).unwrap();
    assert!(commit(&path, &[set(Field::Title, "Nope")]).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!tmp_path(&path).exists(), "the clone must be unlinked");
}

#[cfg(unix)]
#[test]
fn a_symlink_planted_at_the_clone_name_is_replaced_and_the_write_still_lands() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "planted-clone");
    let path = mp3_file(&dir, "track.mp3");
    let decoy = dir.join("decoy");
    fs::write(&decoy, b"not yours").unwrap();
    std::os::unix::fs::symlink(&decoy, tmp_path(&path)).unwrap();

    commit(&path, &[set(Field::Title, "Landed")]).unwrap();

    assert_eq!(fs::read(&decoy).unwrap(), b"not yours");
    assert_eq!(
        value_of(&read(&path).unwrap(), &Field::Title).as_deref(),
        Some("Landed")
    );
    assert!(
        tmp_path(&path).symlink_metadata().is_err(),
        "no clone or link is left behind"
    );
}

#[cfg(unix)]
#[test]
fn an_edit_through_a_symlink_lands_on_its_target_and_keeps_the_link() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "symlinked");
    let store = dir.join("store");
    let library = dir.join("library");
    fs::create_dir_all(&store).unwrap();
    fs::create_dir_all(&library).unwrap();

    let target = flac_file(&store, "real.flac");
    let link = library.join("link.flac");
    std::os::unix::fs::symlink(&target, &link).unwrap();

    commit(&link, &[set(Field::Title, "Through the link")]).unwrap();

    assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
    assert_eq!(fs::read_link(&link).unwrap(), target);
    assert_eq!(
        value_of(&read(&target).unwrap(), &Field::Title).as_deref(),
        Some("Through the link")
    );
    assert!(!tmp_path(&link).exists() && !tmp_path(&target).exists());
}

#[test]
fn a_hard_linked_file_is_refused_and_both_names_keep_their_bytes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "hard-linked");
    let real = flac_file(&dir, "real.flac");
    let other = dir.join("other.flac");
    fs::hard_link(&real, &other).unwrap();
    let before = fs::read(&real).unwrap();

    let refused = commit(&real, &[set(Field::Title, "Split")]).unwrap_err();

    assert_eq!(refused.refusal(), Some(&Refusal::HardLinked));
    assert_eq!(fs::read(&real).unwrap(), before);
    assert_eq!(fs::read(&other).unwrap(), before);
    assert!(!tmp_path(&real).exists());
}

#[test]
fn a_rating_write_follows_the_hard_link_refusal() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "hard-linked-rating");
    let real = flac_file(&dir, "real.flac");
    fs::hard_link(&real, dir.join("other.flac")).unwrap();

    let refused = commit_key(&real, 0, &[set(Field::Rating, "4")], &[]).unwrap_err();

    assert_eq!(refused.refusal(), Some(&Refusal::HardLinked));
}

/// The setting itself is process-wide, so this goes in under it to leave other tests alone.
#[test]
fn a_hard_linked_file_saves_through_when_breaking_links_is_allowed() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "hard-linked-broken");
    let real = flac_file(&dir, "real.flac");
    let other = dir.join("other.flac");
    fs::hard_link(&real, &other).unwrap();
    let before = fs::read(&real).unwrap();

    commit_linked(&real, &[set(Field::Title, "Split")], &[], true).unwrap();

    let fields = read(&real).unwrap();
    assert!(
        fields.contains(&(Field::Title, "Split".to_string())),
        "{fields:?}"
    );
    assert_eq!(
        fs::read(&other).unwrap(),
        before,
        "the other name keeps the old bytes"
    );
    assert!(!tmp_path(&real).exists());
}

#[cfg(unix)]
#[test]
fn an_edit_keeps_the_files_extended_attributes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "xattrs");
    let path = flac_file(&dir, "track.flac");
    if xattr::set(&path, "user.rox.test", b"kept").is_err() {
        eprintln!("skipped: {} takes no extended attributes", dir.display());
        return;
    }

    commit(&path, &[set(Field::Title, "New")]).unwrap();

    assert_eq!(
        xattr::get(&path, "user.rox.test").unwrap().as_deref(),
        Some(&b"kept"[..])
    );
}

#[cfg(unix)]
#[test]
fn a_sweep_skips_a_clone_outside_the_root_or_one_being_written() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "sweep-bounds");
    let (root, elsewhere) = (dir.join("library"), dir.join("elsewhere"));
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, root.join("linked")).unwrap();

    let old = std::time::SystemTime::now() - STALE_CLONE * 2;
    let stale = |path: &Path| {
        let clone = tmp_path(path);
        fs::write(&clone, b"half a copy").unwrap();
        fs::File::options()
            .write(true)
            .open(&clone)
            .unwrap()
            .set_modified(old)
            .unwrap();
        clone
    };
    let outside = stale(&mp3_file(&elsewhere, "far.mp3"));
    let through_link = root.join("linked").join(outside.file_name().unwrap());
    let owned = stale(&mp3_file(&root, "busy.mp3"));

    let canon = fs::canonicalize(&root).unwrap();
    assert!(!stale_clone(&canon, &through_link, &[]));
    assert!(!stale_clone(&canon, &owned, std::slice::from_ref(&owned)));
    assert!(
        stale_clone(&canon, &owned, &[]),
        "and only that held it back"
    );
}

#[test]
fn a_read_only_file_is_refused_in_words_and_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "read-only");
    let path = flac_file(&dir, "track.flac");
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&path, perms).unwrap();
    let before = fs::read(&path).unwrap();

    let failed = commit(&path, &[set(Field::Title, "New")]).unwrap_err();

    assert_eq!(failed.failure(), Some(&Failure::ReadOnly));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!tmp_path(&path).exists());
}

/// Run as a plain user: root opens the file for writing anyway.
#[cfg(unix)]
#[test]
fn a_file_this_user_cannot_write_is_refused_though_a_write_bit_is_on() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "not-ours-to-write");
    let path = flac_file(&dir, "track.flac");

    // The group may write, the owner may not.
    fs::set_permissions(&path, fs::Permissions::from_mode(0o464)).unwrap();
    if fs::OpenOptions::new().write(true).open(&path).is_ok() {
        eprintln!("skipped: this user writes past the owner bits");
        return;
    }
    let before = fs::read(&path).unwrap();

    let failed = commit(&path, &[set(Field::Title, "New")]).unwrap_err();

    assert_eq!(failed.failure(), Some(&Failure::ReadOnly));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!tmp_path(&path).exists());
}

#[cfg(unix)]
#[test]
fn the_write_probe_leaves_the_file_and_its_times_alone() {
    use std::os::unix::fs::MetadataExt;

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "write-probe");
    let path = flac_file(&dir, "track.flac");

    // Times far enough back that a touch would show.
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let stamp = |path: &Path| {
        let meta = fs::metadata(path).unwrap();
        (
            meta.len(),
            meta.mtime(),
            meta.mtime_nsec(),
            meta.ctime(),
            meta.ctime_nsec(),
        )
    };
    let (bytes, before) = (fs::read(&path).unwrap(), stamp(&path));

    super::commit::writable(&path).unwrap();

    assert_eq!(stamp(&path), before);
    assert_eq!(fs::read(&path).unwrap(), bytes);
}

#[test]
fn a_failed_commit_says_which_step_stopped_it() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "failures");
    let failure = |path: &Path, value: &str| {
        commit(path, &[set(Field::Title, value)])
            .unwrap_err()
            .failure()
            .cloned()
    };

    assert_eq!(failure(&dir.join("gone.flac"), "x"), Some(Failure::Missing));

    let folder = dir.join("folder.flac");
    fs::create_dir(&folder).unwrap();
    assert_eq!(failure(&folder, "x"), Some(Failure::NotAFile));

    let empty = dir.join("empty.flac");
    fs::write(&empty, b"").unwrap();
    assert_eq!(failure(&empty, "x"), Some(Failure::Unreadable));

    // ID3 splits values on a NUL, so this one can't read back as it was written.
    let mp3 = mp3_file(&dir, "nul.mp3");
    assert_eq!(failure(&mp3, "a\0b"), Some(Failure::Verify));
}

/// Run as a plain user: root writes into a read-only folder anyway.
#[cfg(unix)]
#[test]
fn a_read_only_folder_is_refused_in_words() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "read-only-folder");
    let path = flac_file(&dir, "track.flac");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    let probe = dir.join("probe");
    if fs::write(&probe, b"").is_ok() {
        let _ = fs::remove_file(&probe);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        eprintln!("skipped: this user writes into read-only folders");
        return;
    }

    let failed = commit(&path, &[set(Field::Title, "New")]).unwrap_err();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(failed.failure(), Some(&Failure::FolderReadOnly));
}

#[test]
fn batch_isolates_the_malformed_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "batch");
    let good = mp3_file(&dir, "good.mp3");
    let bad = dir.join("bad.mp3");
    fs::write(&bad, b"nothing resembling an audio stream").unwrap();
    let edits = vec![
        Edit {
            path: good.clone(),
            changes: vec![set(Field::Title, "Made it")],
            pictures: Vec::new(),
        },
        Edit {
            path: bad,
            changes: vec![set(Field::Title, "Nope")],
            pictures: Vec::new(),
        },
    ];
    let results = commit_batch(&edits);
    assert!(results[0].1.is_ok());
    assert!(results[1].1.is_err());
    assert_eq!(
        value_of(&read(&good).unwrap(), &Field::Title).as_deref(),
        Some("Made it")
    );
}

fn stuff(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, b) in data.iter().enumerate() {
        out.push(*b);
        if *b == 0xFF && data.get(i + 1).is_some_and(|n| *n == 0x00 || *n >= 0xE0) {
            out.push(0x00);
        }
    }
    out
}

fn synch(n: u32) -> [u8; 4] {
    [
        (n >> 21) as u8 & 0x7F,
        (n >> 14) as u8 & 0x7F,
        (n >> 7) as u8 & 0x7F,
        n as u8 & 0x7F,
    ]
}

#[test]
fn malformed_date_frame_costs_only_itself() {
    let mut frames = Vec::new();
    for (id, text) in [(b"TIT2", "Harry"), (b"TDRC", "06-08")] {
        frames.extend(id);
        frames.extend(synch(text.len() as u32 + 1));
        frames.extend([0x00, 0x00]);
        frames.push(0x00);
        frames.extend(text.as_bytes());
    }
    let mut bytes = b"ID3\x04\x00\x00".to_vec();
    bytes.extend(synch(frames.len() as u32));
    bytes.extend(&frames);
    bytes.extend(mpeg_audio());

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "bad-date");
    let path = dir.join("track.mp3");
    fs::write(&path, bytes).unwrap();

    let fields = read(&path).unwrap();
    assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some("Harry"));
    assert_eq!(value_of(&fields, &Field::Year), None);

    commit(&path, &[set(Field::Artist, "Highland")]).unwrap();
    let fields = read(&path).unwrap();
    assert_eq!(
        value_of(&fields, &Field::Artist).as_deref(),
        Some("Highland")
    );
    assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some("Harry"));
}

#[test]
fn text_commit_keeps_unsync_apic_bytes() {
    let image = [
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0xFF, 0x00, 0x59, 0xFF, 0xFF, 0xD9,
    ];
    let mut body = vec![0x00];
    body.extend(b"image/jpeg\0");
    body.push(3);
    body.extend(b"c\0");
    body.extend(image);
    let stored = stuff(&body);
    let mut frame = b"APIC".to_vec();
    frame.extend(synch(stored.len() as u32 + 4));
    frame.extend([0x00, 0x03]);
    frame.extend(synch(body.len() as u32));
    frame.extend(&stored);
    let mut tag = b"ID3\x04\x00\x80".to_vec();
    tag.extend(synch(frame.len() as u32));
    tag.extend(&frame);

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "unsync-apic");
    let path = dir.join("track.mp3");
    let mut bytes = tag;
    bytes.extend(mpeg_audio());
    fs::write(&path, bytes).unwrap();

    commit(&path, &[set(Field::Title, "Fixed")]).unwrap();
    let (cover, mime) = crate::art::cover_art(&path).expect("the cover must survive");
    assert_eq!(cover, image);
    assert_eq!(mime, "image/jpeg");
    assert_eq!(
        value_of(&read(&path).unwrap(), &Field::Title).as_deref(),
        Some("Fixed")
    );
}

#[test]
fn no_op_commit_repairs_the_unsync_shape() {
    let image = [
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0xFF, 0x00, 0x59, 0xFF, 0xFF, 0xD9,
    ];
    let mut body = vec![0x00];
    body.extend(b"image/jpeg\0");
    body.push(3);
    body.extend(b"c\0");
    body.extend(image);
    let stored = stuff(&body);
    let mut frame = b"APIC".to_vec();
    frame.extend(synch(stored.len() as u32 + 4));
    frame.extend([0x00, 0x03]);
    frame.extend(synch(body.len() as u32));
    frame.extend(&stored);
    let mut tag = b"ID3\x04\x00\x80".to_vec();
    tag.extend(synch(frame.len() as u32));
    tag.extend(&frame);

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "no-op-repair");
    let path = dir.join("track.mp3");
    let mut bytes = tag;
    bytes.extend(mpeg_audio());
    fs::write(&path, bytes).unwrap();

    assert!(
        crate::tag_source::needs_repair(&path),
        "the shape flags before repair"
    );
    commit(&path, &[]).unwrap();
    assert!(
        !crate::tag_source::needs_repair(&path),
        "the rewrite clears the shape"
    );
    let (cover, mime) = crate::art::cover_art(&path).expect("the cover survives the repair");
    assert_eq!(cover, image);
    assert_eq!(mime, "image/jpeg");
    assert!(fs::read(&path).unwrap().ends_with(&mpeg_audio()));
}

#[test]
fn commit_folds_padding_left_outside_the_tag() {
    let mut frames = b"TIT2".to_vec();
    frames.extend(synch("Warchief".len() as u32 + 1));
    frames.extend([0x00, 0x00]);
    frames.push(0x00);
    frames.extend(b"Warchief");
    let mut bytes = b"ID3\x04\x00\x00".to_vec();
    bytes.extend(synch(frames.len() as u32));
    bytes.extend(&frames);
    bytes.extend(std::iter::repeat_n(0u8, 1500));
    bytes.extend(mpeg_audio());

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "fold-gap");
    let path = dir.join("track.mp3");
    fs::write(&path, bytes).unwrap();

    assert!(crate::tag_source::needs_repair(&path), "the gap flags");
    commit(&path, &[set(Field::Artist, "Redpill")]).unwrap();
    assert!(
        !crate::tag_source::needs_repair(&path),
        "the fold clears it"
    );
    let fields = read(&path).unwrap();
    assert_eq!(
        value_of(&fields, &Field::Title).as_deref(),
        Some("Warchief")
    );
    assert_eq!(
        value_of(&fields, &Field::Artist).as_deref(),
        Some("Redpill")
    );
    assert!(fs::read(&path).unwrap().ends_with(&mpeg_audio()));
}

#[test]
fn no_op_commit_repairs_the_stray_utf16_null() {
    let title = "Everybody's Safe Until\u{2026}";
    let mut body = vec![0x01];
    body.extend([0xFF, 0xFE]);
    for ch in title.encode_utf16() {
        body.extend(ch.to_le_bytes());
    }
    body.extend([0x00, 0x00]);
    body.push(0x00);
    let mut frames = b"TIT2".to_vec();
    frames.extend((body.len() as u32).to_be_bytes());
    frames.extend([0x00, 0x00]);
    frames.extend(&body);
    let mut bytes = b"ID3\x03\x00\x00".to_vec();
    bytes.extend(synch(frames.len() as u32));
    bytes.extend(&frames);
    bytes.extend(mpeg_audio());

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "stray-null");
    let path = dir.join("track.mp3");
    fs::write(&path, bytes).unwrap();

    assert!(
        crate::tag_source::needs_repair(&path),
        "the stray null flags"
    );
    commit(&path, &[]).unwrap();
    assert!(
        !crate::tag_source::needs_repair(&path),
        "the rewrite clears it"
    );
    let fields = read(&path).unwrap();
    assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some(title));
    assert!(fs::read(&path).unwrap().ends_with(&mpeg_audio()));
}

fn jpeg(marker: u8) -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xE0, marker, 0x2A, 0xFF, 0xD9]
}

fn set_pic(kind: PicKind, bytes: Vec<u8>) -> PicChange {
    PicChange {
        kind,
        data: Some((bytes, "image/jpeg".into())),
    }
}

#[test]
fn cover_set_replace_remove_round_trips() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "covers");
    for (path, audio) in [
        (mp3_file(&dir, "track.mp3"), mpeg_audio()),
        (
            flac_file(&dir, "track.flac"),
            (0..600u32).map(|i| (i * 11 % 253) as u8).collect(),
        ),
    ] {
        let front = jpeg(0x11);
        commit_with(&path, &[], &[set_pic(PicKind::Front, front.clone())]).unwrap();
        let pics = read_pictures(&path).unwrap();
        assert_eq!(pics.len(), 1);
        assert_eq!(pics[0].0, PicKind::Front);
        assert_eq!(pics[0].1, front);
        assert!(fs::read(&path).unwrap().ends_with(&audio), "audio survives");

        let back = jpeg(0x22);
        let front2 = jpeg(0x33);
        commit_with(
            &path,
            &[],
            &[
                set_pic(PicKind::Back, back.clone()),
                set_pic(PicKind::Front, front2.clone()),
            ],
        )
        .unwrap();
        let pics = read_pictures(&path).unwrap();
        assert_eq!(pics.len(), 2);
        let of = |kind| {
            pics.iter()
                .find(|(k, _, _)| *k == kind)
                .map(|(_, d, _)| d.clone())
        };
        assert_eq!(of(PicKind::Front).as_deref(), Some(front2.as_slice()));
        assert_eq!(of(PicKind::Back).as_deref(), Some(back.as_slice()));

        commit_with(
            &path,
            &[],
            &[PicChange {
                kind: PicKind::Front,
                data: None,
            }],
        )
        .unwrap();
        let pics = read_pictures(&path).unwrap();
        assert_eq!(pics.len(), 1);
        assert_eq!(pics[0].0, PicKind::Back);
        assert!(fs::read(&path).unwrap().ends_with(&audio), "audio survives");
    }
}

/// Players that ignore the picture types take the first one, and Android takes a FLAC file's last.
#[test]
fn the_front_cover_goes_where_untyped_readers_look() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "cover-order");
    let front = PicKind::Front;
    let others = [PicKind::Back, PicKind::Media, PicKind::Artist];

    for (path, last) in [
        (mp3_file(&dir, "track.mp3"), false),
        (flac_file(&dir, "track.flac"), true),
        (
            opus_with(&dir, "track.opus", &opus_tags(b"libopus", &[], b"")),
            false,
        ),
    ] {
        let place = |step: &str| {
            let kinds: Vec<PicKind> = read_pictures(&path)
                .unwrap()
                .into_iter()
                .map(|(kind, ..)| kind)
                .collect();
            let found = match last {
                true => kinds.last(),
                false => kinds.first(),
            };
            assert_eq!(found, Some(&front), "{step}: {}", path.display());

            let rest: Vec<PicKind> = kinds.into_iter().filter(|kind| *kind != front).collect();
            assert_eq!(rest, others, "{step}: {}", path.display());
        };

        let all: Vec<PicChange> = PicKind::ALL
            .into_iter()
            .zip(1u8..)
            .map(|(kind, marker)| set_pic(kind, jpeg(marker)))
            .collect();
        commit_with(&path, &[], &all).unwrap();
        place("all four at once");

        commit_with(&path, &[], &[set_pic(front, jpeg(0x44))]).unwrap();
        place("the front replaced");

        commit_with(&path, &[], &[set_pic(PicKind::Artist, jpeg(0x55))]).unwrap();
        place("the artist replaced");
    }
}

#[test]
fn cover_replace_on_unsync_mp3() {
    let image = [
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, 0xFF, 0x00, 0x59, 0xFF, 0xFF, 0xD9,
    ];
    let mut body = vec![0x00];
    body.extend(b"image/jpeg\0");
    body.push(3);
    body.extend(b"c\0");
    body.extend(image);
    let stored = stuff(&body);
    let mut frame = b"APIC".to_vec();
    frame.extend(synch(stored.len() as u32 + 4));
    frame.extend([0x00, 0x03]);
    frame.extend(synch(body.len() as u32));
    frame.extend(&stored);
    let mut tag = b"ID3\x04\x00\x80".to_vec();
    tag.extend(synch(frame.len() as u32));
    tag.extend(&frame);

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "unsync-cover");
    let path = dir.join("track.mp3");
    let mut bytes = tag;
    bytes.extend(mpeg_audio());
    fs::write(&path, bytes).unwrap();

    let new = jpeg(0x44);
    commit_with(&path, &[], &[set_pic(PicKind::Front, new.clone())]).unwrap();
    let (cover, mime) = crate::art::cover_art(&path).expect("the new cover resolves");
    assert_eq!(cover, new);
    assert_eq!(mime, "image/jpeg");
    assert!(fs::read(&path).unwrap().ends_with(&mpeg_audio()));
}

#[test]
fn front_slot_owns_an_untyped_cover() {
    let image = jpeg(0x55);
    let mut body = vec![0x00];
    body.extend(b"image/jpeg\0");
    body.push(0);
    body.push(0);
    body.extend(&image);
    let mut frame = b"APIC".to_vec();
    frame.extend((body.len() as u32).to_be_bytes());
    frame.extend([0x00, 0x00]);
    frame.extend(&body);
    let mut tag = b"ID3\x03\x00\x00".to_vec();
    tag.extend(synch(frame.len() as u32));
    tag.extend(&frame);

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "untyped-cover");
    let path = dir.join("track.mp3");
    let mut bytes = tag;
    bytes.extend(mpeg_audio());
    fs::write(&path, bytes).unwrap();

    let pics = read_pictures(&path).unwrap();
    assert_eq!(pics.len(), 1);
    assert_eq!(pics[0].0, PicKind::Front);
    assert_eq!(pics[0].1, image);

    let new = jpeg(0x66);
    commit_with(&path, &[], &[set_pic(PicKind::Front, new.clone())]).unwrap();
    let pics = read_pictures(&path).unwrap();
    assert_eq!(pics.len(), 1, "the untyped cover must not orphan");
    assert_eq!(pics[0].1, new);
    assert_eq!(crate::art::cover_art(&path).unwrap().0, new);
}

fn mislabelled_png_mp3(dir: &Path) -> (PathBuf, Vec<u8>) {
    let mut image = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    image.extend(b"IEND\xAEB\x60\x82");
    let mut body = vec![0x00];
    body.extend(b"image/jpeg\0");
    body.push(3);
    body.push(0);
    body.extend(&image);
    let mut frame = b"APIC".to_vec();
    frame.extend(synch(body.len() as u32));
    frame.extend([0x00, 0x00]);
    frame.extend(&body);
    let mut tag = b"ID3\x04\x00\x00".to_vec();
    tag.extend(synch(frame.len() as u32));
    tag.extend(&frame);

    let path = dir.join("track.mp3");
    let mut bytes = tag;
    bytes.extend(mpeg_audio());
    fs::write(&path, bytes).unwrap();
    (path, image)
}

#[test]
fn cover_art_trusts_the_bytes_over_the_declared_mime() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "mislabelled-cover-art");
    let (path, image) = mislabelled_png_mp3(&dir);

    let (bytes, mime) =
        crate::art::cover_art_of(&path, crate::art::ArtKind::Front).expect("the cover resolves");
    assert_eq!(bytes, image);
    assert_eq!(mime, "image/png");
}

#[test]
fn read_pictures_trusts_the_bytes_over_the_declared_mime() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "mislabelled-read-pictures");
    let (path, image) = mislabelled_png_mp3(&dir);

    let pics = read_pictures(&path).unwrap();
    assert_eq!(pics.len(), 1);
    assert_eq!(pics[0].0, PicKind::Front);
    assert_eq!(pics[0].1, image);
    assert_eq!(pics[0].2, "image/png");
}

#[test]
fn a_tempo_lands_in_each_formats_own_key_as_whole_beats() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "tempo-round-trip");
    let mp3 = mp3_file(&dir, "track.mp3");
    let flac = flac_file(&dir, "track.flac");

    for (path, key) in [(&mp3, "TBPM"), (&flac, "BPM")] {
        commit(path, &[tempo_change(127.6)]).unwrap();

        let rows = read_unknown(path).unwrap();
        assert_eq!(text_of(&rows, key).as_deref(), Some("128"), "{key}");
        assert_eq!(
            crate::scanner::read_one(path).unwrap().bpm,
            Some(128.0),
            "the scan reads the written tempo back as {key}"
        );
    }

    let tag = parse_mpeg(&mp3).unwrap().id3v2().cloned().unwrap();
    assert!(tag.get_user_text("TBPM").is_none());
}

#[test]
fn a_tempo_into_an_mp4_is_refused_before_the_file_is_touched() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "tempo-mp4");
    let path = m4a_file(&dir, "track.m4a");
    let before = fs::read(&path).unwrap();

    let err = commit(&path, &[tempo_change(120.0)]).unwrap_err();
    assert_eq!(err.refusal(), Some(&Refusal::Tempo), "{err}");
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!tmp_path(&path).exists());
}

fn raw_pages(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut pages = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let segments = usize::from(bytes[at + 26]);
        let body: usize = bytes[at + 27..at + 27 + segments]
            .iter()
            .map(|&s| usize::from(s))
            .sum();
        let end = at + 27 + segments + body;
        pages.push(bytes[at..end].to_vec());
        at = end;
    }
    pages
}

fn reseal(page: &mut [u8]) {
    page[22..26].fill(0);
    let crc = ogg::crc(page);
    page[22..26].copy_from_slice(&crc.to_le_bytes());
}

fn renumber(pages: &mut [Vec<u8>], from: u32) {
    for (i, page) in pages.iter_mut().enumerate() {
        page[18..22].copy_from_slice(&(from + i as u32).to_le_bytes());
        reseal(page);
    }
}

fn ogg_page(serial: u32, sequence: u32, packets: &[&[u8]]) -> Vec<u8> {
    let mut lacing = Vec::new();
    let mut body = Vec::new();
    for packet in packets {
        lacing.extend(std::iter::repeat_n(255u8, packet.len() / 255));
        lacing.push((packet.len() % 255) as u8);
        body.extend_from_slice(packet);
    }
    assert!(lacing.len() <= 255, "the test page fits one page");

    let mut page = b"OggS\0\0".to_vec();
    page.extend(0u64.to_le_bytes());
    page.extend(serial.to_le_bytes());
    page.extend(sequence.to_le_bytes());
    page.extend([0u8; 4]);
    page.push(lacing.len() as u8);
    page.extend(lacing);
    page.extend(body);
    reseal(&mut page);
    page
}

fn opus_tags(vendor: &[u8], items: &[&[u8]], trailing: &[u8]) -> Vec<u8> {
    let mut tags = b"OpusTags".to_vec();
    tags.extend((vendor.len() as u32).to_le_bytes());
    tags.extend_from_slice(vendor);
    tags.extend((items.len() as u32).to_le_bytes());
    for item in items {
        tags.extend((item.len() as u32).to_le_bytes());
        tags.extend_from_slice(item);
    }
    tags.extend_from_slice(trailing);
    tags
}

fn opus_with_page(dir: &Path, name: &str, tags_page: Vec<u8>) -> PathBuf {
    let pages = raw_pages(&fs::read(opus_fixture()).unwrap());
    let mut audio = pages[2..].to_vec();
    renumber(&mut audio, 2);

    let mut bytes = pages[0].clone();
    bytes.extend(tags_page);
    bytes.extend(audio.concat());
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn opus_serial() -> u32 {
    let bytes = fs::read(opus_fixture()).unwrap();
    u32::from_le_bytes(bytes[14..18].try_into().unwrap())
}

fn opus_with(dir: &Path, name: &str, tags: &[u8]) -> PathBuf {
    opus_with_page(dir, name, ogg_page(opus_serial(), 1, &[tags]))
}

/// The fixture has two audio pages, so this cuts its first into pages of ten packets.
fn opus_paged(dir: &Path, name: &str) -> PathBuf {
    let pages = raw_pages(&fs::read(opus_fixture()).unwrap());
    let big = &pages[2];
    let lacing = &big[27..27 + usize::from(big[26])];
    let body = &big[27 + lacing.len()..];

    let mut packets: Vec<&[u8]> = Vec::new();
    let (mut start, mut len) = (0, 0);
    for &lace in lacing {
        len += usize::from(lace);
        if lace < 255 {
            packets.push(&body[start..start + len]);
            start += len;
            len = 0;
        }
    }

    let last_granule = u64::from_le_bytes(big[6..14].try_into().unwrap());
    let mut out = vec![pages[0].clone(), pages[1].clone()];
    for (i, chunk) in packets.chunks(10).enumerate() {
        let done = (i * 10 + chunk.len()) as u64;
        let mut page = ogg_page(opus_serial(), 0, chunk);
        let granule = last_granule * done / packets.len() as u64;
        page[6..14].copy_from_slice(&granule.to_le_bytes());
        out.push(page);
    }
    out.extend(pages[3..].iter().cloned());
    renumber(&mut out[2..], 2);

    let path = dir.join(name);
    fs::write(&path, out.concat()).unwrap();
    path
}

fn raw_comments(path: &Path) -> (Vec<u8>, Vec<String>, Vec<u8>) {
    let stream = ogg::Stream::read(path).unwrap();
    let comments = ogg::comments(&stream.tags).unwrap();
    (
        comments.vendor.to_vec(),
        comments
            .items
            .iter()
            .map(|item| String::from_utf8(item.to_vec()).unwrap())
            .collect(),
        comments.trailing.to_vec(),
    )
}

fn flac_with(dir: &Path, name: &str, vendor: &[u8], items: &[&[u8]]) -> PathBuf {
    let body = opus_tags(vendor, items, &[]);
    let body = &body[b"OpusTags".len()..];

    let path = flac_file(dir, name);
    let bytes = fs::read(&path).unwrap();
    let mut out = b"fLaC\x00\x00\x00\x22".to_vec();
    out.extend_from_slice(&bytes[8..42]);
    out.push(0x84);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes()[1..]);
    out.extend_from_slice(body);
    out.extend_from_slice(&bytes[42..]);
    fs::write(&path, out).unwrap();
    path
}

fn raw_flac(path: &Path) -> (Vec<u8>, Vec<String>) {
    let tags = flac_comments(path).unwrap();
    let comments = ogg::comments(&tags).unwrap();
    (
        comments.vendor.to_vec(),
        comments
            .items
            .iter()
            .map(|item| String::from_utf8(item.to_vec()).unwrap())
            .collect(),
    )
}

#[test]
fn flac_keeps_what_the_commit_didnt_touch() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "flac-survivors");
    let vendor = "reference libFLAC 1.4.3 20230623 \u{2603}".as_bytes();
    let items: [&[u8]; 12] = [
        b"TITLE=Old",
        b"ENCODER=Lavf61.7.100",
        b"TRACKNUMBER=03/12",
        b"DESCRIPTION=",
        b"ZETA_UNKNOWN=kept",
        b"ARTIST=First",
        b"ARTIST=Second",
        b"Album=Mixed Case Key",
        "LABEL=\u{dc}n\u{ef}c\u{f6}d\u{e9} \u{2603}".as_bytes(),
        b"DATE=2020",
        b"RATING=80",
        b"discnumber=1/2",
    ];
    let path = flac_with(&dir, "track.flac", vendor, &items);

    commit(&path, &[set(Field::Title, "New")]).unwrap();

    let (got_vendor, got) = raw_flac(&path);
    assert_eq!(
        got_vendor, vendor,
        "the vendor string is kept byte for byte"
    );
    let expected: Vec<String> = items
        .iter()
        .filter(|c| !c.ends_with(b"="))
        .map(|c| match c.starts_with(b"TITLE=") {
            true => "TITLE=New".to_string(),
            false => String::from_utf8(c.to_vec()).unwrap(),
        })
        .collect();
    assert_eq!(
        got, expected,
        "repeats, order, case and unconverted numbers survive; lofty drops the empty comment"
    );
    assert_eq!(
        value_of(&read(&path).unwrap(), &Field::Rating).as_deref(),
        Some("8")
    );
}

#[test]
fn flac_named_edits_change_only_their_own_comments() {
    let items: [&[u8]; 20] = [
        b"ENCODER=Lavf61.7.100",
        b"TITLE=Old",
        b"ARTIST=Old",
        b"ALBUM=Old",
        b"ALBUMARTIST=Old",
        b"GENRE=Old",
        b"GENRE=Older",
        b"DATE=1999",
        b"TRACKNUMBER=03/12",
        b"DISCNUMBER=1/2",
        b"COMMENT=Old",
        b"COMPOSER=Old",
        b"TITLESORT=Old",
        b"ARTISTSORT=Old",
        b"ALBUMARTISTSORT=Old",
        b"ALBUMSORT=Old",
        b"UNSYNCEDLYRICS=Old",
        b"FMPS_Rating=0.4",
        b"RATING=80",
        b"ZETA_UNKNOWN=kept",
    ];
    let cases: [(Field, &str, &[&str]); 16] = [
        (Field::Title, "New", &["TITLE"]),
        (Field::Artist, "New", &["ARTIST"]),
        (Field::Album, "New", &["ALBUM"]),
        (Field::AlbumArtist, "New", &["ALBUMARTIST"]),
        (Field::Genre, "Jazz; Funk", &["GENRE"]),
        (Field::Year, "2020", &["DATE"]),
        (Field::OriginalDate, "1977-05-25", &["ORIGINALDATE"]),
        (Field::TrackNo, "5", &["TRACKNUMBER", "TRACKTOTAL"]),
        (Field::DiscNo, "2", &["DISCNUMBER", "DISCTOTAL"]),
        (Field::Comment, "New", &["COMMENT"]),
        (Field::Composer, "New", &["COMPOSER"]),
        (Field::TitleSort, "New", &["TITLESORT"]),
        (Field::ArtistSort, "New", &["ARTISTSORT"]),
        (Field::AlbumArtistSort, "New", &["ALBUMARTISTSORT"]),
        (Field::AlbumSort, "New", &["ALBUMSORT"]),
        (Field::Lyrics, "New", &["LYRICS", "UNSYNCEDLYRICS"]),
    ];
    let rating: (Field, &str, &[&str]) = (Field::Rating, "7.5", &["RATING", "FMPS_RATING"]);

    for (field, value, owned) in cases.iter().chain([&rating]) {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, &format!("flac-owned-{field:?}"));
        let path = flac_with(&dir, "track.flac", b"rox", &items);
        let others = |comments: &[String]| -> Vec<String> {
            comments
                .iter()
                .filter(|c| {
                    let key = c.split(['=', ':']).next().unwrap().to_ascii_uppercase();
                    !owned.contains(&key.as_str())
                })
                .cloned()
                .collect()
        };
        let before = others(&raw_flac(&path).1);

        commit(&path, &[set(field.clone(), value)]).unwrap_or_else(|e| panic!("{field:?}: {e}"));
        assert_eq!(others(&raw_flac(&path).1), before, "{field:?} set");
        assert_eq!(
            value_of(&read(&path).unwrap(), field).as_deref(),
            Some(*value),
            "{field:?} reads back"
        );

        commit(&path, &[clear(field.clone())]).unwrap_or_else(|e| panic!("{field:?}: {e}"));
        assert_eq!(others(&raw_flac(&path).1), before, "{field:?} cleared");
        assert_eq!(value_of(&read(&path).unwrap(), field), None, "{field:?}");
    }
}

#[test]
fn flac_track_number_edits_stay_coherent() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "flac-track-number");
    let joined = flac_with(&dir, "joined.flac", b"rox", &[b"TRACKNUMBER=03/12"]);
    let split = flac_with(
        &dir,
        "split.flac",
        b"rox",
        &[b"TRACKNUMBER=3", b"TRACKTOTAL=12"],
    );
    let both = flac_with(
        &dir,
        "both.flac",
        b"rox",
        &[b"TRACKNUMBER=03/12", b"TRACKTOTAL=12"],
    );

    // A joined number keeps its total in the same comment.
    let cases: [(&PathBuf, &[&str]); 3] = [
        (&joined, &["TRACKNUMBER=5/12"]),
        (&split, &["TRACKNUMBER=5", "TRACKTOTAL=12"]),
        (&both, &["TRACKNUMBER=5/12", "TRACKTOTAL=12"]),
    ];
    for (path, expected) in cases {
        commit(path, &[set(Field::TrackNo, "5")]).unwrap();
        let (_, got) = raw_flac(path);
        let mut got = got;
        got.sort();
        assert_eq!(got, expected, "{}", path.display());
        assert_eq!(
            value_of(&read(path).unwrap(), &Field::TrackNo).as_deref(),
            Some("5")
        );
    }
}

#[test]
fn opus_number_edits_keep_the_total_and_lowercase_keys_dont_block_a_write() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "opus-track-number");
    let path = opus_with(
        &dir,
        "track.opus",
        &opus_tags(b"rox", &[b"TRACKNUMBER=03/12", b"discnumber=1/2"], &[]),
    );

    commit(&path, &[set(Field::Title, "New")]).unwrap();
    let (_, got, _) = raw_comments(&path);
    assert_eq!(got, ["TRACKNUMBER=03/12", "discnumber=1/2", "TITLE=New"]);

    commit(&path, &[set(Field::TrackNo, "5")]).unwrap();
    let (_, mut got, _) = raw_comments(&path);
    got.sort();
    assert_eq!(got, ["TITLE=New", "TRACKNUMBER=5/12", "discnumber=1/2"]);
}

#[test]
fn number_keys_keep_their_case_across_a_write() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "number-key-case");
    let items: [&[u8]; 4] = [
        b"tracknumber=03/12",
        b"Title=Old",
        b"DiscNumber=1",
        b"tracknumber=4",
    ];
    let flac = flac_with(&dir, "case.flac", b"rox", &items);
    let opus = opus_with(&dir, "case.opus", &opus_tags(b"rox", &items, &[]));
    type Raw = fn(&Path) -> Vec<String>;
    let files: [(&PathBuf, Raw); 2] = [(&flac, |p| raw_flac(p).1), (&opus, |p| raw_comments(p).1)];

    for (path, raw) in files {
        commit(path, &[set(Field::Album, "New")]).unwrap();
        assert_eq!(
            raw(path),
            [
                "tracknumber=03/12",
                "Title=Old",
                "DiscNumber=1",
                "tracknumber=4",
                "ALBUM=New"
            ],
            "{}",
            path.display()
        );

        // A total row rewrites the joined number in place, under the key it had.
        commit(path, &[row("DISCTOTAL", Some("2"))]).unwrap();
        assert_eq!(
            raw(path),
            [
                "tracknumber=03/12",
                "Title=Old",
                "DiscNumber=1",
                "tracknumber=4",
                "ALBUM=New",
                "DISCTOTAL=2"
            ],
            "{}",
            path.display()
        );
    }
}

#[test]
fn edited_vorbis_keys_keep_their_case_and_place() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "named-key-case");
    let items: [&[u8]; 4] = [b"tracknumber=4", b"title=x", b"album=y", b"Title=second"];
    let flac = flac_with(&dir, "case.flac", b"rox", &items);
    let opus = opus_with(&dir, "case.opus", &opus_tags(b"rox", &items, &[]));
    type Raw = fn(&Path) -> Vec<String>;
    let files: [(&PathBuf, Raw); 2] = [(&flac, |p| raw_flac(p).1), (&opus, |p| raw_comments(p).1)];

    for (path, raw) in files {
        let edit = [set(Field::TrackNo, "5"), set(Field::Title, "New")];
        commit(path, &edit).unwrap();

        // Both title comments are the one field, so the edit leaves one, where the first was.
        assert_eq!(
            raw(path),
            ["tracknumber=5", "title=New", "album=y"],
            "{}",
            path.display()
        );

        commit(path, &[set(Field::Artist, "Added")]).unwrap();
        assert_eq!(
            raw(path).last().map(String::as_str),
            Some("ARTIST=Added"),
            "a new key goes at the end, {}",
            path.display()
        );
    }
}

#[test]
fn flac_refuses_a_write_that_would_lose_a_comment() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "flac-lossy");
    let path = flac_with(
        &dir,
        "track.flac",
        b"rox",
        &[b"TITLE=Old", b"NO SEPARATOR", b"MY NOTE=kept"],
    );
    let before = fs::read(&path).unwrap();

    let err = commit(&path, &[set(Field::Title, "New")]).unwrap_err();
    assert!(err.detail().contains("NO SEPARATOR"), "{err}");
    assert_eq!(err.refusal(), None, "a verify failure isn't a refusal");
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!tmp_path(&path).exists());
}

fn id3_frame(version: u8, id: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    match version {
        4 => out.extend(synch(body.len() as u32)),
        _ => out.extend((body.len() as u32).to_be_bytes()),
    }
    out.extend([0, 0]);
    out.extend_from_slice(body);
    out
}

fn latin1(text: &str) -> Vec<u8> {
    let mut out = vec![0];
    out.extend(text.bytes());
    out
}

/// The shapes real libraries carry, as each version stores them.
fn library_frames(version: u8) -> Vec<Vec<u8>> {
    let mut utf16 = vec![1, 0xFF, 0xFE];
    for unit in "\u{c4}rtist \u{2603}".encode_utf16() {
        utf16.extend(unit.to_le_bytes());
    }
    let mut popm = b"Windows Media Player 9 Series\0".to_vec();
    popm.extend([196, 0, 0, 0, 3]);
    let mut apic = b"\0image/jpeg\0\x03\0".to_vec();
    apic.extend(jpeg(0x11));
    let mut private = b"WM/MediaClassPrimaryID\0".to_vec();
    private.extend([0xBC, 0x7D, 0x60, 0xD1, 0x23, 0xE3, 0xE2, 0x4B]);

    let mut frames = vec![
        id3_frame(version, b"TIT2", &latin1("Old")),
        id3_frame(version, b"TPE1", &utf16),
        id3_frame(version, b"TCON", &latin1("(17)Rock")),
        id3_frame(version, b"TRCK", &latin1("03/12")),
        id3_frame(version, b"TPOS", &latin1("01/02")),
        id3_frame(version, b"TKEY", &latin1("Am")),
        id3_frame(version, b"TXXX", b"\0MY NOTE\0kept"),
        id3_frame(version, b"COMM", b"\0eng\0hi"),
        id3_frame(version, b"POPM", &popm),
        id3_frame(version, b"APIC", &apic),
        id3_frame(version, b"PRIV", &private),
        id3_frame(version, b"MCDI", &[1, 2, 3, 4, 5, 6, 7, 8]),
        id3_frame(version, b"TSSE", &latin1("LAME 3.100")),
    ];
    match version {
        3 => {
            frames.push(id3_frame(version, b"TYER", &latin1("2020")));
            frames.push(id3_frame(version, b"TDAT", &latin1("0105")));
        }
        _ => frames.push(id3_frame(version, b"TDRC", &latin1("2020-05-01"))),
    }
    frames
}

fn id3v1() -> Vec<u8> {
    let mut tag = b"TAG".to_vec();
    for (text, len) in [("Old", 30), ("Artist", 30), ("Album", 30), ("2020", 4)] {
        let mut field = text.as_bytes().to_vec();
        field.resize(len, 0);
        tag.extend(field);
    }
    tag.extend([0u8; 28]);
    tag.extend([0, 3, 17]);
    tag
}

fn mp3_with(dir: &Path, name: &str, version: u8, frames: &[Vec<u8>], v1: bool) -> PathBuf {
    let body = frames.concat();
    let mut bytes = vec![b'I', b'D', b'3', version, 0, 0];
    bytes.extend(synch(body.len() as u32 + 64));
    bytes.extend(body);
    bytes.extend([0u8; 64]);
    bytes.extend(mpeg_audio());
    if v1 {
        bytes.extend(id3v1());
    }
    let path = dir.join(name);
    fs::write(&path, bytes).unwrap();
    path
}

fn ilst_data(kind: u32, payload: &[u8]) -> Vec<u8> {
    let mut body = kind.to_be_bytes().to_vec();
    body.extend([0u8; 4]);
    body.extend_from_slice(payload);
    m4a_atom(b"data", &body)
}

fn ilst_freeform(name: &str, payload: &[u8]) -> Vec<u8> {
    let mut body = m4a_atom(b"mean", &[&[0u8; 4][..], ITUNES_MEAN.as_bytes()].concat());
    body.extend(m4a_atom(
        b"name",
        &[&[0u8; 4][..], name.as_bytes()].concat(),
    ));
    body.extend(ilst_data(1, payload));
    m4a_atom(b"----", &body)
}

/// The atoms an iTunes or ffmpeg file carries, stored as those tools store them.
fn library_atoms() -> Vec<Vec<u8>> {
    vec![
        m4a_atom(b"\xa9nam", &ilst_data(1, b"Old")),
        m4a_atom(b"\xa9ART", &ilst_data(1, b"Artist")),
        m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf61.7.100")),
        m4a_atom(b"trkn", &ilst_data(0, &[0, 0, 0, 3, 0, 12, 0, 0])),
        m4a_atom(b"disk", &ilst_data(0, &[0, 0, 0, 1, 0, 2])),
        m4a_atom(b"gnre", &ilst_data(0, &[0, 18])),
        m4a_atom(b"tmpo", &ilst_data(21, &[0, 120])),
        m4a_atom(b"cpil", &ilst_data(21, &[1])),
        m4a_atom(b"rtng", &ilst_data(21, &[0])),
        ilst_freeform("MY NOTE", "\u{dc}n\u{ef}c\u{f6}d\u{e9}".as_bytes()),
        ilst_freeform("iTunNORM", b" 00000A2B 00000A2B"),
        ilst_freeform("FMPS_Rating", b"0.8"),
        m4a_atom(b"covr", &ilst_data(13, &jpeg(0x11))),
        m4a_atom(b"xid ", &ilst_data(1, b"label:isrc:XX0000000000")),
    ]
}

fn m4a_with(dir: &Path, name: &str, atoms: &[Vec<u8>]) -> PathBuf {
    let mut hdlr = vec![0u8; 8];
    hdlr.extend(b"mdirappl");
    hdlr.extend([0u8; 9]);
    let mut meta = vec![0u8; 4];
    meta.extend(m4a_atom(b"hdlr", &hdlr));
    meta.extend(m4a_atom(b"ilst", &atoms.concat()));
    let udta = m4a_atom(b"udta", &m4a_atom(b"meta", &meta));

    let path = dir.join(name);
    fs::write(&path, m4a_bytes(&[m4a_mvhd(), udta])).unwrap();
    path
}

fn plain_frames(path: &Path) -> (u8, Vec<PlainFrame>) {
    let (version, frames) = id3_frames(path).unwrap().unwrap();
    let plain = frames
        .iter()
        .map(|frame| plain_frame(version, frame).unwrap())
        .collect();
    (version, plain)
}

fn tail(path: &Path) -> Vec<u8> {
    let bytes = fs::read(path).unwrap();
    bytes[bytes.len() - 128..].to_vec()
}

#[test]
fn mp3_keeps_what_the_commit_didnt_touch() {
    for version in [3u8, 4] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, &format!("mp3-survivors-{version}"));
        let path = mp3_with(&dir, "track.mp3", version, &library_frames(version), true);
        let (_, before) = plain_frames(&path);

        commit(&path, &[set(Field::Title, "New")]).unwrap();

        let (written, after) = plain_frames(&path);
        assert_eq!(
            written, 4,
            "a v2.{version} tag is written as v2.4, as before this fix"
        );
        assert_eq!(tail(&path), id3v1(), "the ID3v1 tag is left as it was");

        let survivors: Vec<&PlainFrame> = before
            .iter()
            .filter(|f| !matches!(f.id(), "TIT2" | "TYER" | "TDAT"))
            .collect();
        let kept: Vec<&PlainFrame> = after
            .iter()
            .filter(|f| !matches!(f.id(), "TIT2") && !(version == 3 && f.id() == "TDRC"))
            .collect();
        assert_eq!(
            kept, survivors,
            "v2.{version}: order, encodings and values survive"
        );

        let fields = read(&path).unwrap();
        assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some("New"));
        assert_eq!(
            value_of(&fields, &Field::Year).as_deref(),
            Some("2020-05-01")
        );
        assert_eq!(value_of(&fields, &Field::TrackNo).as_deref(), Some("03"));
        assert_eq!(crate::art::cover_art(&path).unwrap().0, jpeg(0x11));
    }
}

#[test]
fn mp3_with_a_repeated_frame_takes_an_edit() {
    for version in [3u8, 4] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, &format!("mp3-repeats-{version}"));
        let date = id3_frame(version, b"TXXX", b"\0DATE\x002013");
        let comment = id3_frame(version, b"COMM", b"\0eng\0hi");
        let other = id3_frame(version, b"COMM", b"\0eng\0another");
        let frames = [
            id3_frame(version, b"TIT2", &latin1("Old")),
            date.clone(),
            comment.clone(),
            date,
            other,
            comment,
            id3_frame(version, b"TKEY", &latin1("Am")),
        ];
        let path = mp3_with(&dir, "track.mp3", version, &frames, false);
        let (_, before) = plain_frames(&path);

        commit(&path, &[set(Field::Title, "New")]).unwrap();

        let (_, after) = plain_frames(&path);
        let after: Vec<&PlainFrame> = after.iter().filter(|f| f.id() != "TIT2").collect();
        assert_eq!(
            after,
            [&before[1], &before[2], &before[4], &before[6]],
            "v2.{version}: one of each copy stays, in order, and a different comment is no copy"
        );

        commit(&path, &[set(Field::Comment, "Newer")]).unwrap();
        let fields = read(&path).unwrap();
        assert_eq!(value_of(&fields, &Field::Title).as_deref(), Some("New"));
        assert_eq!(value_of(&fields, &Field::Comment).as_deref(), Some("Newer"));
    }
}

#[test]
fn mp3_named_edits_change_only_their_own_frames() {
    let cases: [(Field, &str, &[&str]); 17] = [
        (Field::Title, "New", &["TIT2"]),
        (Field::Artist, "New", &["TPE1"]),
        (Field::Album, "New", &["TALB"]),
        (Field::AlbumArtist, "New", &["TPE2"]),
        (Field::Genre, "Jazz; Funk", &["TCON"]),
        (Field::Year, "1999", &["TDRC"]),
        (Field::OriginalDate, "1977-05-25", &["TDOR"]),
        (Field::TrackNo, "5", &["TRCK"]),
        (Field::DiscNo, "2", &["TPOS"]),
        (Field::Comment, "New", &["COMM"]),
        (Field::Composer, "New", &["TCOM"]),
        (Field::TitleSort, "New", &["TSOT"]),
        (Field::ArtistSort, "New", &["TSOP"]),
        (Field::AlbumArtistSort, "New", &["TSO2"]),
        (Field::AlbumSort, "New", &["TSOA"]),
        (Field::Lyrics, "New", &["USLT"]),
        (Field::Rating, "7.5", &["POPM", rating::FMPS_KEY]),
    ];

    for (field, value, owned) in &cases {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, &format!("mp3-owned-{field:?}"));
        let path = mp3_with(&dir, "track.mp3", 4, &library_frames(4), true);
        let others = |path: &Path| -> Vec<PlainFrame> {
            plain_frames(path)
                .1
                .into_iter()
                .filter(|f| !owned.contains(&f.key().as_str()))
                .collect()
        };
        let before = others(&path);

        commit(&path, &[set(field.clone(), value)]).unwrap();
        assert_eq!(others(&path), before, "{field:?} set");
        assert_eq!(
            value_of(&read(&path).unwrap(), field).as_deref(),
            Some(*value),
            "{field:?} reads back"
        );

        commit(&path, &[clear(field.clone())]).unwrap();
        assert_eq!(others(&path), before, "{field:?} cleared");
        assert_eq!(value_of(&read(&path).unwrap(), field), None, "{field:?}");
        assert_eq!(tail(&path), id3v1());
    }
}

#[test]
fn mp3_number_edits_keep_the_total() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "mp3-track-number");
    let path = mp3_with(&dir, "track.mp3", 4, &library_frames(4), false);

    commit(&path, &[set(Field::TrackNo, "5"), set(Field::DiscNo, "2")]).unwrap();
    let frames = plain_frames(&path).1;
    let text = |id: &str| frames.iter().find(|f| f.id() == id).map(|f| f.body.clone());
    assert_eq!(text("TRCK"), Some(b"\x035/12".to_vec()));
    assert_eq!(text("TPOS"), Some(b"\x032/02".to_vec()));
}

#[test]
fn clearing_a_number_with_a_total_follows_each_format() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "clear-totals");
    let numbers = [clear(Field::TrackNo), clear(Field::DiscNo)];
    let gone = |path: &Path| {
        let fields = read(path).unwrap();
        assert_eq!(value_of(&fields, &Field::TrackNo), None, "{path:?}");
        assert_eq!(value_of(&fields, &Field::DiscNo), None, "{path:?}");
    };

    // ID3 keeps the total inside the frame, so the frame goes whole.
    let mp3 = mp3_with(&dir, "track.mp3", 4, &library_frames(4), false);
    commit(&mp3, &numbers).unwrap();
    let frames = plain_frames(&mp3).1;
    let ids: Vec<&str> = frames.iter().map(PlainFrame::id).collect();
    assert!(
        !ids.iter().any(|id| ["TRCK", "TPOS"].contains(id)),
        "{ids:?}"
    );
    gone(&mp3);

    let flac = flac_with(
        &dir,
        "track.flac",
        b"rox",
        &[
            b"TITLE=Old",
            b"TRACKNUMBER=03/12",
            b"DISCNUMBER=1",
            b"DISCTOTAL=2",
        ],
    );
    commit(&flac, &numbers).unwrap();
    assert_eq!(
        raw_flac(&flac).1,
        ["TITLE=Old", "DISCTOTAL=2", "TRACKTOTAL=12"]
    );
    gone(&flac);

    let opus = opus_with(
        &dir,
        "track.opus",
        &opus_tags(b"rox", &[b"TRACKNUMBER=03/12", b"DISCNUMBER=1/2"], &[]),
    );
    commit(&opus, &numbers).unwrap();
    let (_, mut comments, _) = raw_comments(&opus);
    comments.sort();
    assert_eq!(comments, ["DISCTOTAL=2", "TRACKTOTAL=12"]);
    gone(&opus);

    let m4a = m4a_with(&dir, "track.m4a", &library_atoms());
    commit(&m4a, &numbers).unwrap();
    let numbered: Vec<Vec<u8>> = crate::mp4::ilst_children(&m4a)
        .unwrap()
        .into_iter()
        .filter(|raw| &raw[4..8] == b"trkn" || &raw[4..8] == b"disk")
        .collect();
    assert_eq!(
        numbered,
        [
            m4a_atom(b"trkn", &ilst_data(0, &[0, 0, 0, 0, 0, 12, 0, 0])),
            m4a_atom(b"disk", &ilst_data(0, &[0, 0, 0, 0, 0, 2, 0, 0])),
        ]
    );
    gone(&m4a);
}

#[test]
fn mp3_refuses_a_frame_lofty_cant_write_back() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "mp3-compressed");
    let zlib = [0, 0, 0, 3, 120, 156, 99, 112, 204, 5, 0, 0, 242, 0, 175];
    let mut compressed = id3_frame(4, b"TKEY", &zlib);
    compressed[9] = 0x09;
    let frames = [id3_frame(4, b"TIT2", &latin1("Old")), compressed];
    let path = mp3_with(&dir, "track.mp3", 4, &frames, false);
    let before = fs::read(&path).unwrap();

    let err = commit(&path, &[set(Field::Title, "New")]).unwrap_err();
    assert_eq!(err.refusal(), Some(&Refusal::Mp3Frame("TKEY".into())));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!tmp_path(&path).exists());
}

#[test]
fn m4a_keeps_what_the_commit_didnt_touch() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-survivors");
    let atoms = library_atoms();
    let path = m4a_with(&dir, "track.m4a", &atoms);

    commit(&path, &[set(Field::Title, "New")]).unwrap();

    let after = crate::mp4::ilst_children(&path).unwrap();
    let expected: Vec<Vec<u8>> = atoms[1..]
        .iter()
        .cloned()
        .chain([m4a_atom(b"\xa9nam", &ilst_data(1, b"New"))])
        .collect();
    assert_eq!(
        after, expected,
        "every other atom keeps its bytes and its place"
    );
    assert_eq!(
        value_of(&read(&path).unwrap(), &Field::Genre).as_deref(),
        Some("Rock"),
        "the numeric gnre still reads as its genre"
    );
}

#[test]
fn m4a_named_edits_change_only_their_own_atoms() {
    let cases: [(Field, &str, &[&[u8; 4]]); 4] = [
        (Field::Genre, "Jazz", &[b"\xa9gen", b"gnre"]),
        (Field::TrackNo, "5", &[b"trkn"]),
        (Field::DiscNo, "2", &[b"disk"]),
        (Field::Artist, "New", &[b"\xa9ART"]),
    ];

    for (field, value, owned) in &cases {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, &format!("m4a-owned-{field:?}"));
        let path = m4a_with(&dir, "track.m4a", &library_atoms());
        let others = |path: &Path| -> Vec<Vec<u8>> {
            crate::mp4::ilst_children(path)
                .unwrap()
                .into_iter()
                .filter(|raw| !owned.iter().any(|kind| &raw[4..8] == *kind))
                .collect()
        };
        let before = others(&path);

        commit(&path, &[set(field.clone(), value)]).unwrap();
        assert_eq!(others(&path), before, "{field:?}");
        assert_eq!(
            value_of(&read(&path).unwrap(), field).as_deref(),
            Some(*value),
            "{field:?} reads back"
        );
    }

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-owned-total");
    let path = m4a_with(&dir, "track.m4a", &library_atoms());
    commit(&path, &[set(Field::TrackNo, "5")]).unwrap();
    let mp4 = parse_mp4(&path).unwrap();
    let ilst = mp4.ilst().unwrap();
    assert_eq!((ilst.track(), ilst.track_total()), (Some(5), Some(12)));
}

#[test]
fn m4a_refuses_an_atom_lofty_cant_write_back() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-locale");
    let mut localised = m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf"));
    localised[23] = 0x01;
    let atoms = [m4a_atom(b"\xa9nam", &ilst_data(1, b"Old")), localised];
    let path = m4a_with(&dir, "track.m4a", &atoms);
    let before = fs::read(&path).unwrap();

    let err = commit(&path, &[set(Field::Title, "New")]).unwrap_err();
    assert_eq!(err.refusal(), Some(&Refusal::Mp4Atom("\u{a9}too".into())));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(!tmp_path(&path).exists());
}

fn repeated_atoms(between: Vec<u8>) -> Vec<Vec<u8>> {
    vec![
        m4a_atom(b"\xa9nam", &ilst_data(1, b"Old")),
        m4a_atom(b"\xa9ART", &ilst_data(1, b"One")),
        ilst_freeform("MY NOTE", b"a"),
        between,
        m4a_atom(b"\xa9ART", &ilst_data(1, b"Two")),
        ilst_freeform("MY NOTE", b"b"),
        m4a_atom(b"cpil", &ilst_data(21, &[1])),
    ]
}

fn artists(path: &Path) -> Vec<String> {
    read(path)
        .unwrap()
        .into_iter()
        .filter(|(field, _)| *field == Field::Artist)
        .map(|(_, value)| value)
        .collect()
}

#[test]
fn m4a_keeps_repeated_atoms_apart() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-repeats");
    let atoms = repeated_atoms(m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf")));
    let path = m4a_with(&dir, "track.m4a", &atoms);

    commit(&path, &[set(Field::Title, "New")]).unwrap();

    let expected: Vec<Vec<u8>> = atoms[1..]
        .iter()
        .cloned()
        .chain([m4a_atom(b"\xa9nam", &ilst_data(1, b"New"))])
        .collect();
    assert_eq!(crate::mp4::ilst_children(&path).unwrap(), expected);
    assert_eq!(artists(&path), ["One; Two"]);
}

#[test]
fn m4a_moves_repeats_ahead_when_a_neighbour_cant_stay_in_place() {
    // lofty parses a two byte tmpo and writes four, so the stretch can't stay as parsed.
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-moved-repeats");
    let atoms = repeated_atoms(m4a_atom(b"tmpo", &ilst_data(21, &[0, 99])));
    let path = m4a_with(&dir, "track.m4a", &atoms);

    commit(&path, &[set(Field::Title, "New")]).unwrap();

    let order = [1, 2, 4, 5, 3, 6];
    let expected: Vec<Vec<u8>> = order
        .iter()
        .map(|&ix| atoms[ix].clone())
        .chain([m4a_atom(b"\xa9nam", &ilst_data(1, b"New"))])
        .collect();
    assert_eq!(crate::mp4::ilst_children(&path).unwrap(), expected);
    assert_eq!(artists(&path), ["One; Two"]);
}

#[test]
fn m4a_folds_repeats_lofty_cant_write_back_apart() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-folded-repeats");
    let tmpo = |bpm: u8| m4a_atom(b"tmpo", &ilst_data(21, &[0, bpm]));
    let tool = m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf"));
    let atoms = [
        m4a_atom(b"\xa9nam", &ilst_data(1, b"Old")),
        tmpo(99),
        tool.clone(),
        tmpo(120),
    ];
    let path = m4a_with(&dir, "track.m4a", &atoms);

    commit(&path, &[set(Field::Title, "New")]).unwrap();

    let both = [ilst_data(21, &[0, 99]), ilst_data(21, &[0, 120])].concat();
    let expected = vec![
        m4a_atom(b"tmpo", &both),
        tool,
        m4a_atom(b"\xa9nam", &ilst_data(1, b"New")),
    ];
    assert_eq!(crate::mp4::ilst_children(&path).unwrap(), expected);
}

#[test]
fn m4a_edits_that_own_a_repeated_ident_replace_every_copy() {
    let tool = || m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf"));
    let cases = [
        (set(Field::Artist, "New"), b"\xa9ART".to_vec()),
        (set(Field::Custom("MY NOTE".into()), "c"), b"----".to_vec()),
        (
            Change {
                field: Field::Unknown("MY NOTE".into()),
                value: Some("c".into()),
            },
            b"----".to_vec(),
        ),
    ];

    for (ix, (change, kind)) in cases.into_iter().enumerate() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, &format!("m4a-owned-repeats-{ix}"));
        let atoms = repeated_atoms(tool());
        let path = m4a_with(&dir, "track.m4a", &atoms);

        commit(&path, std::slice::from_ref(&change)).unwrap();

        let after = crate::mp4::ilst_children(&path).unwrap();
        let owned: Vec<&Vec<u8>> = after.iter().filter(|raw| raw[4..8] == kind[..]).collect();
        assert_eq!(owned.len(), 1, "{change:?}");
        let others: Vec<&Vec<u8>> = after.iter().filter(|raw| raw[4..8] != kind[..]).collect();
        let expected: Vec<&Vec<u8>> = atoms.iter().filter(|raw| raw[4..8] != kind[..]).collect();
        assert_eq!(others, expected, "{change:?}");
    }
}

#[test]
fn the_ilst_check_accepts_a_fold_and_nothing_looser() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "verify-folds");
    let touched = Touched::new(&[set(Field::Title, "New")]);
    let one = m4a_atom(b"\xa9ART", &ilst_data(1, b"One"));
    let two = m4a_atom(b"\xa9ART", &ilst_data(1, b"Two"));
    let tool = m4a_atom(b"\xa9too", &ilst_data(1, b"Lavf"));
    let both = m4a_atom(
        b"\xa9ART",
        &[ilst_data(1, b"One"), ilst_data(1, b"Two")].concat(),
    );
    let swapped = m4a_atom(
        b"\xa9ART",
        &[ilst_data(1, b"Two"), ilst_data(1, b"One")].concat(),
    );

    let source = m4a_with(
        &dir,
        "source.m4a",
        &[one.clone(), tool.clone(), two.clone()],
    );
    let before = crate::mp4::ilst_children(&source).unwrap();
    let check = |name: &str, atoms: &[Vec<u8>]| {
        let path = m4a_with(&dir, name, atoms);
        verify_mp4(&before, &path, &touched, false)
    };

    assert!(check("kept.m4a", &[one.clone(), tool.clone(), two.clone()]).is_ok());
    assert!(check("folded.m4a", &[both, tool.clone()]).is_ok());
    assert!(check("ahead.m4a", &[one.clone(), two.clone(), tool.clone()]).is_ok());
    assert!(check("swapped.m4a", &[swapped, tool.clone()]).is_err());
    assert!(check("moved.m4a", &[tool.clone(), one.clone(), two]).is_err());
    assert!(check("lost.m4a", &[one, tool]).is_err());
}

fn row(key: &str, value: Option<&str>) -> Change {
    Change {
        field: Field::Unknown(key.into()),
        value: value.map(str::to_string),
    }
}

#[test]
fn mp3_and_m4a_total_rows_keep_the_number() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "total-rows");
    let body = |path: &Path, id: &str| {
        plain_frames(path)
            .1
            .into_iter()
            .find(|f| f.id() == id)
            .map(|f| f.body)
    };
    let pair = |path: &Path, kind: &[u8; 4]| {
        crate::mp4::ilst_children(path)
            .unwrap()
            .into_iter()
            .find(|raw| &raw[4..8] == kind)
            .map(|raw| raw[raw.len() - 8..].to_vec())
    };

    for (id, total) in [("TRCK", "13"), ("TPOS", "5")] {
        let mp3 = mp3_with(&dir, &format!("{id}.mp3"), 4, &library_frames(4), false);
        let number = if id == "TRCK" { "03" } else { "01" };

        commit(&mp3, &[row(id, Some(total))]).unwrap();
        assert_eq!(
            body(&mp3, id),
            Some(format!("\x03{number}/{total}").into_bytes())
        );

        commit(&mp3, &[row(id, None)]).unwrap();
        assert_eq!(body(&mp3, id), Some(format!("\x03{number}").into_bytes()));
    }

    for (kind, number) in [(b"trkn", 3u8), (b"disk", 1u8)] {
        let name = String::from_utf8_lossy(kind).to_string();
        let m4a = m4a_with(&dir, &format!("{name}.m4a"), &library_atoms());

        commit(&m4a, &[row(&name, Some("13"))]).unwrap();
        assert_eq!(pair(&m4a, kind), Some(vec![0, 0, 0, number, 0, 13, 0, 0]));

        commit(&m4a, &[row(&name, None)]).unwrap();
        assert_eq!(pair(&m4a, kind), Some(vec![0, 0, 0, number, 0, 0, 0, 0]));
    }
}

#[test]
fn vorbis_total_rows_edit_the_total_where_the_file_keeps_it() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "vorbis-total-rows");
    let flac = |name: &str, items: &[&[u8]]| flac_with(&dir, name, b"rox", items);

    let joined = flac(
        "joined.flac",
        &[b"TITLE=Old", b"TRACKNUMBER=03/12", b"ARTIST=A"],
    );
    commit(&joined, &[row("TRACKTOTAL", Some("13"))]).unwrap();
    assert_eq!(
        raw_flac(&joined).1,
        ["TITLE=Old", "TRACKNUMBER=03/13", "ARTIST=A"]
    );
    commit(&joined, &[row("TRACKTOTAL", None)]).unwrap();
    assert_eq!(
        raw_flac(&joined).1,
        ["TITLE=Old", "TRACKNUMBER=03", "ARTIST=A"]
    );

    let spelled = flac(
        "spelled.flac",
        &[b"DISCNUMBER=1", b"TOTALDISCS=2", b"ARTIST=A"],
    );
    commit(&spelled, &[row("DISCTOTAL", Some("3"))]).unwrap();
    assert_eq!(
        raw_flac(&spelled).1,
        ["DISCNUMBER=1", "TOTALDISCS=3", "ARTIST=A"]
    );

    let opus = opus_with(
        &dir,
        "joined.opus",
        &opus_tags(b"rox", &[b"TRACKNUMBER=3/12", b"discnumber=1/2"], &[]),
    );
    commit(&opus, &[row("DISCTOTAL", Some("4"))]).unwrap();
    assert_eq!(
        raw_comments(&opus).1,
        ["TRACKNUMBER=3/12", "discnumber=1/4"]
    );
}

#[test]
fn the_number_check_catches_a_dropped_number() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "number-check");
    let with = mp3_with(&dir, "with.mp3", 4, &library_frames(4), false);
    let frames: Vec<Vec<u8>> = library_frames(4)
        .into_iter()
        .filter(|f| &f[..4] != b"TRCK")
        .collect();
    let without = mp3_with(&dir, "without.mp3", 4, &frames, false);

    let before = numbers(&with).unwrap();
    let err = verify_numbers(&before, &without, &[row("TRCK", Some("13"))]).unwrap_err();
    assert!(err.contains("TrackNumber"), "{err}");
    assert!(verify_numbers(&before, &without, &[clear(Field::TrackNo)]).is_ok());

    // Same numbers, different digits: `03/12` read back as `3/12` is a change.
    let frames: Vec<Vec<u8>> = library_frames(4)
        .into_iter()
        .map(|f| match &f[..4] {
            b"TRCK" => id3_frame(4, b"TRCK", &latin1("3/12")),
            _ => f,
        })
        .collect();
    let unpadded = mp3_with(&dir, "unpadded.mp3", 4, &frames, false);
    let err = verify_numbers(&before, &unpadded, &[row("TPOS", Some("3"))]).unwrap_err();
    assert!(err.contains("TrackNumber"), "{err}");
    assert!(verify_numbers(&before, &unpadded, &[set(Field::TrackNo, "3")]).is_ok());
}

#[test]
fn number_and_total_edits_keep_the_other_part_as_stored() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "number-text");
    let trck = |path: &Path| {
        plain_frames(path)
            .1
            .into_iter()
            .find(|f| f.id() == "TRCK")
            .map(|f| String::from_utf8_lossy(&f.body[1..]).to_string())
    };
    let mp3 = |name: &str, text: &str| {
        let frames: Vec<Vec<u8>> = library_frames(4)
            .into_iter()
            .map(|f| match &f[..4] {
                b"TRCK" => id3_frame(4, b"TRCK", &latin1(text)),
                _ => f,
            })
            .collect();
        mp3_with(&dir, name, 4, &frames, false)
    };

    // The total edit keeps `03`, and the typed `013` keeps its zero too.
    let path = mp3("total.mp3", "03/12");
    commit(&path, &[row("TRCK", Some("013"))]).unwrap();
    assert_eq!(trck(&path).as_deref(), Some("03/013"));

    // The number edit keeps `012` and writes the number as typed.
    let path = mp3("number.mp3", "3/012");
    commit(&path, &[set(Field::TrackNo, "05")]).unwrap();
    assert_eq!(trck(&path).as_deref(), Some("05/012"));

    // Both at once.
    let path = mp3("both.mp3", "03/12");
    commit(&path, &[set(Field::TrackNo, "4"), row("TRCK", Some("09"))]).unwrap();
    assert_eq!(trck(&path).as_deref(), Some("4/09"));

    // A Vorbis number edit on a joined comment keeps the total in that comment.
    let items: [&[u8]; 3] = [b"TITLE=Old", b"TRACKNUMBER=03/012", b"ARTIST=A"];
    let flac = flac_with(&dir, "joined.flac", b"rox", &items);
    commit(&flac, &[set(Field::TrackNo, "05")]).unwrap();
    assert_eq!(
        raw_flac(&flac).1,
        ["TITLE=Old", "TRACKNUMBER=05/012", "ARTIST=A"]
    );

    let opus = opus_with(&dir, "joined.opus", &opus_tags(b"rox", &items, &[]));
    commit(&opus, &[set(Field::TrackNo, "05")]).unwrap();
    assert_eq!(
        raw_comments(&opus).1,
        ["TITLE=Old", "TRACKNUMBER=05/012", "ARTIST=A"]
    );

    // A clear still leaves the total as a comment of its own.
    commit(&flac, &[clear(Field::TrackNo)]).unwrap();
    assert_eq!(
        raw_flac(&flac).1,
        ["TITLE=Old", "ARTIST=A", "TRACKTOTAL=012"]
    );
}

#[test]
fn number_edits_leave_the_total_comments_as_stored() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "vorbis-total-keys");
    let items: [&[u8]; 6] = [
        b"TITLE=Old",
        b"TRACKNUMBER=3",
        b"totaltracks=12",
        b"TRACKTOTAL=12",
        b"DISCNUMBER=1",
        b"TOTALDISCS=2",
    ];
    let totals = |comments: Vec<String>| -> Vec<String> {
        comments
            .into_iter()
            .filter(|c| c.to_ascii_uppercase().contains("TOTAL"))
            .collect()
    };
    let stored = ["totaltracks=12", "TRACKTOTAL=12", "TOTALDISCS=2"];

    let edits = [
        set(Field::TrackNo, "5"),
        clear(Field::TrackNo),
        set(Field::DiscNo, "4"),
        clear(Field::DiscNo),
    ];
    for (ix, change) in edits.iter().enumerate() {
        let flac = flac_with(&dir, &format!("{ix}.flac"), b"rox", &items);
        commit(&flac, std::slice::from_ref(change)).unwrap();
        assert_eq!(totals(raw_flac(&flac).1), stored, "flac {change:?}");

        let opus = opus_with(
            &dir,
            &format!("{ix}.opus"),
            &opus_tags(b"rox", &items[1..], &[]),
        );
        commit(&opus, std::slice::from_ref(change)).unwrap();
        assert_eq!(totals(raw_comments(&opus).1), stored, "opus {change:?}");
    }

    // A total comment holds its place among the others too.
    let flac = flac_with(&dir, "order.flac", b"rox", &items);
    commit(&flac, &[set(Field::TrackNo, "5")]).unwrap();
    assert_eq!(
        raw_flac(&flac).1,
        [
            "TITLE=Old",
            "TRACKNUMBER=5",
            "totaltracks=12",
            "TRACKTOTAL=12",
            "DISCNUMBER=1",
            "TOTALDISCS=2"
        ]
    );
}

#[test]
fn two_total_comments_edit_together_and_read_as_one() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "two-totals");
    let text = |path: &Path, key: &str| {
        read_unknown(path)
            .unwrap()
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| match v {
                UnknownValue::Text(text) => text,
                UnknownValue::Binary(_) => panic!("{key} read as binary"),
            })
    };

    let items: [&[u8]; 7] = [
        b"TRACKNUMBER=3",
        b"totaltracks=12",
        b"MOOD=Calm",
        b"TRACKTOTAL=12",
        b"DISCNUMBER=1/2",
        b"TOTALDISCS=2",
        b"MOOD=Calm",
    ];
    let differ: [&[u8]; 3] = [b"TRACKNUMBER=3", b"TRACKTOTAL=12", b"TOTALTRACKS=13"];

    // Each format gets the same files: equal totals, a joined number beside a total, and
    // totals that disagree.
    type Raw = fn(&Path) -> Vec<String>;
    let make = |name: &str, items: &[&[u8]], opus: bool| -> PathBuf {
        if opus {
            opus_with(
                &dir,
                &format!("{name}.opus"),
                &opus_tags(b"rox", items, &[]),
            )
        } else {
            flac_with(&dir, &format!("{name}.flac"), b"rox", items)
        }
    };
    let formats: [(bool, Raw); 2] = [(false, |p| raw_flac(p).1), (true, |p| raw_comments(p).1)];

    for (opus, raw) in formats {
        let path = make("equal", &items, opus);
        assert_eq!(
            text(&path, "TRACKTOTAL").as_deref(),
            Some("12"),
            "opus {opus}"
        );
        assert_eq!(
            text(&path, "DISCTOTAL").as_deref(),
            Some("2"),
            "opus {opus}"
        );
        // Any other repeated comment still reads as two values, equal or not.
        assert_eq!(
            text(&path, "MOOD").as_deref(),
            Some("Calm; Calm"),
            "opus {opus}"
        );

        commit(
            &path,
            &[row("TRACKTOTAL", Some("13")), row("DISCTOTAL", Some("3"))],
        )
        .unwrap();
        assert_eq!(
            raw(&path),
            [
                "TRACKNUMBER=3",
                "totaltracks=13",
                "MOOD=Calm",
                "TRACKTOTAL=13",
                "DISCNUMBER=1/3",
                "TOTALDISCS=3",
                "MOOD=Calm"
            ],
            "opus {opus}"
        );
        assert_eq!(
            text(&path, "TRACKTOTAL").as_deref(),
            Some("13"),
            "opus {opus}"
        );
        assert_eq!(
            text(&path, "DISCTOTAL").as_deref(),
            Some("3"),
            "opus {opus}"
        );

        commit(&path, &[row("TRACKTOTAL", None), row("DISCTOTAL", None)]).unwrap();
        assert_eq!(
            raw(&path),
            ["TRACKNUMBER=3", "MOOD=Calm", "DISCNUMBER=1", "MOOD=Calm"],
            "opus {opus}"
        );
        assert_eq!(text(&path, "TRACKTOTAL"), None, "opus {opus}");

        // Totals that disagree show both, and an edit gives them one value.
        let path = make("differ", &differ, opus);
        assert_eq!(
            text(&path, "TRACKTOTAL").as_deref(),
            Some("12; 13"),
            "opus {opus}"
        );
        commit(&path, &[row("TRACKTOTAL", Some("14"))]).unwrap();
        assert_eq!(
            raw(&path),
            ["TRACKNUMBER=3", "TRACKTOTAL=14", "TOTALTRACKS=14"],
            "opus {opus}"
        );
        assert_eq!(
            text(&path, "TRACKTOTAL").as_deref(),
            Some("14"),
            "opus {opus}"
        );
    }
}

#[test]
fn an_id3_walk_that_loses_its_place_reads_as_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "id3-lost-walk");

    let clean = mp3_with(&dir, "clean.mp3", 4, &library_frames(4), false);
    let whole = id3_frames(&clean).unwrap().unwrap().1.len();
    assert_eq!(whole, library_frames(4).len());

    // Bytes that are neither a frame id nor padding, with real frames after them.
    let mut frames = vec![id3_frame(4, b"TIT2", &latin1("Kept"))];
    frames.push(b"\x01\x02not a frame".to_vec());
    frames.extend(library_frames(4));
    let lost = mp3_with(&dir, "lost.mp3", 4, &frames, false);

    assert!(id3_frames(&lost).is_err());
}

#[test]
fn id3_and_ilst_checks_catch_a_changed_neighbour() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "verify-neighbours");
    let touched = Touched::new(&[set(Field::Title, "New")]);

    let mp3 = mp3_with(&dir, "a.mp3", 4, &library_frames(4), false);
    let before = id3_frames(&mp3).unwrap().unwrap();
    let mut frames = library_frames(4);
    frames[5] = id3_frame(4, b"TKEY", &latin1("Bm"));
    let changed = mp3_with(&dir, "b.mp3", 4, &frames, false);
    let err = verify_id3(&before, &changed, &touched, false).unwrap_err();
    assert!(err.contains("TKEY"), "{err}");

    let m4a = m4a_with(&dir, "a.m4a", &library_atoms());
    let before = crate::mp4::ilst_children(&m4a).unwrap();
    let mut atoms = library_atoms();
    atoms[6] = m4a_atom(b"tmpo", &ilst_data(21, &[0, 0, 0, 120]));
    let changed = m4a_with(&dir, "b.m4a", &atoms);
    let err = verify_mp4(&before, &changed, &touched, false).unwrap_err();
    assert!(err.contains("tmpo"), "{err}");
}

#[test]
fn opus_writes_every_field_and_reads_it_back() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "opus-fields");
    let path = opus_file(&dir, "track.opus");
    let fields = [
        (Field::Title, "Ninety"),
        (Field::Artist, "Nine"),
        (Field::Album, "Numbers"),
        (Field::AlbumArtist, "Various"),
        (Field::Genre, "Electronic; Ambient"),
        (Field::Year, "2020"),
        (Field::TrackNo, "07"),
        (Field::DiscNo, "2"),
        (Field::Comment, "a note"),
        (Field::Composer, "Someone"),
        (Field::TitleSort, "Ninety, The"),
        (Field::ArtistSort, "Nine, The"),
        (Field::AlbumArtistSort, "Various, The"),
        (Field::AlbumSort, "Numbers, The"),
        (Field::Lyrics, "la la la"),
        (Field::Rating, "7.5"),
        (Field::Custom("ROX_TEST".into()), "kept"),
        (Field::Unknown("MY NOTE".into()), "unknown"),
    ];
    let mut changes: Vec<Change> = fields.iter().map(|(f, v)| set(f.clone(), v)).collect();
    changes.push(tempo_change(127.6));
    commit(&path, &changes).unwrap();

    let got = read(&path).unwrap();
    for (field, value) in &fields {
        let expected = match field {
            Field::TrackNo => "7",
            Field::Unknown(_) => continue,
            _ => value,
        };
        assert_eq!(
            value_of(&got, field).as_deref(),
            Some(expected),
            "{field:?}"
        );
    }
    let rows = read_unknown(&path).unwrap();
    assert_eq!(text_of(&rows, "MY NOTE").as_deref(), Some("unknown"));
    assert_eq!(text_of(&rows, "BPM").as_deref(), Some("128"));

    let row = crate::scanner::read_one(&path).unwrap();
    assert_eq!(row.title, "Ninety");
    assert_eq!(row.bpm, Some(128.0));
    assert_eq!(row.rating, 75);
    assert_eq!(crate::rating::read_path(&path), Some(75));

    let (_, items, _) = raw_comments(&path);
    assert!(
        items.iter().any(|c| c == "FMPS_Rating=0.75"),
        "the rating rides FMPS_Rating like FLAC's: {items:?}"
    );
    assert_eq!(
        items.iter().filter(|c| c.starts_with("GENRE=")).count(),
        2,
        "a genre list writes one comment per genre"
    );

    commit(&path, &[clear(Field::Title), clear(Field::Rating)]).unwrap();
    let got = read(&path).unwrap();
    assert_eq!(value_of(&got, &Field::Title), None);
    assert_eq!(value_of(&got, &Field::Rating), None);
    assert_eq!(value_of(&got, &Field::Artist).as_deref(), Some("Nine"));
}

#[test]
fn opus_cover_reads_back_with_its_bytes_and_type() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "opus-cover");
    let path = opus_file(&dir, "track.opus");
    let front = jpeg(0x11);
    let back = jpeg(0x22);
    commit_with(
        &path,
        &[set(Field::Title, "Covered")],
        &[
            set_pic(PicKind::Front, front.clone()),
            set_pic(PicKind::Back, back.clone()),
        ],
    )
    .unwrap();

    let pics = read_pictures(&path).unwrap();
    assert_eq!(pics.len(), 2);
    for (kind, bytes) in [(PicKind::Front, &front), (PicKind::Back, &back)] {
        let (_, data, mime) = pics.iter().find(|(k, _, _)| *k == kind).unwrap();
        assert_eq!(data, bytes, "{kind:?}");
        assert_eq!(mime, "image/jpeg");
    }

    let stored = parse_opus(&path).unwrap();
    let types: Vec<PictureType> = stored
        .vorbis_comments()
        .pictures()
        .iter()
        .map(|(p, _)| p.pic_type())
        .collect();
    assert_eq!(types, [PictureType::CoverFront, PictureType::CoverBack]);
    let (_, items, _) = raw_comments(&path);
    assert_eq!(
        items
            .iter()
            .filter(|c| c.starts_with("METADATA_BLOCK_PICTURE="))
            .count(),
        2
    );
    assert_eq!(crate::art::cover_art(&path).unwrap().0, front);

    commit_with(
        &path,
        &[],
        &[PicChange {
            kind: PicKind::Front,
            data: None,
        }],
    )
    .unwrap();
    let pics = read_pictures(&path).unwrap();
    assert_eq!(pics.len(), 1);
    assert_eq!((pics[0].0, &pics[0].1), (PicKind::Back, &back));
}

#[test]
fn opus_gains_go_in_as_r128_and_read_back_as_measured() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "opus-gain");
    let path = opus_with(
        &dir,
        "track.opus",
        &opus_tags(
            b"rox",
            &[
                b"replaygain_track_gain=-3.00 dB",
                b"REPLAYGAIN_TRACK_PEAK=0.5",
                b"TITLE=Levelled",
            ],
            &[],
        ),
    );
    let head = ogg::Stream::read(&path).unwrap().head;

    commit_replay_gain(
        &path,
        ReplayGain {
            track_db: Some(-6.5),
            track_peak: Some(0.998762),
            album_db: Some(-8.1),
            album_peak: Some(1.023),
        },
    )
    .unwrap();

    let (_, items, _) = raw_comments(&path);
    assert!(
        items.contains(&"R128_TRACK_GAIN=-2944".to_string()),
        "{items:?}"
    );
    assert!(
        items.contains(&"R128_ALBUM_GAIN=-3354".to_string()),
        "{items:?}"
    );
    assert!(
        !items
            .iter()
            .any(|c| c.to_ascii_uppercase().starts_with("REPLAYGAIN_")),
        "no REPLAYGAIN_* and no peaks in an Opus file: {items:?}"
    );
    assert!(items.contains(&"TITLE=Levelled".to_string()));
    assert_eq!(
        ogg::Stream::read(&path).unwrap().head,
        head,
        "OpusHead, output gain included, is untouched"
    );

    let rg = crate::scanner::read_one(&path).unwrap().replay_gain;
    assert_eq!(rg.track_db, Some(-6.5));
    assert!((rg.album_db.unwrap() - -8.1).abs() <= 1.0 / 512.0, "{rg:?}");
    assert_eq!((rg.track_peak, rg.album_peak), (None, None));

    let measured = -6.537_f32;
    commit_replay_gain(
        &path,
        ReplayGain {
            track_db: Some(measured),
            ..ReplayGain::default()
        },
    )
    .unwrap();
    let rg = crate::scanner::read_one(&path).unwrap().replay_gain;
    assert!(
        (rg.track_db.unwrap() - measured).abs() <= 1.0 / 512.0,
        "{rg:?}"
    );
    assert_eq!(rg.album_db, None, "a None clears the album gain");

    let additions = replay_gain_additions(
        &path,
        ReplayGain {
            album_db: Some(-9.0),
            ..ReplayGain::default()
        },
    );
    commit(&path, &additions).unwrap();
    let rg = crate::scanner::read_one(&path).unwrap().replay_gain;
    assert_eq!(rg.album_db, Some(-9.0));
    assert!(
        (rg.track_db.unwrap() - measured).abs() <= 1.0 / 512.0,
        "an addition leaves the track gain alone"
    );

    let err = commit(
        &path,
        &[set(Field::ReplayGain(GainKind::TrackDb), "-1.00 dB")],
    )
    .unwrap_err();
    assert_eq!(err.refusal(), Some(&Refusal::OpusReplayGain), "{err}");
}

#[test]
fn opus_gain_additions_keep_the_gain_they_werent_given() {
    let step = 1.0 / 512.0;
    let track_only = ReplayGain {
        track_db: Some(-6.5),
        ..ReplayGain::default()
    };
    let album_only = ReplayGain {
        album_db: Some(-9.0),
        ..ReplayGain::default()
    };
    let replaygain: [&[u8]; 4] = [
        b"REPLAYGAIN_TRACK_GAIN=-7.00 dB",
        b"REPLAYGAIN_TRACK_PEAK=0.9",
        b"replaygain_album_gain=-8.25 dB",
        b"REPLAYGAIN_ALBUM_PEAK=1.1",
    ];
    let both: Vec<&[u8]> = replaygain
        .iter()
        .copied()
        .chain([&b"R128_TRACK_GAIN=-1000"[..], b"R128_ALBUM_GAIN=-500"])
        .collect();
    let cases: [(&str, &[&[u8]], ReplayGain); 3] = [
        ("track-only", &replaygain, track_only),
        ("album-only", &replaygain, album_only),
        ("both-schemes", &both, track_only),
    ];

    for (name, items, gain) in cases {
        let tmp = tempfile::tempdir().unwrap();
        let dir = scratch(&tmp, &format!("opus-gain-carry-{name}"));
        let path = opus_with(&dir, "track.opus", &opus_tags(b"rox", items, &[]));
        let before = crate::scanner::read_one(&path).unwrap().replay_gain;
        assert_eq!(
            (before.track_db, before.album_db),
            (Some(-7.0), Some(-8.25)),
            "{name}: the scanner starts on the REPLAYGAIN_* pair"
        );

        commit(&path, &replay_gain_additions(&path, gain)).unwrap();

        let after = crate::scanner::read_one(&path).unwrap().replay_gain;
        let expect = |given: Option<f32>, old: Option<f32>| given.or(old).unwrap();
        for (label, got, want) in [
            (
                "track",
                after.track_db,
                expect(gain.track_db, before.track_db),
            ),
            (
                "album",
                after.album_db,
                expect(gain.album_db, before.album_db),
            ),
        ] {
            let got = got.unwrap_or_else(|| panic!("{name}: the {label} gain is gone"));
            assert!(
                (got - want).abs() <= step,
                "{name} {label}: {got} vs {want}"
            );
        }

        let (_, items, _) = raw_comments(&path);
        assert!(
            !items
                .iter()
                .any(|c| c.to_ascii_uppercase().starts_with("REPLAYGAIN_")),
            "{name}: {items:?}"
        );
    }
}

#[test]
fn opus_replaygain_comments_survive_an_unrelated_edit() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "opus-replaygain-kept");
    let path = opus_with(
        &dir,
        "track.opus",
        &opus_tags(b"rox", &[b"REPLAYGAIN_TRACK_GAIN=-7.35 dB"], &[]),
    );
    commit(&path, &[set(Field::Title, "Levelled")]).unwrap();
    let rg = crate::scanner::read_one(&path).unwrap().replay_gain;
    assert_eq!(rg.track_db, Some(-7.35));
}

#[test]
fn opus_keeps_what_the_commit_didnt_touch() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "opus-survivors");
    let vendor = "rox test vendor \u{2603}".as_bytes();
    let items: [&[u8]; 9] = [
        b"encoder=Lavc62.28.102 libopus",
        b"zeta=last",
        b"MY NOTE=one",
        b"TITLE=Old",
        b"MY NOTE=two",
        b"alpha=first",
        b"TRACKNUMBER=03/12",
        b"RATING=80",
        b"Artist=Mixed Case Key",
    ];
    let path = opus_with(&dir, "track.opus", &opus_tags(vendor, &items, &[0u8; 64]));

    commit(&path, &[set(Field::Title, "New")]).unwrap();

    let (got_vendor, got, trailing) = raw_comments(&path);
    assert_eq!(
        got_vendor, vendor,
        "the vendor string is kept byte for byte"
    );
    let expected: Vec<String> = items
        .iter()
        .map(|c| match c.starts_with(b"TITLE=") {
            true => "TITLE=New".to_string(),
            false => String::from_utf8(c.to_vec()).unwrap(),
        })
        .collect();
    assert_eq!(
        got, expected,
        "repeats, order, case and unconverted numbers all survive"
    );
    assert!(
        trailing.is_empty(),
        "lofty drops zero padding, which RFC 7845 allows"
    );
    assert_eq!(
        value_of(&read(&path).unwrap(), &Field::Rating).as_deref(),
        Some("8")
    );
}

#[test]
fn opus_refuses_shapes_lofty_cant_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "opus-refusals");
    let serial = opus_serial();
    let fixture = fs::read(opus_fixture()).unwrap();
    let tags = |items: &[&[u8]], trailing: &[u8]| opus_tags(b"rox", items, trailing);

    let mut cases: Vec<(&str, PathBuf)> = Vec::new();

    let mut other: Vec<Vec<u8>> = raw_pages(&fixture);
    for page in &mut other {
        page[14..18].copy_from_slice(&(serial ^ 1).to_le_bytes());
        reseal(page);
    }
    let chained = dir.join("chained.opus");
    fs::write(&chained, [fixture.clone(), other.concat()].concat()).unwrap();
    cases.push(("more than one logical stream", chained));

    let mut interleaved = Vec::new();
    for (a, b) in raw_pages(&fixture).into_iter().zip(&other) {
        interleaved.extend(a);
        interleaved.extend_from_slice(b);
    }
    let multiplexed = dir.join("multiplexed.opus");
    fs::write(&multiplexed, interleaved).unwrap();
    cases.push(("more than one logical stream", multiplexed));

    cases.push((
        "binary data after the comments",
        opus_with(&dir, "binary.opus", &tags(&[b"TITLE=x"], &[1, 2, 3])),
    ));
    cases.push((
        "a vendor string that isn't UTF-8",
        opus_with(&dir, "vendor.opus", &opus_tags(&[0xff, 0xfe], &[], &[])),
    ));
    cases.push((
        "an empty comment",
        opus_with(&dir, "empty.opus", &tags(&[b"MOOD="], &[])),
    ));
    cases.push((
        "a comment that has no key",
        opus_with(&dir, "keyless.opus", &tags(&[b"just words"], &[])),
    ));
    cases.push((
        "a comment that isn't UTF-8",
        opus_with(&dir, "latin1.opus", &tags(&[b"TITLE=caf\xe9"], &[])),
    ));
    cases.push((
        "a comment key outside the Vorbis character set",
        opus_with(&dir, "key.opus", &tags(&[b"MO~OD=x"], &[])),
    ));
    cases.push((
        "a cover that can't be decoded",
        opus_with(
            &dir,
            "cover.opus",
            &tags(&[b"METADATA_BLOCK_PICTURE=not a picture"], &[]),
        ),
    ));
    cases.push((
        "audio on the last page of the tags",
        opus_with_page(
            &dir,
            "shared.opus",
            ogg_page(serial, 1, &[&tags(&[], &[]), b"audio"]),
        ),
    ));

    let mut corrupt = fixture.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0x40;
    let crc = dir.join("crc.opus");
    fs::write(&crc, corrupt).unwrap();
    cases.push(("a page that fails its checksum", crc));

    let junk = dir.join("junk.opus");
    fs::write(&junk, [fixture.clone(), vec![b'T'; 128]].concat()).unwrap();
    cases.push(("bytes that aren't an Ogg page", junk));

    let mut gapped = raw_pages(&fixture);
    renumber(&mut gapped[2..], 3);
    let gap = dir.join("gap.opus");
    fs::write(&gap, gapped.concat()).unwrap();
    cases.push(("a gap in the page sequence", gap));

    for (reason, path) in cases {
        let before = fs::read(&path).unwrap();
        let err = commit_with(
            &path,
            &[set(Field::Title, "Nope")],
            &[set_pic(PicKind::Front, jpeg(0x55))],
        )
        .expect_err(reason);
        assert_eq!(
            err.detail(),
            format!(
                "writing tags into an Opus file with {reason} is not supported: {}",
                path.display()
            )
        );
        assert!(err.refusal().is_some(), "{reason}");
        assert_eq!(fs::read(&path).unwrap(), before, "{reason}");
        assert!(!tmp_path(&path).exists(), "{reason}");
    }
}

#[test]
fn opus_coverart_comes_back_as_a_block_picture_with_its_bytes() {
    use base64::Engine as _;

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "opus-coverart");
    let image = jpeg(0x66);
    let item = format!(
        "COVERART={}",
        base64::engine::general_purpose::STANDARD.encode(&image)
    );
    let path = opus_with(
        &dir,
        "track.opus",
        &opus_tags(b"rox", &[item.as_bytes()], &[]),
    );

    commit(&path, &[set(Field::Title, "Converted")]).unwrap();
    let (_, items, _) = raw_comments(&path);
    assert!(
        items.iter().all(|c| !c.starts_with("COVERART=")),
        "{items:?}"
    );
    let pics = read_pictures(&path).unwrap();
    assert_eq!(pics.len(), 1);
    assert_eq!((pics[0].0, &pics[0].1), (PicKind::Front, &image));
}

#[test]
fn opus_audio_check_catches_damage() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "opus-damage");
    let path = opus_paged(&dir, "track.opus");
    let original = ogg::Stream::read(&path).unwrap();
    commit(&path, &[set(Field::Title, "Checked")]).unwrap();
    let written = ogg::Stream::read(&path).unwrap();
    original
        .same_audio(&written)
        .expect("a clean rewrite passes");

    let pages = raw_pages(&fs::read(&path).unwrap());
    let damaged = |name: &str, pages: Vec<Vec<u8>>| {
        let out = dir.join(name);
        fs::write(&out, pages.concat()).unwrap();
        let stream = ogg::Stream::read(&out).unwrap();
        assert_eq!(stream.problem(), None, "{name} is a well formed file");
        original.same_audio(&stream).unwrap_err()
    };

    let mut byte = pages.clone();
    let page = &mut byte[3];
    let at = page.len() - 10;
    page[at] ^= 0x01;
    reseal(page);
    assert!(
        damaged("byte.opus", byte).starts_with("audio packets changed"),
        "one flipped audio byte"
    );

    let mut dropped = pages.clone();
    dropped.remove(4);
    renumber(&mut dropped[4..], 4);
    assert!(
        damaged("dropped.opus", dropped).starts_with("audio packets changed"),
        "a dropped page"
    );

    let mut granule = pages.clone();
    let page = &mut granule[3];
    let value = u64::from_le_bytes(page[6..14].try_into().unwrap()) + 960;
    page[6..14].copy_from_slice(&value.to_le_bytes());
    reseal(page);
    assert_eq!(
        damaged("granule.opus", granule),
        "granule positions changed across the write"
    );

    let mut head = pages.clone();
    let page = &mut head[0];
    page[28 + 16] ^= 0x01;
    reseal(page);
    assert_eq!(
        damaged("head.opus", head),
        "OpusHead changed across the write"
    );
}

#[test]
fn opus_tags_grow_past_a_page_and_shrink_back() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "opus-pages");
    let path = opus_file(&dir, "track.opus");
    let original = ogg::Stream::read(&path).unwrap();
    let pages_before = raw_pages(&fs::read(&path).unwrap()).len();

    let long = "x".repeat(20_000);
    commit(&path, &[set(Field::Custom("LONG".into()), &long)]).unwrap();
    let grown = raw_pages(&fs::read(&path).unwrap()).len();
    assert!(
        grown >= pages_before + 2,
        "the tags now span three pages: {pages_before} then {grown}"
    );
    original
        .same_audio(&ogg::Stream::read(&path).unwrap())
        .unwrap();
    assert_eq!(
        value_of(&read(&path).unwrap(), &Field::Custom("LONG".into())).as_deref(),
        Some(long.as_str())
    );

    commit(&path, &[clear(Field::Custom("LONG".into()))]).unwrap();
    assert_eq!(raw_pages(&fs::read(&path).unwrap()).len(), pages_before);
    original
        .same_audio(&ogg::Stream::read(&path).unwrap())
        .unwrap();
    assert_eq!(
        value_of(&read(&path).unwrap(), &Field::Custom("LONG".into())),
        None
    );
}

#[test]
fn opus_carries_an_acoustic_vector() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "opus-embedding");
    let path = opus_file(&dir, "track.opus");
    let vec: Vec<f32> = (0..16).map(|i| i as f32 * 0.25 - 2.0).collect();
    assert!(embed_tag::writable(&path));
    commit_embedding(&path, "builtin-v1", &vec).unwrap();
    assert_eq!(embed_tag::read(&path, "builtin-v1", vec.len()), Some(vec));
}

#[test]
fn an_original_date_lands_on_each_formats_own_key() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "original-date");
    let original = set(Field::OriginalDate, "1977-05-25");

    // Vorbis keeps the date under ORIGINALDATE, and a bare ORIGINALYEAR beside it would be a
    // second, stale answer.
    let flac = flac_with(
        &dir,
        "track.flac",
        b"rox",
        &[b"TITLE=Kept", b"ORIGINALYEAR=1976", b"DATE=1999"],
    );
    commit(&flac, std::slice::from_ref(&original)).unwrap();
    let comments = raw_flac(&flac).1;
    assert!(
        comments.contains(&"ORIGINALDATE=1977-05-25".to_string()),
        "{comments:?}"
    );
    assert!(
        !comments
            .iter()
            .any(|c| c.to_ascii_uppercase().starts_with("ORIGINALYEAR=")),
        "{comments:?}"
    );
    assert!(comments.contains(&"DATE=1999".to_string()), "{comments:?}");

    let fields = read(&flac).unwrap();
    assert_eq!(
        value_of(&fields, &Field::OriginalDate).as_deref(),
        Some("1977-05-25")
    );
    assert_eq!(value_of(&fields, &Field::Year).as_deref(), Some("1999"));

    // ID3 has a frame of its own for it.
    let mp3 = mp3_file(&dir, "track.mp3");
    commit(&mp3, std::slice::from_ref(&original)).unwrap();
    let frames = plain_frames(&mp3).1;
    assert!(frames.iter().any(|f| f.id() == "TDOR"), "{frames:?}");
    assert!(!frames.iter().any(|f| f.id() == "TDRC"), "{frames:?}");
    assert_eq!(
        value_of(&read(&mp3).unwrap(), &Field::OriginalDate).as_deref(),
        Some("1977-05-25")
    );

    // MP4 has no atom for it, so it goes in the iTunes freeform one Picard writes. The bare
    // name is how ilst_key spells an atom under the iTunes mean.
    let m4a = m4a_file(&dir, "track.m4a");
    commit(&m4a, std::slice::from_ref(&original)).unwrap();
    assert_eq!(atoms_under(&m4a, "ORIGINALDATE"), ["1977-05-25"]);
}

#[test]
fn the_editor_shows_the_fuller_of_two_original_dates_once() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "original-date-pair");
    let flac = flac_with(
        &dir,
        "track.flac",
        b"rox",
        &[b"ORIGINALYEAR=1977", b"ORIGINALDATE=1977-05-25"],
    );

    let fields = read(&flac).unwrap();
    let originals: Vec<&String> = fields
        .iter()
        .filter(|(field, _)| *field == Field::OriginalDate)
        .map(|(_, value)| value)
        .collect();
    assert_eq!(originals, ["1977-05-25"]);
}

/// One file of each format the writer takes, by name.
fn each_format(dir: &Path) -> [(&'static str, PathBuf); 7] {
    [
        ("mp3", mp3_file(dir, "track.mp3")),
        ("flac", flac_file(dir, "track.flac")),
        ("opus", opus_file(dir, "track.opus")),
        ("m4a", m4a_file(dir, "track.m4a")),
        ("wv", wavpack_file(dir, "track.wv")),
        ("ape", ape_file(dir, "track.ape")),
        ("mpc", musepack_file(dir, "track.mpc")),
    ]
}

/// The scanner's reading. Its probe passes over the bare MP4 fixture, so that one reads its
/// `ilst` through the same table.
fn scanned(path: &Path, tag: crate::text_tags::TextTag) -> String {
    if path.extension().is_some_and(|ext| ext == "m4a") {
        let ilst = parse_mp4(path).unwrap().ilst().cloned().unwrap_or_default();
        let raw = crate::text_tags::raw_ilst(&ilst);
        let lists = mp4_lists(&ilst);
        let mut generic: Tag = ilst.into();
        restore_lists(&mut generic, &lists);
        return crate::text_tags::read(Some(&generic), &raw)
            .get(tag)
            .to_string();
    }

    crate::scanner::read_one(path)
        .unwrap()
        .text_tags
        .get(tag)
        .to_string()
}

#[test]
fn every_shown_text_tag_writes_and_reads_back_in_every_format() {
    use crate::text_tags::TextTag;

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "text-tags");

    for (format, path) in each_format(&dir) {
        for tag in TextTag::SHOWN {
            let value = format!("{} one; {} two", tag.column(), tag.column());
            commit(&path, &[set(Field::Text(tag), &value)])
                .unwrap_or_else(|e| panic!("{format} {tag:?}: {e:?}"));

            assert_eq!(scanned(&path, tag), value, "{format} {tag:?} scans back");
            assert_eq!(
                value_of(&read(&path).unwrap(), &Field::Text(tag)).as_deref(),
                Some(value.as_str()),
                "{format} {tag:?} shows on one editor row"
            );
        }

        // Each tag kept its own value through the others' writes.
        for tag in TextTag::SHOWN {
            assert!(
                scanned(&path, tag).starts_with(tag.column()),
                "{format} {tag:?}"
            );
        }

        for tag in TextTag::SHOWN {
            commit(&path, &[clear(Field::Text(tag))])
                .unwrap_or_else(|e| panic!("{format} {tag:?} clear: {e:?}"));
            assert_eq!(scanned(&path, tag), "", "{format} {tag:?} clears");
        }

        let rows = read(&path).unwrap();
        assert!(
            !rows
                .iter()
                .any(|(field, _)| matches!(field, Field::Text(_))),
            "{format}: {rows:?}"
        );
    }
}

#[test]
fn a_text_tag_write_replaces_every_key_the_scanner_reads_it_from() {
    use crate::text_tags::TextTag;

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "text-tag-keys");

    // The scanner reads PUBLISHER as the label where LABEL is missing, so a clear takes both.
    let flac = flac_with(
        &dir,
        "track.flac",
        b"rox",
        &[b"TITLE=Kept", b"PUBLISHER=Old House"],
    );
    assert_eq!(scanned(&flac, TextTag::Label), "Old House");

    commit(&flac, &[set(Field::Text(TextTag::Label), "New House")]).unwrap();
    let comments = raw_flac(&flac).1;
    assert!(
        comments.contains(&"LABEL=New House".to_string()),
        "{comments:?}"
    );
    assert!(
        !comments.iter().any(|c| c.starts_with("PUBLISHER=")),
        "{comments:?}"
    );
    assert!(comments.contains(&"TITLE=Kept".to_string()), "{comments:?}");

    // GRP1 is read first, so a grouping write to TIT1 takes it away.
    let mp3 = mp3_file(&dir, "track.mp3");
    {
        let mut source = crate::tag_source::open(&mp3).unwrap();
        let mut mpeg = MpegFile::read_from(&mut source, parse_opts()).unwrap();
        let mut tag = mpeg.id3v2().cloned().unwrap_or_default();
        tag.insert(Frame::Text(lofty::id3::v2::TextInformationFrame::new(
            lofty::id3::v2::FrameId::Valid(Cow::Borrowed("GRP1")),
            lofty::TextEncoding::UTF8,
            String::from("Old group"),
        )));
        mpeg.set_id3v2(tag);
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&mp3)
            .unwrap();
        mpeg.save_to(&mut file, WriteOptions::default()).unwrap();
    }
    assert_eq!(scanned(&mp3, TextTag::Grouping), "Old group");

    commit(&mp3, &[set(Field::Text(TextTag::Grouping), "New group")]).unwrap();
    let frames = plain_frames(&mp3).1;
    assert!(frames.iter().any(|f| f.id() == "TIT1"), "{frames:?}");
    assert!(!frames.iter().any(|f| f.id() == "GRP1"), "{frames:?}");
    assert_eq!(scanned(&mp3, TextTag::Grouping), "New group");
}

#[test]
fn an_arranger_write_keeps_the_other_roles_in_tipl() {
    use crate::text_tags::TextTag;
    use lofty::TextEncoding;
    use lofty::id3::v2::{FrameId, KeyValueFrame};

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "tipl");
    let mp3 = mp3_file(&dir, "track.mp3");
    {
        let mut source = crate::tag_source::open(&mp3).unwrap();
        let mut mpeg = MpegFile::read_from(&mut source, parse_opts()).unwrap();
        let mut tag = mpeg.id3v2().cloned().unwrap_or_default();
        tag.insert(Frame::KeyValue(KeyValueFrame::new(
            FrameId::Valid(Cow::Borrowed("TIPL")),
            TextEncoding::UTF8,
            vec![
                (Cow::Borrowed("producer"), Cow::Borrowed("Pat Producer")),
                (Cow::Borrowed("arranger"), Cow::Borrowed("Old Arranger")),
            ],
        )));
        mpeg.set_id3v2(tag);
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&mp3)
            .unwrap();
        mpeg.save_to(&mut file, WriteOptions::default()).unwrap();
    }
    assert_eq!(scanned(&mp3, TextTag::Arranger), "Old Arranger");

    commit(&mp3, &[set(Field::Text(TextTag::Arranger), "New Arranger")]).unwrap();
    assert_eq!(scanned(&mp3, TextTag::Arranger), "New Arranger");

    let tag = parse_mpeg(&mp3).unwrap().id3v2().cloned().unwrap();
    let roles: Vec<(String, String)> = (&tag)
        .into_iter()
        .filter_map(|frame| match frame {
            Frame::KeyValue(list) => Some(list.key_value_pairs.clone()),
            _ => None,
        })
        .flatten()
        .map(|(role, name)| (role.into_owned(), name.into_owned()))
        .collect();
    assert!(
        roles.contains(&("producer".into(), "Pat Producer".into())),
        "{roles:?}"
    );
    assert!(
        !roles.iter().any(|(_, name)| name == "Old Arranger"),
        "{roles:?}"
    );
}

#[test]
fn a_tag_the_library_does_not_show_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "text-refused");
    let flac = flac_file(&dir, "track.flac");

    let err = commit(
        &flac,
        &[set(Field::Text(crate::text_tags::TextTag::Asin), "B000")],
    )
    .unwrap_err();
    assert_eq!(
        err.refusal(),
        Some(&Refusal::TextTag(crate::text_tags::TextTag::Asin))
    );
}

const TWO_NAMES: &str = "Ida Berg; Ola Lund";

/// Composer, a list held at a plain key, the arranger's own home in each format, and a work
/// title, which is no list.
fn names_changes() -> Vec<Change> {
    use crate::text_tags::TextTag;

    vec![
        set(Field::Composer, TWO_NAMES),
        set(Field::Text(TextTag::Conductor), TWO_NAMES),
        set(Field::Text(TextTag::Label), TWO_NAMES),
        set(Field::Text(TextTag::Arranger), TWO_NAMES),
        set(Field::Text(TextTag::Work), "Suite; Part 2"),
    ]
}

fn composer_scanned(path: &Path) -> String {
    if path.extension().is_some_and(|ext| ext == "m4a") {
        let ilst = parse_mp4(path).unwrap().ilst().cloned().unwrap();
        let lists = mp4_lists(&ilst);
        let mut generic: Tag = ilst.into();
        restore_lists(&mut generic, &lists);
        return crate::text_tags::join(generic.get_strings(ItemKey::Composer));
    }

    crate::scanner::read_one(path).unwrap().composer
}

#[test]
fn a_list_of_names_reads_back_joined_in_every_format() {
    use crate::text_tags::TextTag;

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "name-lists");

    for (format, path) in each_format(&dir) {
        commit(&path, &names_changes()).unwrap_or_else(|e| panic!("{format}: {e:?}"));

        assert_eq!(composer_scanned(&path), TWO_NAMES, "{format} composer");
        for tag in [TextTag::Conductor, TextTag::Label, TextTag::Arranger] {
            assert_eq!(scanned(&path, tag), TWO_NAMES, "{format} {tag:?}");
        }
        assert_eq!(scanned(&path, TextTag::Work), "Suite; Part 2", "{format}");

        let rows = read(&path).unwrap();
        assert_eq!(
            value_of(&rows, &Field::Composer).as_deref(),
            Some(TWO_NAMES),
            "{format}: the editor shows one composer row"
        );
    }
}

const THREE_NAMES: &str = "Bladee; Ecco2k; Thaiboy Digital";
const THREE_SORTS: &str = "Bladee; Ecco 2 K; Digital, Thaiboy";

const ARTIST_FIELDS: [(Field, ItemKey); 4] = [
    (Field::Artist, ItemKey::TrackArtist),
    (Field::AlbumArtist, ItemKey::AlbumArtist),
    (Field::ArtistSort, ItemKey::TrackArtistSortOrder),
    (Field::AlbumArtistSort, ItemKey::AlbumArtistSortOrder),
];

/// What the file holds under `key`, one entry a value.
fn values_in(path: &Path, key: ItemKey) -> Vec<String> {
    let generic: Tag = match file_type(path).unwrap() {
        FileType::Mpeg => parse_mpeg(path).unwrap().id3v2().cloned().unwrap().into(),

        FileType::Mp4 => {
            let ilst = parse_mp4(path).unwrap().ilst().cloned().unwrap();
            let lists = mp4_lists(&ilst);
            let mut generic: Tag = ilst.into();
            restore_lists(&mut generic, &lists);
            generic
        }

        kind @ (FileType::WavPack | FileType::Ape | FileType::Mpc) => {
            parse_ape(path, kind).unwrap().into()
        }

        kind => super::vorbis::vorbis_comments(path, kind).unwrap().into(),
    };

    generic.get_strings(key).map(str::to_string).collect()
}

#[test]
fn several_artists_write_a_value_each_in_every_format() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "artist-lists");
    let text = |field: &Field| match field {
        Field::Artist | Field::AlbumArtist => THREE_NAMES,
        _ => THREE_SORTS,
    };
    let changes: Vec<Change> = ARTIST_FIELDS
        .iter()
        .map(|(field, _)| set(field.clone(), text(field)))
        .collect();

    for (format, path) in each_format(&dir) {
        commit(&path, &changes).unwrap_or_else(|e| panic!("{format}: {e:?}"));
        // An edit elsewhere leaves them be.
        commit(&path, &[set(Field::Title, "New")]).unwrap();

        let rows = read(&path).unwrap();
        for (field, key) in &ARTIST_FIELDS {
            let expected: Vec<&str> = text(field).split("; ").collect();
            assert_eq!(values_in(&path, *key), expected, "{format} {field:?}");

            let shown: Vec<&str> = rows
                .iter()
                .filter(|(f, _)| f == field)
                .map(|(_, value)| value.as_str())
                .collect();
            assert_eq!(shown, [text(field)], "{format}: one row in the editor");
        }

        // Fewer names leave none of the old ones behind.
        commit(&path, &[set(Field::Artist, "Ecco2k")]).unwrap();
        assert_eq!(
            values_in(&path, ItemKey::TrackArtist),
            ["Ecco2k"],
            "{format}"
        );
        commit(&path, &[clear(Field::AlbumArtist)]).unwrap();
        assert!(
            values_in(&path, ItemKey::AlbumArtist).is_empty(),
            "{format}"
        );
    }
}

#[test]
fn a_scan_joins_every_artist_and_leaves_a_lone_one_as_written() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "artist-scan");

    // The scanner's probe passes over the bare MP4 fixture.
    for (format, path) in each_format(&dir) {
        if format == "m4a" {
            continue;
        }

        commit(
            &path,
            &[
                set(Field::Artist, THREE_NAMES),
                set(Field::ArtistSort, THREE_SORTS),
            ],
        )
        .unwrap();
        let row = crate::scanner::read_one(&path).unwrap();
        assert_eq!(row.artist, THREE_NAMES, "{format}");
        assert_eq!(row.artist_sort, THREE_SORTS, "{format}");
        assert_eq!(row.album_artist, THREE_NAMES, "{format}: no tag of its own");

        for lone in ["Earth, Wind & Fire", "AC/DC feat. A;B"] {
            let path = flac_with(
                &dir,
                "lone.flac",
                b"rox",
                &[format!("ARTIST={lone}").as_bytes()],
            );
            assert_eq!(crate::scanner::read_one(&path).unwrap().artist, lone);
        }
    }
}

#[test]
fn a_second_title_or_album_outlives_an_edit_elsewhere() {
    use lofty::TextEncoding;
    use lofty::id3::v2::{FrameId, TextInformationFrame};

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "second-values");
    let fields = [
        (Field::Title, "TITLE", ItemKey::TrackTitle),
        (Field::TitleSort, "TITLESORT", ItemKey::TrackTitleSortOrder),
        (Field::Album, "ALBUM", ItemKey::AlbumTitle),
        (Field::AlbumSort, "ALBUMSORT", ItemKey::AlbumTitleSortOrder),
        (Field::Comment, "COMMENT", ItemKey::Comment),
    ];

    let comments: Vec<String> = fields
        .iter()
        .flat_map(|(_, name, _)| [format!("{name}=One"), format!("{name}=Two")])
        .collect();
    let raw: Vec<&[u8]> = comments.iter().map(|line| line.as_bytes()).collect();
    let flac = flac_with(&dir, "two.flac", b"rox", &raw);

    let mp3 = mp3_file(&dir, "two.mp3");
    let mut tag = lofty::id3::v2::Id3v2Tag::new();
    for id in ["TIT2", "TSOT", "TALB", "TSOA"] {
        tag.insert(Frame::Text(TextInformationFrame::new(
            FrameId::new(id).unwrap(),
            TextEncoding::UTF8,
            "One\0Two",
        )));
    }
    tag.save_to_path(&mp3, WriteOptions::default()).unwrap();

    for (path, count) in [(flac, 5), (mp3, 4)] {
        commit(
            &path,
            &[set(Field::Year, "2001"), set(Field::Artist, "Ann; Bo")],
        )
        .unwrap();
        for (field, _, key) in &fields[..count] {
            assert_eq!(values_in(&path, *key), ["One", "Two"], "{path:?} {field:?}");
        }
    }
}

#[test]
fn an_id3v23_file_takes_and_gives_every_artist() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "id3v23-artists");
    let mp3 = mp3_file(&dir, "track.mp3");
    commit(&mp3, &[set(Field::Artist, THREE_NAMES)]).unwrap();
    {
        let mut source = crate::tag_source::open(&mp3).unwrap();
        let mpeg = MpegFile::read_from(&mut source, parse_opts()).unwrap();
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&mp3)
            .unwrap();
        mpeg.save_to(&mut file, WriteOptions::default().use_id3v23(true))
            .unwrap();
    }
    assert_eq!(plain_frames(&mp3).0, 3);
    assert_eq!(crate::scanner::read_one(&mp3).unwrap().artist, THREE_NAMES);

    commit(&mp3, &[set(Field::Artist, "Bladee; Ecco2k")]).unwrap();
    assert_eq!(values_in(&mp3, ItemKey::TrackArtist), ["Bladee", "Ecco2k"]);
}

#[test]
fn vorbis_comments_take_one_comment_per_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "vorbis-names");

    let flac = flac_file(&dir, "track.flac");
    commit(&flac, &names_changes()).unwrap();
    let opus = opus_file(&dir, "track.opus");
    commit(&opus, &names_changes()).unwrap();

    for (format, comments) in [("flac", raw_flac(&flac).1), ("opus", raw_comments(&opus).1)] {
        for key in ["COMPOSER", "CONDUCTOR", "LABEL", "ARRANGER"] {
            let values: Vec<&str> = comments
                .iter()
                .filter_map(|c| c.strip_prefix(key)?.strip_prefix('='))
                .collect();
            assert_eq!(values, ["Ida Berg", "Ola Lund"], "{format} {key}");
        }

        assert!(
            comments.contains(&"WORK=Suite; Part 2".to_string()),
            "{format}: {comments:?}"
        );
    }
}

#[test]
fn id3_takes_a_nul_separated_frame_and_a_role_pair_per_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "id3-names");
    let mp3 = mp3_file(&dir, "track.mp3");
    commit(&mp3, &names_changes()).unwrap();

    let tag = parse_mpeg(&mp3).unwrap().id3v2().cloned().unwrap();
    let text = |id: &str| -> Vec<String> {
        (&tag)
            .into_iter()
            .filter_map(|frame| match frame {
                Frame::Text(text) if text.id().as_str() == id => Some(text.value.to_string()),
                _ => None,
            })
            .collect()
    };
    for id in ["TCOM", "TPE3", "TPUB"] {
        assert_eq!(
            text(id),
            ["Ida Berg\0Ola Lund"],
            "{id}: one frame, a value per name"
        );
    }

    let arrangers: Vec<String> = (&tag)
        .into_iter()
        .filter_map(|frame| match frame {
            Frame::KeyValue(list) => Some(list.key_value_pairs.clone()),
            _ => None,
        })
        .flatten()
        .filter(|(role, _)| role == "arranger")
        .map(|(_, name)| name.into_owned())
        .collect();
    assert_eq!(arrangers, ["Ida Berg", "Ola Lund"]);

    let work = (&tag).into_iter().find_map(|frame| match frame {
        Frame::UserText(text) if text.description == "WORK" => Some(text.content.to_string()),
        _ => None,
    });
    assert_eq!(work.as_deref(), Some("Suite; Part 2"));
}

#[test]
fn an_id3v23_file_comes_back_as_id3v24_with_the_list_in_one_frame() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "id3v23-names");
    let mp3 = mp3_file(&dir, "track.mp3");
    {
        let mut source = crate::tag_source::open(&mp3).unwrap();
        let mut mpeg = MpegFile::read_from(&mut source, parse_opts()).unwrap();
        let mut tag = mpeg.id3v2().cloned().unwrap_or_default();
        tag.set_title("Old".into());
        mpeg.set_id3v2(tag);
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&mp3)
            .unwrap();
        mpeg.save_to(&mut file, WriteOptions::default().use_id3v23(true))
            .unwrap();
    }
    assert_eq!(plain_frames(&mp3).0, 3);

    commit(
        &mp3,
        &[set(
            Field::Text(crate::text_tags::TextTag::Conductor),
            TWO_NAMES,
        )],
    )
    .unwrap();

    let (version, frames) = plain_frames(&mp3);
    assert_eq!(version, 4);
    let conductor = frames.iter().find(|f| f.id() == "TPE3").unwrap();
    assert!(
        conductor.body.ends_with(b"Ida Berg\0Ola Lund"),
        "{:?}",
        conductor.body
    );
}

#[test]
fn m4a_takes_one_atom_with_a_data_child_per_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "m4a-names");
    let path = m4a_file(&dir, "track.m4a");
    commit(&path, &names_changes()).unwrap();

    let composer = ilst_children_named(&path, b"\xa9wrt");
    assert_eq!(composer.len(), 1);
    assert_eq!(data_children(&composer[0]), 2);

    // The freeform homes, found by the name inside each `----` atom.
    let freeform = |name: &[u8]| -> Vec<Vec<u8>> {
        ilst_children_named(&path, b"----")
            .into_iter()
            .filter(|raw| raw.windows(name.len()).any(|w| w == name))
            .collect()
    };
    for name in [&b"CONDUCTOR"[..], b"LABEL", b"Arranger"] {
        let atoms = freeform(name);
        assert_eq!(atoms.len(), 1, "{}", String::from_utf8_lossy(name));
        assert_eq!(
            data_children(&atoms[0]),
            2,
            "{}",
            String::from_utf8_lossy(name)
        );
    }

    let work = ilst_children_named(&path, b"\xa9wrk");
    assert_eq!(work.len(), 1);
    assert_eq!(data_children(&work[0]), 1, "a work title is no list");
}

#[test]
fn one_name_writes_one_value() {
    use crate::text_tags::TextTag;

    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "one-name");
    let changes = [
        set(Field::Composer, "Ida Berg"),
        set(Field::Text(TextTag::Conductor), "Ida Berg"),
    ];

    let flac = flac_file(&dir, "track.flac");
    commit(&flac, &changes).unwrap();
    let comments = raw_flac(&flac).1;
    for key in ["COMPOSER", "CONDUCTOR"] {
        let values: Vec<&String> = comments
            .iter()
            .filter(|c| c.starts_with(&format!("{key}=")))
            .collect();
        assert_eq!(values, [&format!("{key}=Ida Berg")]);
    }

    let mp3 = mp3_file(&dir, "track.mp3");
    commit(&mp3, &changes).unwrap();
    let frames = plain_frames(&mp3).1;
    for id in ["TCOM", "TPE3"] {
        let frame = frames.iter().find(|f| f.id() == id).unwrap();
        assert!(!frame.body[1..].contains(&0), "{id}: {:?}", frame.body);
    }

    let m4a = m4a_file(&dir, "track.m4a");
    commit(&m4a, &changes).unwrap();
    assert_eq!(data_children(&ilst_children_named(&m4a, b"\xa9wrt")[0]), 1);
}

#[test]
fn several_values_a_commit_leaves_alone_stay_as_they_are() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "kept-names");

    let flac = flac_with(
        &dir,
        "track.flac",
        b"rox",
        &[b"TITLE=Old", b"CONDUCTOR=Ida Berg", b"CONDUCTOR=Ola Lund"],
    );
    commit(&flac, &[set(Field::Title, "New")]).unwrap();
    let comments = raw_flac(&flac).1;
    assert!(
        comments.contains(&"CONDUCTOR=Ida Berg".to_string()),
        "{comments:?}"
    );
    assert!(
        comments.contains(&"CONDUCTOR=Ola Lund".to_string()),
        "{comments:?}"
    );

    let mp3 = mp3_file(&dir, "track.mp3");
    commit(&mp3, &[set(Field::Composer, TWO_NAMES)]).unwrap();
    let before = plain_frames(&mp3).1;
    let tcom = |frames: &[PlainFrame]| {
        frames
            .iter()
            .find(|f| f.id() == "TCOM")
            .unwrap()
            .body
            .clone()
    };
    commit(&mp3, &[set(Field::Title, "New")]).unwrap();
    assert_eq!(tcom(&plain_frames(&mp3).1), tcom(&before));

    let composer = m4a_atom(
        b"\xa9wrt",
        &[ilst_data(1, b"Ida Berg"), ilst_data(1, b"Ola Lund")].concat(),
    );
    let m4a = m4a_with(
        &dir,
        "track.m4a",
        &[
            m4a_atom(b"\xa9nam", &ilst_data(1, b"Old")),
            composer.clone(),
        ],
    );
    assert_eq!(
        value_of(&read(&m4a).unwrap(), &Field::Composer).as_deref(),
        Some(TWO_NAMES)
    );
    commit(&m4a, &[set(Field::Title, "New")]).unwrap();
    assert_eq!(ilst_children_named(&m4a, b"\xa9wrt"), [composer]);
}

#[test]
fn mp4_lists_keep_every_name_of_a_list_atom_and_nothing_else() {
    use lofty::mp4::AtomIdent;

    let mut ilst = Ilst::new();
    for (fourcc, value) in [
        (*b"\xa9wrt", "Ida Berg"),
        (*b"\xa9wrt", "Ola Lund"),
        (*b"\xa9nam", "One"),
        (*b"\xa9nam", "Two"),
    ] {
        ilst.insert(Atom::new(
            AtomIdent::Fourcc(fourcc),
            AtomData::UTF8(value.into()),
        ));
    }

    let lists = mp4_lists(&ilst);
    assert_eq!(
        lists,
        [(
            ItemKey::Composer,
            vec!["Ida Berg".to_string(), "Ola Lund".to_string()]
        )],
        "a title is no list"
    );

    let mut generic: Tag = ilst.into();
    restore_lists(&mut generic, &lists);
    assert_eq!(
        generic.get_strings(ItemKey::Composer).collect::<Vec<_>>(),
        ["Ida Berg", "Ola Lund"]
    );
}

/// Audio cut mid-frame, whose leftover bytes hold a pair that reads as an AAC sync.
fn cut_mp3_file(dir: &Path, name: &str) -> PathBuf {
    let path = mp3_file(dir, name);
    commit(&path, &[set(Field::Artist, "Nujabes")]).unwrap();

    let mut bytes = fs::read(&path).unwrap();
    let tag = bytes.len() - mpeg_audio().len();
    let mut leftover = vec![0x55; 400];
    leftover[120..124].copy_from_slice(&[0xFF, 0xF9, 0xCE, 0x26]);
    bytes.splice(tag..tag, leftover);
    fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn an_mp3_cut_mid_frame_reads_and_takes_a_cover() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "cut-mp3");
    let path = cut_mp3_file(&dir, "cut.mp3");

    let guess = Probe::open(&path).unwrap().guess_file_type().unwrap();
    assert_eq!(guess.file_type(), Some(FileType::Aac));
    assert_eq!(file_type(&path).ok(), Some(FileType::Mpeg));

    let row = crate::scanner::read_tags(&path).expect("the tags read");
    assert_eq!(row.artist, "Nujabes");
    assert!(picture_kinds(&path).contains(&PicKind::Front));

    let front = jpeg(0x11);
    commit_with(
        &path,
        &[set(Field::Title, "Brooklyn Ole")],
        &[set_pic(PicKind::Front, front.clone())],
    )
    .unwrap();
    assert_eq!(read_pictures(&path).unwrap()[0].1, front);
    assert!(fs::read(&path).unwrap().ends_with(&mpeg_audio()));

    let row = crate::scanner::read_tags(&path).expect("the tags read after a write");
    assert_eq!((&*row.artist, &*row.title), ("Nujabes", "Brooklyn Ole"));
}

#[test]
fn an_aac_stream_named_mp3_stays_aac() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "aac-named-mp3");
    let path = dir.join("really-aac.mp3");

    // Three ADTS frames of 64 bytes each.
    let mut frame = vec![0xFF, 0xF1, 0x50, 0x80, 0x08, 0x1F, 0xFC];
    frame.resize(64, 0);
    fs::write(&path, frame.repeat(3)).unwrap();

    assert!(file_type(&path).is_err());
    assert_eq!(
        crate::tag_source::settled(&path, FileType::Aac),
        FileType::Aac
    );
}

#[test]
fn a_cover_leaves_the_frames_of_a_cut_mp3_as_stored() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "cut-mp3-frames");
    let path = dir.join("cut.mp3");

    // An ID3v2.3 tag with a terminated Latin-1 track number, which lofty would write its own way.
    let mut frames = b"TRCK\0\0\0\x06\0\0\x002/17\0".to_vec();
    frames.resize(64, 0);
    let mut bytes = b"ID3\x03\0\0".to_vec();
    bytes.extend(crate::art::synchsafe_encode(frames.len() as u32));
    bytes.extend(frames);
    bytes.extend([0x55; 40]);
    bytes.extend(mpeg_audio());
    fs::write(&path, bytes).unwrap();

    let front = jpeg(0x11);
    commit_with(&path, &[], &[set_pic(PicKind::Front, front.clone())]).unwrap();

    assert_eq!(read_pictures(&path).unwrap()[0].1, front);
    let written = fs::read(&path).unwrap();
    assert!(written.windows(6).any(|body| body == b"\x002/17\0"));
    assert!(written.ends_with(&mpeg_audio()));
}

#[test]
fn a_slash_in_an_old_mp3_tag_is_part_of_the_name() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "id3v23-slash");
    let mp3 = mp3_file(&dir, "track.mp3");
    commit(&mp3, &[set(Field::Artist, "AC/DC")]).unwrap();
    {
        let mut source = crate::tag_source::open(&mp3).unwrap();
        let mpeg = MpegFile::read_from(&mut source, parse_opts()).unwrap();
        let mut file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&mp3)
            .unwrap();
        mpeg.save_to(&mut file, WriteOptions::default().use_id3v23(true))
            .unwrap();
    }
    assert_eq!(plain_frames(&mp3).0, 3);
    assert_eq!(crate::scanner::read_one(&mp3).unwrap().artist, "AC/DC");

    commit(&mp3, &[set(Field::Title, "Thunderstruck")]).unwrap();
    assert_eq!(values_in(&mp3, ItemKey::TrackArtist), ["AC/DC"]);
}

/// Picard's pair: one value that credits everyone, and the names on their own.
fn picard_files(dir: &Path) -> Vec<(&'static str, PathBuf)> {
    let artist = "Lord Huron feat. Allison Ponthier";
    let mut files = Vec::new();

    for (format, path) in each_format(dir) {
        let row = match format {
            "wv" | "ape" | "mpc" => "Artists",
            _ => "ARTISTS",
        };
        commit(
            &path,
            &[
                set(Field::Artist, artist),
                set(Field::AlbumArtist, "Lord Huron"),
                set(Field::Unknown(row.into()), "Lord Huron; Allison Ponthier"),
            ],
        )
        .unwrap_or_else(|e| panic!("{format}: {e:?}"));
        files.push((format, path));
    }

    // A comment per name, as Picard writes them.
    files.push((
        "flac, one each",
        flac_with(
            dir,
            "picard.flac",
            b"rox",
            &[
                format!("ARTIST={artist}").as_bytes(),
                b"ALBUMARTIST=Lord Huron",
                b"ARTISTS=Lord Huron",
                b"ARTISTS=Allison Ponthier",
            ],
        ),
    ));
    files
}

#[test]
fn a_list_of_credited_artists_is_read_and_goes_when_the_artist_is_saved() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = scratch(&tmp, "credits");
    let shown = |path: &Path, field: Field| {
        let rows = read(path).unwrap();
        rows.into_iter().find(|(f, _)| *f == field).map(|(_, v)| v)
    };

    for (format, path) in picard_files(&dir) {
        let both = Some("Lord Huron; Allison Ponthier".to_string());
        assert_eq!(shown(&path, Field::Artist), both, "{format}");
        assert_eq!(
            shown(&path, Field::AlbumArtist).as_deref(),
            Some("Lord Huron"),
            "{format}"
        );
        if !path.ends_with("track.m4a") {
            let row = crate::scanner::read_one(&path).unwrap();
            assert_eq!(Some(row.artist), both, "{format}");
        }

        // An edit elsewhere keeps the list.
        commit(&path, &[set(Field::Title, "I Lied")]).unwrap();
        assert_eq!(shown(&path, Field::Artist), both, "{format}");

        // A save that credits the same two as one name is what the file reads as after.
        let one = "Allison Ponthier with Lord Huron";
        commit(&path, &[set(Field::Artist, one)]).unwrap();
        assert_eq!(
            shown(&path, Field::Artist).as_deref(),
            Some(one),
            "{format}"
        );
        assert!(
            values_in(&path, ItemKey::TrackArtists).is_empty(),
            "{format}"
        );
    }
}
