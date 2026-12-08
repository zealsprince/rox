use super::*;
use crate::cue::detect;
use encoding_rs::{SHIFT_JIS, WINDOWS_1252};

fn set(field: Field, value: &str) -> Change {
    Change {
        field,
        value: Some(value.to_string()),
    }
}

fn clear(field: Field) -> Change {
    Change { field, value: None }
}

#[derive(Clone, Copy)]
enum Enc {
    Utf8,
    Utf8Bom,
    Cp1252,
    ShiftJis,
}

/// A sheet over `album.wav`, the image a scan would pair it with.
struct Sheet {
    _tmp: tempfile::TempDir,
    image: PathBuf,
    cue: PathBuf,
}

fn encode_text(text: &str, enc: Enc) -> Vec<u8> {
    match enc {
        Enc::Utf8 => text.as_bytes().to_vec(),
        Enc::Utf8Bom => [UTF8_BOM, text.as_bytes()].concat(),
        Enc::Cp1252 => {
            let (bytes, _, bad) = WINDOWS_1252.encode(text);
            assert!(!bad, "fixture fits Windows-1252");
            bytes.into_owned()
        }
        Enc::ShiftJis => {
            let (bytes, _, bad) = SHIFT_JIS.encode(text);
            assert!(!bad, "fixture fits Shift-JIS");
            bytes.into_owned()
        }
    }
}

fn sheet(lines: &[&str], crlf: bool, enc: Enc) -> Sheet {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("rox-cue");
    fs::create_dir_all(&dir).unwrap();

    let image = dir.join("album.wav");
    fs::write(&image, b"not really audio").unwrap();

    let ending = if crlf { "\r\n" } else { "\n" };
    let mut text = lines.join(ending);
    text.push_str(ending);
    let cue = dir.join("album.cue");
    fs::write(&cue, encode_text(&text, enc)).unwrap();

    Sheet {
        _tmp: tmp,
        image,
        cue,
    }
}

const BASIC: &[&str] = &[
    "REM GENRE Rock",
    "REM DATE 1997",
    "REM COMMENT \"ExactAudioCopy v1.3\"",
    "PERFORMER \"The Band\"",
    "TITLE \"The Album\"",
    "FILE \"album.wav\" WAVE",
    "  TRACK 01 AUDIO",
    "    TITLE \"First\"",
    "    INDEX 01 00:00:00",
    "  TRACK 02 AUDIO",
    "    TITLE \"Second\"   ",
    "    PERFORMER \"Guest\"",
    "    INDEX 01 03:00:00",
    "  TRACK 03 AUDIO",
    "    INDEX 01 06:00:00",
];

fn edit<'a>(sheet: &'a Sheet, number: u16, changes: &'a [Change]) -> CueEdit<'a> {
    CueEdit {
        image: &sheet.image,
        number,
        changes,
    }
}

fn save(edits: &[CueEdit]) -> Result<CueSaved, WriteError> {
    commit_cue_linked(edits, false).remove(0)
}

fn reasons(err: &WriteError) -> Vec<CueRefusal> {
    match err.refusal() {
        Some(Refusal::Cue(list)) => list.clone(),
        other => panic!("not a cue refusal: {other:?} ({err})"),
    }
}

fn why(field: Option<Field>, why: CueWhy) -> CueRefusal {
    CueRefusal { field, why }
}

fn track(sheet: &Sheet, number: u16) -> cue::CueTrack {
    let parsed = cue::parse(&fs::read(&sheet.cue).unwrap()).unwrap();
    parsed.files[0]
        .tracks
        .iter()
        .find(|t| t.number == number)
        .unwrap()
        .clone()
}

