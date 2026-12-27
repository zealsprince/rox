//! The cases in the reference parser's `test/parser.test.ts` (github.com/Boof2015/xlrc, MIT),
//! with its fixtures inlined. The reference counts in milliseconds and UTF-16 units; these
//! read seconds and byte ranges back into the same terms.

use crate::lyrics::{Format, Line, Sheet, Warning, parse_sheet};

const BASIC: &str = "[ti:Basic Song]
[ar:Example Artist]
[lang:en]

[00:00.00]
[00:12.40]Hello world
[>ja]こんにちは世界
[00:15.20]Another line
[00:18.00]
";

const FULL: &str = "[ti:うっせぇわ]
[ar:Ado]
[al:うっせぇわ]
[by:contributor]
[lang:ja]
[langs:ja,en,ja-Latn]
[xlrc:0.1]

[00:00.00]
[00:12.40]<00:12.40>うっせぇ<00:12.80>うっせぇ<00:13.10>うっせぇわ
[>en]Shut up, shut up, shut up already
[>ja-Latn]ussee ussee usseewa
[00:15.20]私[わたし]が歌[うた]う
[>en]I sing
[>ja-Latn]watashi ga utau
[03:28.00]
";

const MALFORMED: &str = "[ti:Malformed]
[offset:not-a-number]
[>en]orphan
[00:61.00]bad seconds
[00:12.40]歌[sing]う
[00:15.20][v:]empty voice
plain text
";

const MULTIVOICE: &str = "[ti:Duet]
[lang:ja]
[langs:ja,en]

[00:32.10][v:A]君は
[>en]You are
[00:33.40][v:B]僕は
[>en]I am
[00:34.20][v:AB]二人で
[>en]Together
";

fn ms(secs: Option<f64>) -> i64 {
    (secs.expect("a timed line") * 1000.0).round() as i64
}

/// A furigana entry as the reference writes it: char offsets, base, reading.
fn ruby_of(line: &Line) -> Vec<(usize, usize, String, String)> {
    let chars = |byte: usize| line.text[..byte].chars().count();
    line.ruby
        .iter()
        .map(|r| {
            (
                chars(r.range.start),
                chars(r.range.end),
                line.text[r.range.clone()].to_string(),
                r.reading.clone(),
            )
        })
        .collect()
}

fn ruby(start: usize, end: usize, base: &str, reading: &str) -> (usize, usize, String, String) {
    (start, end, base.to_string(), reading.to_string())
}

fn codes(sheet: &Sheet) -> Vec<&'static str> {
    sheet.warnings.iter().map(|(_, w)| w.code()).collect()
}

#[test]
fn parses_basic_headers_empty_lines_lyrics_and_translations() {
    let sheet = parse_sheet(BASIC);

    assert_eq!(sheet.meta.title.as_deref(), Some("Basic Song"));
    assert_eq!(sheet.meta.artist.as_deref(), Some("Example Artist"));
    assert_eq!(sheet.meta.lang.as_deref(), Some("en"));
    assert_eq!(sheet.lines.len(), 4);

    let empty = &sheet.lines[0];
    assert_eq!((ms(empty.at), empty.text.as_str()), (0, ""));
    assert!(empty.words.is_empty());

    let hello = &sheet.lines[1];
    assert_eq!((ms(hello.at), hello.text.as_str()), (12_400, "Hello world"));
    assert_eq!(hello.translations.len(), 1);
    assert_eq!(hello.translations[0].lang, "ja");
    assert_eq!(hello.translations[0].text, "こんにちは世界");
    assert!(sheet.warnings.is_empty());
}

#[test]
fn parses_length_headers_as_metadata() {
    let sheet = parse_sheet("[ti:Length Test]\n[length:03:42]\n[00:00.00]x\n");

    assert_eq!(sheet.meta.length.as_deref(), Some("03:42"));
    assert!(sheet.warnings.is_empty());
}