/// The lines of `after` that aren't in `before` at the same place, and the reverse.
fn changed_lines(before: &[u8], after: &[u8]) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let split = |b: &[u8]| -> Vec<Vec<u8>> {
        split_lines(b)
            .iter()
            .map(|l| [l.text, l.end].concat())
            .collect()
    };
    let (was, now) = (split(before), split(after));
    let gone = was.iter().filter(|l| !now.contains(l)).cloned().collect();
    let new = now.iter().filter(|l| !was.contains(l)).cloned().collect();
    (gone, new)
}

// ── Encoding detection ──

#[test]
fn western_sheets_stay_windows_1252() {
    let lines = [
        "TITLE \"Café de Flore, l’été\"",
        "PERFORMER \"Björk Guðmundsdóttir\"",
        "TITLE \"Über die Brücke – Größe\"",
        "TITLE \"Mañana, señor\"",
        "TITLE \"Józef Wybicki – Mazurek\"",
        "TITLE \"Ærøskøbing og Åsa\"",
        "TITLE \"Ève à Évian\"",
        "TITLE \"«Œuvre» … 50 €\"",
    ];
    for line in lines {
        let bytes = encode_text(&format!("{line}\n"), Enc::Cp1252);
        assert_eq!(detect(&bytes), SheetEncoding::Cp1252, "{line}");
        assert_eq!(cue::decode_as(&bytes, detect(&bytes)), format!("{line}\n"));
    }

    // "év" decodes strictly as one Shift-JIS character, and still isn't evidence.
    let bytes = encode_text("TITLE \"Rêve évident\"\n", Enc::Cp1252);
    assert!(
        SHIFT_JIS
            .decode_without_bom_handling_and_without_replacement(&bytes)
            .is_some()
    );
    assert_eq!(detect(&bytes), SheetEncoding::Cp1252);
}

#[test]
fn japanese_sheets_read_as_shift_jis() {
    let lines = [
        "TITLE \"さくらんぼ\"",
        "TITLE \"東京事変「群青日和」\"",
        "PERFORMER \"椎名林檎、東京事変\"",
        "TITLE \"Perfume - ポリリズム\"",
        "TITLE \"Love Song (アコースティック ver.)\"",
    ];
    for line in lines {
        let bytes = encode_text(&format!("{line}\n"), Enc::ShiftJis);
        assert_eq!(detect(&bytes), SheetEncoding::ShiftJis, "{line}");
        assert_eq!(
            cue::decode_as(&bytes, SheetEncoding::ShiftJis),
            format!("{line}\n")
        );
    }
}

#[test]
fn halfwidth_katakana_alone_is_read_as_windows_1252() {
    let bytes = encode_text("TITLE \"ｶﾀｶﾅ\"\n", Enc::ShiftJis);
    assert_eq!(bytes[7..11], [0xB6, 0xC0, 0xB6, 0xC5]);

    assert_eq!(detect(&bytes), SheetEncoding::Cp1252);
    assert_eq!(cue::decode_as(&bytes, detect(&bytes)), "TITLE \"¶À¶Å\"\n");
}

#[test]
fn ascii_utf8_and_utf16_are_told_apart() {
    assert_eq!(detect(b"TITLE \"A\"\n"), SheetEncoding::Ascii);
    assert_eq!(
        detect(&encode_text("TITLE \"A\"\n", Enc::Utf8Bom)),
        SheetEncoding::Utf8 { bom: true }
    );
    assert_eq!(
        detect("TITLE \"Café\"\n".as_bytes()),
        SheetEncoding::Utf8 { bom: false }
    );
    assert_eq!(detect(&[0xFF, 0xFE, b'T', 0]), SheetEncoding::Utf16);
}

#[test]
fn songwriter_falls_back_to_the_sheet_like_performer() {
    let text = "SONGWRITER \"Writer\"\nFILE \"a.wav\" WAVE\n  TRACK 01 AUDIO\n    INDEX 01 \
                00:00:00\n  TRACK 02 AUDIO\n    SONGWRITER \"Other\"\n    INDEX 01 01:00:00\n";
    let sheet = cue::parse(text.as_bytes()).unwrap();

    assert_eq!(sheet.songwriter, "Writer");
    assert_eq!(sheet.files[0].tracks[0].songwriter, "Writer");
    assert_eq!(sheet.files[0].tracks[1].songwriter, "Other");
}

// ── Writing ──

#[test]
fn a_track_title_edit_changes_only_its_line_in_every_encoding() {
    let cases = [
        (Enc::Utf8, "Zweite Straße"),
        (Enc::Utf8Bom, "Zweite Straße"),
        (Enc::Cp1252, "Second Take"),
        (Enc::ShiftJis, "二番目のうた"),
    ];
    for (enc, title) in cases {
        for crlf in [false, true] {
            // A Japanese line elsewhere keeps the Shift-JIS sheet's evidence.
            let mut lines = BASIC.to_vec();
            let header = match enc {
                Enc::ShiftJis => "REM COMMENT \"テスト\"",
                _ => "REM COMMENT \"Été\"",
            };
            lines[2] = header;
            let s = sheet(&lines, crlf, enc);
            let before = fs::read(&s.cue).unwrap();

            save(&[edit(&s, 2, &[set(Field::Title, title)])]).unwrap();

            let after = fs::read(&s.cue).unwrap();
            let (gone, new) = changed_lines(&before, &after);
            let ending = if crlf { "\r\n" } else { "\n" };
            let want = encode_text(&format!("    TITLE \"{title}\"   {ending}"), enc);
            let want = want.strip_prefix(UTF8_BOM).unwrap_or(&want).to_vec();
            assert_eq!(gone.len(), 1);
            assert_eq!(
                new,
                vec![want],
                "only the title line changed, its spaces kept"
            );
            assert_eq!(before.starts_with(UTF8_BOM), after.starts_with(UTF8_BOM));
            assert_eq!(track(&s, 2).title, title);
        }
    }
}

#[test]
fn a_track_without_a_title_gets_one_after_its_track_line() {
    let s = sheet(BASIC, true, Enc::Utf8);

    save(&[edit(&s, 3, &[set(Field::Title, "Third")])]).unwrap();

    let text = String::from_utf8(fs::read(&s.cue).unwrap()).unwrap();
    assert!(text.contains("  TRACK 03 AUDIO\r\n    TITLE \"Third\"\r\n    INDEX 01 06:00:00\r\n"));
    assert_eq!(track(&s, 3).title, "Third");
}

#[test]
fn composer_goes_into_the_tracks_songwriter_line() {
    let s = sheet(BASIC, false, Enc::Utf8);

    save(&[edit(&s, 2, &[set(Field::Composer, "Someone")])]).unwrap();
    save(&[edit(
        &s,
        1,
        &[set(Field::Unknown("COMPOSER".into()), "Else")],
    )])
    .unwrap();

    let text = String::from_utf8(fs::read(&s.cue).unwrap()).unwrap();
    assert!(text.contains("    PERFORMER \"Guest\"\n    SONGWRITER \"Someone\"\n"));
    assert!(text.contains("    TITLE \"First\"\n    SONGWRITER \"Else\"\n"));
    assert_eq!(track(&s, 2).songwriter, "Someone");
}

#[test]
fn an_album_edit_on_every_track_rewrites_the_header_and_keeps_artists() {
    let s = sheet(BASIC, false, Enc::Utf8);
    let changes = [
        set(Field::Album, "New Album"),
        set(Field::AlbumArtist, "New Band"),
        set(Field::Year, "2001"),
        set(Field::Genre, "Jazz Fusion"),
    ];
    let edits: Vec<CueEdit> = (1..=3).map(|n| edit(&s, n, &changes)).collect();

    let saved = commit_cue_linked(&edits, false);

    // Tracks 1 and 3 showed the sheet's PERFORMER, so each got one of its own.
    assert_eq!(saved[0].as_ref().unwrap().pinned, 2);
    assert_eq!(saved[1].as_ref().unwrap().pinned, 0);
    let parsed = cue::parse(&fs::read(&s.cue).unwrap()).unwrap();
    assert_eq!(parsed.title, "New Album");
    assert_eq!(parsed.performer, "New Band");
    assert_eq!(parsed.year, 2001);
    assert_eq!(parsed.genre, "Jazz Fusion");
    let artists: Vec<&str> = parsed.files[0]
        .tracks
        .iter()
        .map(|t| t.performer.as_str())
        .collect();
    assert_eq!(artists, ["The Band", "Guest", "The Band"]);

    let text = String::from_utf8(fs::read(&s.cue).unwrap()).unwrap();
    assert!(text.starts_with("REM GENRE \"Jazz Fusion\"\nREM DATE 2001\nREM COMMENT"));
}