#[test]
fn parses_word_timing_furigana_and_multiple_translations() {
    let sheet = parse_sheet(FULL);
    let timed = &sheet.lines[1];
    let furigana = &sheet.lines[2];

    assert_eq!(sheet.meta.langs, ["ja", "en", "ja-Latn"]);
    assert_eq!(sheet.meta.version.as_deref(), Some("0.1"));
    assert_eq!(timed.text, "うっせぇうっせぇうっせぇわ");

    let words: Vec<(i64, &str)> = timed
        .words
        .iter()
        .map(|w| (ms(Some(w.at)), &timed.text[w.range.clone()]))
        .collect();
    assert_eq!(
        words,
        [
            (12_400, "うっせぇ"),
            (12_800, "うっせぇ"),
            (13_100, "うっせぇわ")
        ]
    );

    let langs: Vec<&str> = timed.translations.iter().map(|t| t.lang.as_str()).collect();
    assert_eq!(langs, ["en", "ja-Latn"]);
    assert_eq!(furigana.text, "私が歌う");
    assert_eq!(
        ruby_of(furigana),
        [ruby(0, 1, "私", "わたし"), ruby(2, 3, "歌", "うた")]
    );
}

#[test]
fn parses_multi_voice_lines_and_inherited_translations() {
    let sheet = parse_sheet(MULTIVOICE);

    let voices: Vec<Option<&str>> = sheet.lines.iter().map(|l| l.voice.as_deref()).collect();
    assert_eq!(voices, [Some("A"), Some("B"), Some("AB")]);

    let first: Vec<&str> = sheet
        .lines
        .iter()
        .map(|l| l.translations[0].text.as_str())
        .collect();
    assert_eq!(first, ["You are", "I am", "Together"]);
}

#[test]
fn parses_common_lrc_line_timestamp_variants() {
    let sheet = parse_sheet(
        "[00:10]No fraction\n[00:10.4]Tenths\n[00:10.40]Centiseconds\n[00:10.405]Milliseconds\n",
    );

    let read: Vec<(i64, &str)> = sheet
        .lines
        .iter()
        .map(|l| (ms(l.at), l.text.as_str()))
        .collect();
    assert_eq!(
        read,
        [
            (10_000, "No fraction"),
            (10_400, "Tenths"),
            (10_400, "Centiseconds"),
            (10_405, "Milliseconds")
        ]
    );
    assert!(sheet.warnings.is_empty());
}

#[test]
fn expands_repeated_lrc_line_timestamps_into_separate_lyric_lines() {
    let sheet = parse_sheet("[00:10.00][00:20.00]Same lyric\n");

    let read: Vec<(i64, &str)> = sheet
        .lines
        .iter()
        .map(|l| (ms(l.at), l.text.as_str()))
        .collect();
    assert_eq!(read, [(10_000, "Same lyric"), (20_000, "Same lyric")]);
    assert!(sheet.warnings.is_empty());
}

#[test]
fn keeps_xlrc_body_features_when_expanding_repeated_lrc_timestamps() {
    let sheet = parse_sheet("[00:10][00:20.500][v:A]私[わたし]が歌[うた]う\n[>en]I sing\n");

    let read: Vec<(i64, Option<&str>, &str)> = sheet
        .lines
        .iter()
        .map(|l| (ms(l.at), l.voice.as_deref(), l.text.as_str()))
        .collect();
    assert_eq!(
        read,
        [
            (10_000, Some("A"), "私が歌う"),
            (20_500, Some("A"), "私が歌う")
        ]
    );
    assert_eq!(
        ruby_of(&sheet.lines[0]),
        [ruby(0, 1, "私", "わたし"), ruby(2, 3, "歌", "うた")]
    );
    for line in &sheet.lines {
        assert_eq!(line.translations.len(), 1);
        assert_eq!(line.translations[0].text, "I sing");
    }
    assert!(sheet.warnings.is_empty());
}

#[test]
fn warns_once_for_repeated_lrc_timestamp_body_problems() {
    let sheet = parse_sheet("[00:10][00:20]歌[sing]う\n");

    let texts: Vec<&str> = sheet.lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(texts, ["歌[sing]う", "歌[sing]う"]);
    assert_eq!(codes(&sheet), ["malformed-furigana"]);
}

#[test]
fn parses_common_lrc_enhanced_word_timestamp_variants() {
    let sheet = parse_sheet("[00:00]<00:00>zero<00:00.4>one<00:00.40>two<00:00.405>three\n");
    let line = &sheet.lines[0];

    assert_eq!((ms(line.at), line.text.as_str()), (0, "zeroonetwothree"));
    let words: Vec<(i64, &str)> = line
        .words
        .iter()
        .map(|w| (ms(Some(w.at)), &line.text[w.range.clone()]))
        .collect();
    assert_eq!(
        words,
        [(0, "zero"), (400, "one"), (400, "two"), (405, "three")]
    );
    assert!(sheet.warnings.is_empty());
}