#[test]
fn clearing_the_album_artist_keeps_every_tracks_artist() {
    let s = sheet(BASIC, false, Enc::Utf8);
    let changes = [clear(Field::AlbumArtist)];
    let edits: Vec<CueEdit> = (1..=3).map(|n| edit(&s, n, &changes)).collect();

    let saved = commit_cue_linked(&edits, false);

    assert_eq!(saved[0].as_ref().unwrap().pinned, 2);
    let parsed = cue::parse(&fs::read(&s.cue).unwrap()).unwrap();
    assert_eq!(parsed.performer, "");
    assert_eq!(parsed.files[0].tracks[0].performer, "The Band");
    assert_eq!(parsed.files[0].tracks[2].performer, "The Band");
}

#[test]
fn clearing_a_tracks_own_artist_falls_back_to_the_sheet() {
    let s = sheet(BASIC, false, Enc::Utf8);

    save(&[edit(&s, 2, &[clear(Field::Artist)])]).unwrap();

    assert_eq!(track(&s, 2).performer, "The Band");
    let text = String::from_utf8(fs::read(&s.cue).unwrap()).unwrap();
    assert!(!text.contains("Guest"));
}

#[test]
fn an_ascii_sheet_takes_a_new_character_as_utf8_and_keeps_it() {
    let s = sheet(BASIC, false, Enc::Utf8);
    assert_eq!(detect(&fs::read(&s.cue).unwrap()), SheetEncoding::Ascii);

    save(&[edit(&s, 1, &[set(Field::Title, "Première")])]).unwrap();
    let bytes = fs::read(&s.cue).unwrap();
    assert_eq!(detect(&bytes), SheetEncoding::Utf8 { bom: false });
    assert_eq!(track(&s, 1).title, "Première");

    // The second edit sees a UTF-8 sheet, so any character goes.
    save(&[edit(&s, 2, &[set(Field::Title, "東京")])]).unwrap();
    assert_eq!(track(&s, 1).title, "Première");
    assert_eq!(track(&s, 2).title, "東京");
}

#[test]
fn a_guessed_encoding_takes_ascii_and_refuses_the_rest() {
    let mut lines = BASIC.to_vec();
    lines[4] = "TITLE \"L’Été\"";
    let s = sheet(&lines, true, Enc::Cp1252);
    let before = fs::read(&s.cue).unwrap();

    let err = save(&[edit(&s, 1, &[set(Field::Title, "Déjà")])]).unwrap_err();
    assert_eq!(
        reasons(&err),
        [why(Some(Field::Title), CueWhy::GuessedEncoding)]
    );
    assert_eq!(fs::read(&s.cue).unwrap(), before);

    save(&[edit(&s, 1, &[set(Field::Title, "Plain")])]).unwrap();
    let after = fs::read(&s.cue).unwrap();
    let header = encode_text("TITLE \"L’Été\"\r\n", Enc::Cp1252);
    assert!(after.windows(header.len()).any(|w| w == header));
    assert_eq!(changed_lines(&before, &after).1.len(), 1);
    assert_eq!(track(&s, 1).title, "Plain");
}

#[test]
fn shift_jis_refuses_a_character_it_has_no_bytes_for() {
    let mut lines = BASIC.to_vec();
    lines[4] = "TITLE \"アルバム\"";
    let s = sheet(&lines, false, Enc::ShiftJis);
    let before = fs::read(&s.cue).unwrap();

    let err = save(&[edit(&s, 1, &[set(Field::Title, "Ünïcode 🎵")])]).unwrap_err();

    assert_eq!(
        reasons(&err),
        [why(
            Some(Field::Title),
            CueWhy::Unencodable {
                ch: 'Ü',
                encoding: "Shift-JIS"
            }
        )]
    );
    assert_eq!(fs::read(&s.cue).unwrap(), before);
}

#[test]
fn refusals_name_each_field_and_leave_the_sheet_whole() {
    let s = sheet(BASIC, false, Enc::Utf8);
    let before = fs::read(&s.cue).unwrap();
    let changes = [
        set(Field::Title, "Say \"hi\""),
        set(Field::Comment, "note"),
        set(Field::TrackNo, "7"),
        clear(Field::Artist),
        set(Field::Album, "Only One"),
    ];

    let err = save(&[edit(&s, 1, &changes)]).unwrap_err();

    assert_eq!(
        reasons(&err),
        [
            why(Some(Field::Title), CueWhy::Quote),
            why(Some(Field::Comment), CueWhy::NoHome),
            why(Some(Field::TrackNo), CueWhy::TrackNumber),
            why(Some(Field::Artist), CueWhy::ClearInherited),
            why(Some(Field::Album), CueWhy::AlbumWide),
        ]
    );
    let err = save(&[edit(&s, 2, &[clear(Field::Title)])]).unwrap_err();
    assert_eq!(reasons(&err), [why(Some(Field::Title), CueWhy::ClearTitle)]);
    assert_eq!(fs::read(&s.cue).unwrap(), before);
}

#[test]
fn a_rating_change_needs_nothing_from_the_sheet() {
    let s = sheet(BASIC, false, Enc::Utf8);
    let before = fs::read(&s.cue).unwrap();

    save(&[edit(&s, 1, &[set(Field::Rating, "8")])]).unwrap();

    assert_eq!(fs::read(&s.cue).unwrap(), before);
}

#[test]
fn a_one_track_sheet_is_refused() {
    let s = sheet(&BASIC[..9], false, Enc::Utf8);

    let err = save(&[edit(&s, 1, &[set(Field::Title, "Solo")])]).unwrap_err();

    assert_eq!(reasons(&err), [why(None, CueWhy::SingleTrack)]);
}

#[cfg(unix)]
#[test]
fn a_hard_linked_sheet_is_refused_and_a_symlinked_one_writes_its_target() {
    let s = sheet(BASIC, false, Enc::Utf8);
    let other = s.cue.with_file_name("elsewhere.txt");
    fs::hard_link(&s.cue, &other).unwrap();

    let err = save(&[edit(&s, 1, &[set(Field::Title, "New")])]).unwrap_err();
    assert_eq!(err.refusal(), Some(&Refusal::HardLinked));
    fs::remove_file(&other).unwrap();

    let real = s.cue.with_file_name("real.txt");
    fs::rename(&s.cue, &real).unwrap();
    std::os::unix::fs::symlink(&real, &s.cue).unwrap();

    save(&[edit(&s, 1, &[set(Field::Title, "New")])]).unwrap();

    assert!(
        fs::symlink_metadata(&s.cue)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        String::from_utf8(fs::read(&real).unwrap())
            .unwrap()
            .contains("TITLE \"New\"")
    );
}

#[cfg(unix)]
#[test]
fn a_read_only_sheet_is_refused() {
    let s = sheet(BASIC, false, Enc::Utf8);
    let mut perms = fs::metadata(&s.cue).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&s.cue, perms).unwrap();
    let before = fs::read(&s.cue).unwrap();

    let err = save(&[edit(&s, 1, &[set(Field::Title, "New")])]).unwrap_err();

    assert_eq!(err.failure(), Some(&Failure::ReadOnly));
    assert_eq!(fs::read(&s.cue).unwrap(), before);
    assert!(!tmp_path(&s.cue).exists());
}