#[test]
fn parses_adjacent_furigana_annotations_without_overlapping_ranges() {
    let sheet = parse_sheet("[00:00.00]たった今[いま]発散[はっさん]して\n");
    let line = &sheet.lines[0];

    assert_eq!(line.text, "たった今発散して");
    assert_eq!(
        ruby_of(line),
        [ruby(3, 4, "今", "いま"), ruby(4, 6, "発散", "はっさん")]
    );
    assert!(line.ruby[1].range.start >= line.ruby[0].range.end);
    assert!(sheet.warnings.is_empty());
}

#[test]
fn parses_adjacent_furigana_annotations_inside_word_timed_segments() {
    let sheet = parse_sheet("[00:00.00]<00:00.00>たった今[いま]発散[はっさん]して\n");
    let line = &sheet.lines[0];

    assert_eq!(line.words.len(), 1);
    assert_eq!(&line.text[line.words[0].range.clone()], "たった今発散して");
    assert_eq!(
        ruby_of(line),
        [ruby(3, 4, "今", "いま"), ruby(4, 6, "発散", "はっさん")]
    );
    assert!(sheet.warnings.is_empty());
}

#[test]
fn warns_and_continues_on_malformed_input() {
    let sheet = parse_sheet(MALFORMED);

    let texts: Vec<&str> = sheet.lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(texts, ["歌[sing]う", "empty voice"]);
    assert_eq!(sheet.lines[1].voice, None);
    assert_eq!(
        codes(&sheet),
        [
            "malformed-offset",
            "orphan-translation",
            "malformed-timestamp",
            "malformed-furigana",
            "empty-voice",
            "unrecognized-line"
        ]
    );
}

#[test]
fn requires_furigana_annotations_to_attach_directly_to_kanji() {
    let sheet = parse_sheet("[00:00.00]abc[かな]\n[00:01.00]私[わたし]\n");

    assert_eq!(sheet.lines[0].text, "abc[かな]");
    assert!(sheet.lines[0].ruby.is_empty());
    assert_eq!(sheet.lines[1].text, "私");
    assert_eq!(ruby_of(&sheet.lines[1]), [ruby(0, 1, "私", "わたし")]);
    assert!(sheet.warnings.is_empty());
}

#[test]
fn warns_on_mixed_kanji_kana_furigana_bases() {
    let sheet = parse_sheet("[00:00.00]無い[ない]\n[00:01.00]abc[かな]\n");

    assert_eq!(sheet.lines[0].text, "無い[ない]");
    assert!(sheet.lines[0].ruby.is_empty());
    assert_eq!(sheet.lines[1].text, "abc[かな]");
    assert!(sheet.lines[1].ruby.is_empty());
    assert_eq!(sheet.warnings, [(1, Warning::MalformedFurigana)]);
}

#[test]
fn warns_on_partially_numeric_offsets() {
    let sheet = parse_sheet("[offset:12abc]\n[00:00.00]x\n");

    assert_eq!(sheet.meta.offset_ms, None);
    assert_eq!(codes(&sheet), ["malformed-offset"]);
}

#[test]
fn keeps_the_fixtures_warning_free() {
    for (name, text) in [("basic", BASIC), ("full", FULL), ("multivoice", MULTIVOICE)] {
        assert!(parse_sheet(text).warnings.is_empty(), "{name}");
    }
}

// The cases below are the spec's own rules, past what the reference's tests cover.

#[test]
fn a_reading_never_reaches_past_the_word_stamp_before_it() {
    let sheet = parse_sheet("[00:00.00]<00:00.00>漢<00:00.50>字[じ]\n");
    let line = &sheet.lines[0];

    assert_eq!(line.text, "漢字");
    assert_eq!(ruby_of(line), [ruby(1, 2, "字", "じ")]);
}

#[test]
fn a_translation_ignores_its_own_voice_and_never_nests() {
    let sheet = parse_sheet("[00:01.00][v:A]君は\n[>en][v:B]You are\n[>ja-Latn]kimi wa\n");
    let line = &sheet.lines[0];

    assert_eq!(line.voice.as_deref(), Some("A"));
    assert_eq!(line.translations[0].text, "You are");
    assert_eq!(line.translations[1].lang, "ja-Latn");
    assert_eq!(codes(&sheet), ["translation-voice"]);
}