#[test]
fn the_cue_fields_are_what_the_library_shows() {
    let s = sheet(BASIC, false, Enc::Utf8);

    let fields = cue_fields(&s.image, 1).unwrap();

    assert!(!fields.single);
    assert_eq!(fields.title, "First");
    assert_eq!(fields.artist, "The Band");
    assert_eq!(fields.album, "The Album");
    assert_eq!(fields.year, 1997);
    assert_eq!(fields.sheet, s.cue);
}

#[test]
fn a_sheet_saved_elsewhere_after_the_plan_is_left_as_saved() {
    let s = sheet(BASIC, false, Enc::Utf8);
    let bytes = fs::read(&s.cue).unwrap();
    let changes = [set(Field::Title, "Mine")];
    let target = Target {
        image: &s.image,
        number: 1,
        changes: &changes,
        single: false,
    };
    let plan = plan(&bytes, &[&target]).unwrap();

    // Someone's text editor saves the sheet while rox is writing its clone.
    let theirs = String::from_utf8(bytes.clone())
        .unwrap()
        .replace("Second", "Theirs");
    fs::write(&s.cue, &theirs).unwrap();

    let err = write_planned(&s.cue, &bytes, &plan).unwrap_err();

    assert_eq!(reasons(&err), [why(None, CueWhy::SheetChanged)]);
    assert_eq!(fs::read_to_string(&s.cue).unwrap(), theirs);
    assert!(!tmp_path(&s.cue).exists());
}

#[cfg(unix)]
#[test]
fn a_rating_or_an_unchanged_value_never_touches_the_sheet() {
    use std::os::unix::fs::MetadataExt;

    let s = sheet(BASIC, false, Enc::Utf8);

    // Hard-linked too: with nothing to write, the link refusal never comes up.
    let other = s.cue.with_file_name("elsewhere.txt");
    fs::hard_link(&s.cue, &other).unwrap();
    let stamp = |path: &Path| {
        let meta = fs::metadata(path).unwrap();
        (
            meta.ino(),
            meta.mtime(),
            meta.mtime_nsec(),
            meta.ctime_nsec(),
        )
    };
    let (bytes, before) = (fs::read(&s.cue).unwrap(), stamp(&s.cue));

    crate::writer::commit_key(&s.image, 2, &[set(Field::Rating, "8")], &[]).unwrap();
    let same = [
        set(Field::Album, "The Album"),
        set(Field::Artist, "Guest"),
        set(Field::Year, "1997"),
    ];
    crate::writer::commit_key(&s.image, 2, &same, &[]).unwrap();

    assert_eq!(stamp(&s.cue), before);
    assert_eq!(fs::read(&s.cue).unwrap(), bytes);
    assert!(!tmp_path(&s.cue).exists());
}

#[test]
fn the_keyed_commit_writes_a_cue_track_into_its_sheet() {
    let s = sheet(BASIC, false, Enc::Utf8);

    crate::writer::commit_key(&s.image, 2, &[set(Field::Title, "Keyed")], &[]).unwrap();
    assert_eq!(track(&s, 2).title, "Keyed");

    let cover = crate::writer::PicChange {
        kind: crate::writer::PicKind::Front,
        data: Some((vec![1, 2, 3], "image/png".into())),
    };
    let err = crate::writer::commit_key(&s.image, 2, &[], &[cover]).unwrap_err();
    assert_eq!(reasons(&err), [why(None, CueWhy::Cover)]);
}