#[test]
fn a_header_or_stray_row_ends_the_translation_block() {
    let sheet = parse_sheet("[00:01.00]a\n\n[>en]A\n[ar:x]\n[>en]orphan\n[>!!]bad\n");

    assert_eq!(
        sheet.lines[0].translations.len(),
        1,
        "blank rows keep the block"
    );
    assert_eq!(
        codes(&sheet),
        ["orphan-translation", "malformed-translation"]
    );
}

#[test]
fn an_unknown_language_and_header_are_kept_as_they_are() {
    let sheet = parse_sheet("[xx-Fake:value]\n[00:01.00]a\n[>tlh]Qapla'\n");

    assert_eq!(
        sheet.meta.other,
        [("xx-Fake".to_string(), "value".to_string())]
    );
    assert_eq!(sheet.lines[0].translations[0].lang, "tlh");
    assert!(sheet.warnings.is_empty());
}

#[test]
fn an_angle_bracket_that_isnt_a_stamp_stays_as_words_with_a_warning() {
    let sheet = parse_sheet("[00:01.00]<00:01.00>i <3 you<00:02.00>\n");

    assert_eq!(sheet.lines[0].text, "i <3 you");
    assert_eq!(
        sheet.lines[0].end,
        Some(2.0),
        "the stamp inside still counts"
    );
    assert_eq!(codes(&sheet), ["malformed-word-timestamp"]);

    let sheet = parse_sheet("[00:01.00]i <3 you\n");
    assert_eq!(sheet.lines[0].text, "i <3 you");
    assert!(sheet.warnings.is_empty(), "no closing bracket, no tag");

    let sheet = parse_sheet("[00:01.00]<1:xx>word\n");
    assert_eq!(sheet.lines[0].text, "<1:xx>word");
    assert_eq!(codes(&sheet), ["malformed-word-timestamp"]);
}

#[test]
fn an_offset_shifts_lines_words_and_translations_together() {
    let sheet = parse_sheet("[00:10.00]<00:10.00>a<00:11.00>\n[>en]A\n[offset:+500]\n");
    let line = &sheet.lines[0];

    assert_eq!(sheet.meta.offset_ms, Some(500.0));
    assert_eq!(
        (line.at, line.words[0].at, line.end),
        (Some(9.5), 9.5, Some(10.5))
    );
    assert_eq!(line.translations[0].text, "A");
}

#[test]
fn a_bom_and_crlf_rows_read_like_plain_ones() {
    let sheet = parse_sheet("\u{feff}[lang:ja]\r\n[00:01.00]私[わたし]\r\n[>en]I\r\n");

    assert_eq!(sheet.meta.lang.as_deref(), Some("ja"));
    assert_eq!(sheet.lines[0].text, "私");
    assert_eq!(sheet.lines[0].translations[0].text, "I");
    assert!(sheet.is_xlrc());
    assert!(!parse_sheet("[00:01.00]plain\n").is_xlrc());
}

#[test]
fn an_lrc_with_numbered_voices_is_read_as_a_duet_and_stays_an_lrc() {
    let text = "[00:00.56]v1: <00:00.56>My <00:00.90>goodies\n\
                [00:05.17]v2: <00:05.17>I <00:05.37>got\n\
                [00:07.70]v2:All I need\n\
                [00:09.00]v: is a letter\n\
                [00:10.00]vs: the rest\n";
    let sheet = parse_sheet(text);
    let read: Vec<(Option<&str>, &str)> = sheet
        .lines
        .iter()
        .map(|line| (line.voice.as_deref(), line.text.as_str()))
        .collect();

    assert_eq!(
        read,
        [
            (Some("v1"), "My goodies"),
            (Some("v2"), "I got"),
            (Some("v2"), "All I need"),
            (None, "v: is a letter"),
            (None, "vs: the rest"),
        ]
    );
    assert_eq!(sheet.lines[0].words[0].range, 0..2);
    assert_eq!(sheet.format(), Format::Lrc);
    assert!(sheet.warnings.is_empty());

    assert_eq!(
        parse_sheet("v1: no times here").lines[0].text,
        "v1: no times here"
    );
}