#[test]
fn an_edit_that_would_lose_the_shift_jis_evidence_is_refused_in_words() {
    // The kana in the title are the sheet's only evidence. The kanji left after a Latin title
    // would read as Windows-1252.
    let mut lines = BASIC.to_vec();
    lines[3] = "PERFORMER \"東京\"";
    lines[7] = "    TITLE \"さくら\"";
    let s = sheet(&lines, false, Enc::ShiftJis);
    let before = fs::read(&s.cue).unwrap();
    assert_eq!(detect(&before), SheetEncoding::ShiftJis);

    let err = save(&[edit(&s, 1, &[set(Field::Title, "Sakura")])]).unwrap_err();

    assert_eq!(
        reasons(&err),
        [why(
            None,
            CueWhy::EncodingWouldChange {
                encoding: "Shift-JIS"
            }
        )]
    );
    assert_eq!(fs::read(&s.cue).unwrap(), before);
}

#[test]
fn a_guessed_sheet_left_with_only_ascii_goes_through() {
    let mut lines = BASIC.to_vec();
    lines[7] = "    TITLE \"Été\"";
    let s = sheet(&lines, false, Enc::Cp1252);
    assert_eq!(detect(&fs::read(&s.cue).unwrap()), SheetEncoding::Cp1252);

    save(&[edit(&s, 1, &[set(Field::Title, "Summer")])]).unwrap();

    assert_eq!(detect(&fs::read(&s.cue).unwrap()), SheetEncoding::Ascii);
    assert_eq!(track(&s, 1).title, "Summer");
}

#[test]
fn a_cue_track_reads_as_its_sheet_lines() {
    let s = sheet(BASIC, false, Enc::Utf8);

    let fields = crate::writer::read_key(&s.image, 2).unwrap();
    let get = |field: Field| {
        fields
            .iter()
            .find(|(f, _)| *f == field)
            .map(|(_, v)| v.as_str())
    };

    assert_eq!(get(Field::Title), Some("Second"));
    assert_eq!(get(Field::Artist), Some("Guest"));
    assert_eq!(get(Field::Album), Some("The Album"));
    assert_eq!(get(Field::TrackNo), Some("2"));
}

/// A real FLAC image, tagged with `composer` when it has one, under a sheet of `lines`.
fn tagged_image(lines: &[&str], composer: Option<&str>) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let image = crate::writer::flac_file(tmp.path(), "album.flac");
    if let Some(name) = composer {
        crate::writer::commit(&image, &[set(Field::Composer, name)]).unwrap();
    }
    fs::write(tmp.path().join("album.cue"), lines.join("\n") + "\n").unwrap();
    (tmp, image)
}

fn composer_row(image: &Path, number: u16) -> Vec<String> {
    crate::writer::read_key(image, number)
        .unwrap()
        .into_iter()
        .filter(|(field, _)| *field == Field::Composer)
        .map(|(_, value)| value)
        .collect()
}

const TWO_TRACKS: &[&str] = &[
    "PERFORMER \"The Band\"",
    "TITLE \"The Album\"",
    "SONGWRITER \"Sheet Writer\"",
    "FILE \"album.flac\" WAVE",
    "  TRACK 01 AUDIO",
    "    TITLE \"First\"",
    "    SONGWRITER \"Track Writer\"",
    "    INDEX 01 00:00:00",
    "  TRACK 02 AUDIO",
    "    TITLE \"Second\"",
    "    INDEX 01 00:00:10",
];

#[test]
fn a_cue_tracks_composer_row_is_its_songwriter_over_the_images_tag() {
    let (_tmp, image) = tagged_image(TWO_TRACKS, Some("Image Composer"));

    assert_eq!(composer_row(&image, 1), ["Track Writer"]);
    assert_eq!(
        composer_row(&image, 2),
        ["Sheet Writer"],
        "the sheet's own line"
    );

    save(&[CueEdit {
        image: &image,
        number: 2,
        changes: &[set(Field::Composer, "Edited")],
    }])
    .unwrap();
    assert_eq!(composer_row(&image, 2), ["Edited"]);
    assert_eq!(composer_row(&image, 1), ["Track Writer"]);
    assert_eq!(
        crate::writer::read(&image)
            .unwrap()
            .into_iter()
            .find(|(field, _)| *field == Field::Composer)
            .map(|(_, value)| value)
            .as_deref(),
        Some("Image Composer"),
        "the image keeps its tag"
    );
}

#[test]
fn a_sheet_without_a_songwriter_shows_the_images_composer() {
    let lines: Vec<&str> = TWO_TRACKS
        .iter()
        .copied()
        .filter(|line| !line.contains("SONGWRITER"))
        .collect();
    let (_tmp, image) = tagged_image(&lines, Some("Image Composer"));

    assert_eq!(composer_row(&image, 1), ["Image Composer"]);
    assert_eq!(composer_row(&image, 2), ["Image Composer"]);

    let (_tmp, bare) = tagged_image(&lines, None);
    assert!(composer_row(&bare, 1).is_empty());
}

#[test]
fn a_one_track_sheet_shows_the_images_composer_and_the_sheets_when_it_has_none() {
    let solo = &TWO_TRACKS[..8];

    let (_tmp, tagged) = tagged_image(solo, Some("Image Composer"));
    assert_eq!(composer_row(&tagged, 1), ["Image Composer"]);

    let (_tmp, bare) = tagged_image(solo, None);
    assert_eq!(composer_row(&bare, 1), ["Track Writer"]);

    let err = save(&[CueEdit {
        image: &bare,
        number: 1,
        changes: &[set(Field::Composer, "Edited")],
    }])
    .unwrap_err();
    assert_eq!(reasons(&err), [why(None, CueWhy::SingleTrack)]);
}

#[test]
fn a_tagged_files_custom_songwriter_stays_its_own_tag() {
    let tmp = tempfile::tempdir().unwrap();
    let flac = crate::writer::flac_file(tmp.path(), "a.flac");
    crate::writer::commit(
        &flac,
        &[
            set(Field::Composer, "Delta"),
            set(Field::Custom("SONGWRITER".into()), "Custom SW"),
        ],
    )
    .unwrap();

    let fields = crate::writer::read_key(&flac, 0).unwrap();
    let composers: Vec<&str> = fields
        .iter()
        .filter(|(field, _)| *field == Field::Composer)
        .map(|(_, value)| value.as_str())
        .collect();
    assert_eq!(composers, ["Delta"]);

    let unknown = crate::writer::read_unknown(&flac).unwrap();
    assert!(
        unknown
            .iter()
            .any(|(key, value)| key.eq_ignore_ascii_case("SONGWRITER")
                && matches!(value, crate::writer::UnknownValue::Text(text) if text == "Custom SW")),
        "{unknown:?}"
    );
    assert!(
        !unknown
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case("COMPOSER"))
    );
    assert_eq!(crate::scanner::read_one(&flac).unwrap().composer, "Delta");
}

/// The metadata panel saves through `commit_key` and reads its form through `read_key`.
#[test]
fn a_composer_saved_by_key_reads_back_by_key_on_a_sheet_and_a_file() {
    let (_tmp, image) = tagged_image(TWO_TRACKS, Some("Image Composer"));

    crate::writer::commit_key(&image, 2, &[set(Field::Composer, "Keyed")], &[]).unwrap();
    assert_eq!(composer_row(&image, 2), ["Keyed"]);
    assert_eq!(composer_row(&image, 1), ["Track Writer"]);

    crate::writer::commit_key(&image, 0, &[set(Field::Composer, "On The File")], &[]).unwrap();
    assert_eq!(composer_row(&image, 0), ["On The File"]);
    assert_eq!(
        composer_row(&image, 2),
        ["Keyed"],
        "the sheet's line still wins"
    );

    crate::writer::commit_key(&image, 2, &[clear(Field::Composer)], &[]).unwrap();
    assert_eq!(composer_row(&image, 2), ["Sheet Writer"]);
}
