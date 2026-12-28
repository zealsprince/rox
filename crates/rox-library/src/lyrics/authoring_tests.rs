use super::*;
use crate::lyrics::{Format, Warning, parse_sheet, shift_stamps};

/// The text with `|` where the cursor sits, so a case reads as the editor shows it.
fn shown(edited: &Edited) -> String {
    let mut text = edited.text.clone();
    text.insert(edited.cursor, '|');
    text
}

#[test]
fn rows_sort_into_kinds() {
    assert_eq!(row_kind(""), Row::Blank);
    assert_eq!(row_kind("  \r"), Row::Blank);
    assert_eq!(row_kind("[ti:Song]"), Row::Header);
    assert_eq!(row_kind("[>en]Hello"), Row::Translation);
    assert_eq!(row_kind("[00:01.00]Hello"), Row::Lyric);
    assert_eq!(row_kind("[00:01.00]"), Row::Lyric);
    assert_eq!(row_kind("plain words"), Row::Lyric);
    assert_eq!(row_kind("[v:A]not synced yet"), Row::Lyric);
}

#[test]
fn a_line_stamp_skips_translation_and_header_rows() {
    let sheet = "[ti:Song]\nfirst\n[>en]one\nsecond\n";

    let stamped = stamp_line(sheet, 0, Some(1.0));
    assert_eq!(
        shown(&stamped),
        "[ti:Song]\n[00:01.00]first\n[>en]one\n|second\n"
    );

    let again = stamp_line(&stamped.text, 3, Some(2.5));
    assert_eq!(
        shown(&again),
        "[ti:Song]\n[00:01.00]first\n[>en]one\n[00:02.50]second\n|"
    );

    // A restamp replaces the time and keeps the voice.
    let voiced = stamp_line("[00:01.00][v:A]la", 0, Some(3.0));
    assert_eq!(voiced.text, "[00:03.00][v:A]la\n");

    // A blank row takes a stamp: that's how a gap is marked.
    assert_eq!(stamp_line("a\n\nb", 1, Some(4.0)).text, "a\n[00:04.00]\nb");
}

#[test]
fn a_line_stamp_with_no_clock_only_moves_on() {
    let moved = stamp_line("one\n[>en]uno\ntwo", 0, None);
    assert_eq!(shown(&moved), "one\n[>en]uno\n|two");
}

#[test]
fn word_taps_walk_a_line_then_move_to_the_next() {
    let sheet = "[00:10.00]Bring me home\n[>en]x\nNext line";

    let one = stamp_word(sheet, 0, 10.0).unwrap();
    assert_eq!(
        shown(&one),
        "[00:10.00]<00:10.00>Bring |me home\n[>en]x\nNext line"
    );

    let two = stamp_word(&one.text, 0, 10.4).unwrap();
    let three = stamp_word(&two.text, 0, 10.9).unwrap();
    assert_eq!(
        shown(&three),
        "[00:10.00]<00:10.00>Bring <00:10.40>me <00:10.90>home\n[>en]x\n|Next line"
    );

    // A line with no stamp of its own gets one with its first word.
    let four = stamp_word(&three.text, 2, 12.0).unwrap();
    assert_eq!(
        shown(&four),
        "[00:10.00]<00:10.00>Bring <00:10.40>me <00:10.90>home\n[>en]x\n[00:12.00]<00:12.00>Next |line"
    );

    let parsed = parse_sheet(&four.text);
    let words: Vec<(&str, f64)> = parsed.lines[0]
        .words
        .iter()
        .map(|w| (&parsed.lines[0].text[w.range.clone()], w.at))
        .collect();
    assert_eq!(words, [("Bring", 10.0), ("me", 10.4), ("home", 10.9)]);
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
}

#[test]
fn a_tap_on_a_finished_line_goes_on_to_the_next() {
    let sheet = "[00:01.00]<00:01.00>done\n\n[00:02.00]open";
    let tapped = stamp_word(sheet, 0, 2.2).unwrap();
    assert_eq!(
        shown(&tapped),
        "[00:01.00]<00:01.00>done\n\n[00:02.00]<00:02.20>open|"
    );
    assert!(stamp_word("[00:01.00]<00:01.00>all", 0, 3.0).is_none());
    assert!(stamp_word("[ti:x]\n\n[>en]y", 0, 3.0).is_none());
}

#[test]
fn a_tap_skips_past_words_already_stamped_out_of_order() {
    let sheet = "[00:01.00]one <00:01.50>two three";
    let tapped = stamp_word(sheet, 0, 2.0).unwrap();
    assert_eq!(tapped.text, "[00:01.00]one <00:01.50>two <00:02.00>three");
}

#[test]
fn japanese_taps_split_where_kanji_follow_kana() {
    let sheet = "[00:02.00]夜[よる]の空[そら]に星[ほし]が光[ひか]る";
    let mut text = sheet.to_string();
    for (ix, at) in [2.0, 3.0, 4.0, 5.0].into_iter().enumerate() {
        text = stamp_word(&text, 0, at).unwrap().text;
        assert_eq!(text.matches('<').count(), ix + 1);
    }
    assert_eq!(
        text,
        "[00:02.00]<00:02.00>夜[よる]の<00:03.00>空[そら]に<00:04.00>星[ほし]が<00:05.00>光[ひか]る"
    );

    let parsed = parse_sheet(&text);
    assert_eq!(parsed.lines[0].ruby.len(), 4);
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
}

#[test]
fn chinese_taps_go_a_character_at_a_time() {
    let tapped = stamp_word("[00:01.00]你好", 0, 1.0).unwrap();
    assert_eq!(shown(&tapped), "[00:01.00]<00:01.00>你|好");
}

#[test]
fn a_cursor_on_a_translation_speaks_for_the_line_above() {
    let sheet = "[ti:x]\n[00:01.00]one\n[>en]uno\n[>de]eins\n[00:02.00]";
    assert_eq!(lyric_row(sheet, 1), Some(1));
    assert_eq!(lyric_row(sheet, 3), Some(1));
    assert_eq!(lyric_row(sheet, 0), None);
    assert_eq!(lyric_row(sheet, 4), None, "a gap mark has no words");
    assert_eq!(translation_of(sheet, 1, "DE").as_deref(), Some("eins"));
    assert_eq!(translation_of(sheet, 1, "fr"), None);
}

#[test]
fn a_translation_is_added_replaced_and_removed_in_place() {
    let sheet = "[langs:ja,en]\n[00:01.00]一\n[>en]one\n[00:02.00]二\n";

    let added = set_translation(sheet, 1, "de", " eins ");
    assert_eq!(
        shown(&added),
        "[langs:ja,en,de]\n[00:01.00]一\n[>en]one\n[>de]eins\n|[00:02.00]二\n"
    );

    let replaced = set_translation(&added.text, 1, "en", "One");
    assert!(replaced.text.contains("[>en]One\n[>de]eins"));

    let removed = set_translation(&replaced.text, 1, "en", "");
    assert_eq!(
        shown(&removed),
        "[langs:ja,en,de]\n[00:01.00]一\n[>de]eins\n|[00:02.00]二\n"
    );

    let last = set_translation(&removed.text, 3, "en", "two");
    assert_eq!(
        shown(&last),
        "[langs:ja,en,de]\n[00:01.00]一\n[>de]eins\n[00:02.00]二\n[>en]two|\n"
    );

    let parsed = parse_sheet(&last.text);
    assert_eq!(parsed.lines[1].translations[0].text, "two");
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
}

#[test]
fn a_translation_keeps_crlf_rows_crlf() {
    let added = set_translation("[00:01.00]a\r\n[00:02.00]b\r\n", 0, "en", "A");
    assert_eq!(added.text, "[00:01.00]a\r\n[>en]A\r\n[00:02.00]b\r\n");
}

#[test]
fn a_reading_goes_over_the_kanji_under_the_cursor_or_selection() {
    let sheet = "[00:01.00]私が歌う\n[>ja-Latn]watashi";
    let at = |needle: &str| sheet.find(needle).unwrap();

    let spot = reading_spot(sheet, at("が")..at("が")).unwrap();
    assert_eq!(&sheet[spot.base.clone()], "私");
    assert_eq!(spot.reading, None);

    let spot = reading_spot(sheet, at("歌")..at("う")).unwrap();
    assert_eq!(&sheet[spot.base], "歌");

    assert_eq!(
        reading_spot(sheet, at("が")..at("う")),
        Err(ReadingIssue::NotKanji)
    );
    let latn = at("watashi");
    assert_eq!(reading_spot(sheet, latn..latn), Err(ReadingIssue::NoKanji));
    assert_eq!(reading_spot(sheet, 3..3), Err(ReadingIssue::NoKanji));
}

#[test]
fn a_selection_of_spaces_is_not_kanji() {
    let sheet = "[00:01.00]私が 歌う  夜";
    let gap = sheet.find("  ").unwrap();

    assert_eq!(
        reading_spot(sheet, gap..gap + 2),
        Err(ReadingIssue::NotKanji)
    );

    let one = sheet.find(" 歌").unwrap();
    assert_eq!(
        reading_spot(sheet, one..one + 1),
        Err(ReadingIssue::NotKanji)
    );

    // Spaces around kanji still trim to the kanji.
    let around = sheet.find(" 歌").unwrap();
    let spot = reading_spot(sheet, around..around + 1 + "歌".len()).unwrap();
    assert_eq!(&sheet[spot.base], "歌");
}

#[test]
fn setting_a_reading_moves_on_to_the_next_bare_kanji() {
    let sheet = "[00:01.00]私が歌う\n[>en]I sing\n[00:02.00]夜[よる]の空";
    let spot = reading_spot(sheet, 10..10).unwrap();

    let first = set_reading(sheet, spot.base, "わたし").unwrap();
    assert_eq!(
        shown(&first),
        "[00:01.00]私[わたし]が歌|う\n[>en]I sing\n[00:02.00]夜[よる]の空"
    );

    let spot = reading_spot(&first.text, first.cursor..first.cursor).unwrap();
    let second = set_reading(&first.text, spot.base, "うた").unwrap();
    assert_eq!(
        shown(&second),
        "[00:01.00]私[わたし]が歌[うた]う\n[>en]I sing\n[00:02.00]夜[よる]の空|"
    );

    // Just after a reading, the cursor means the kanji under it.
    let after = second.text.find("が").unwrap();
    let spot = reading_spot(&second.text, after..after).unwrap();
    assert_eq!(spot.reading.as_deref(), Some("わたし"));
    let changed = set_reading(&second.text, spot.base.clone(), "あたし").unwrap();
    assert!(changed.text.starts_with("[00:01.00]私[あたし]が"));
    let cleared = set_reading(&changed.text, spot.base, "").unwrap();
    assert!(cleared.text.starts_with("[00:01.00]私が"));

    assert_eq!(
        set_reading(sheet, 10..13, "watashi"),
        Err(ReadingIssue::NotKana)
    );

    let parsed = parse_sheet(&second.text);
    assert_eq!(parsed.lines[0].ruby.len(), 2);
    assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
}

#[test]
fn a_selection_over_a_reading_means_its_kanji() {
    let sheet = "[00:01.00]星[ほし]が";
    let spot = reading_spot(sheet, 10..sheet.find("が").unwrap()).unwrap();
    assert_eq!(&sheet[spot.base], "星");
    assert_eq!(spot.reading.as_deref(), Some("ほし"));
}

#[test]
fn voices_are_set_on_lines_and_listed_in_order() {
    let sheet = "[00:01.00]君は\n[>en]You are\n[00:02.00][v:B]僕は\n二人で\n";
    assert_eq!(voices(sheet), ["B"]);

    let a = set_voice(sheet, 0..1, Some("A"));
    assert_eq!(
        shown(&a),
        "[00:01.00][v:A]君は\n[>en]You are\n|[00:02.00][v:B]僕は\n二人で\n"
    );
    assert_eq!(voices(&a.text), ["A", "B"]);
    assert_eq!(voice_of(&a.text, 0).as_deref(), Some("A"));

    let both = set_voice(&a.text, 2..4, Some("AB"));
    assert_eq!(
        both.text,
        "[00:01.00][v:A]君は\n[>en]You are\n[00:02.00][v:AB]僕は\n[v:AB]二人で\n"
    );

    let none = set_voice(&both.text, 0..1, None);
    assert!(none.text.starts_with("[00:01.00]君は\n"));

    // Stamping a line that already has its voice puts the stamp in front.
    let stamped = stamp_line(&both.text, 3, Some(3.0));
    assert!(stamped.text.contains("\n[00:03.00][v:AB]二人で\n"));

    assert_eq!(voice_label("  Lead "), Some("Lead"));
    assert_eq!(voice_label("a]b"), None);
    assert_eq!(voice_label(" "), None);
}

#[test]
fn details_edit_headers_in_place_and_add_the_rest_on_top() {
    let sheet = "[ar:Old]\n[offset:250]\n\n[00:01.00]私[わたし]\n[>en]I\n";
    let details = Details {
        title: "星の歌".into(),
        artist: "Test Tones".into(),
        length: length_tag(61.4),
        lang: "ja".into(),
        ..Details::default()
    };

    let written = set_details(sheet, &details);
    assert_eq!(
        written,
        "[ar:Test Tones]\n[offset:250]\n[ti:星の歌]\n[length:01:01]\n[lang:ja]\n[langs:ja,en]\n[xlrc:0.1]\n\n[00:01.00]私[わたし]\n[>en]I\n"
    );
    assert_eq!(super::details(&written), details);

    // Emptying a field drops its header; an existing version stays as it is.
    let fewer = set_details(
        &written.replace("[xlrc:0.1]", "[xlrc:0.2]"),
        &Details {
            artist: String::new(),
            ..details
        },
    );
    assert!(!fewer.contains("[ar:"));
    assert!(fewer.contains("[xlrc:0.2]"));
}

#[test]
fn details_on_a_bare_sheet_open_a_header_block() {
    let details = Details {
        title: "Plain".into(),
        ..Details::default()
    };
    assert_eq!(
        set_details("[00:01.00]a\n", &details),
        "[ti:Plain]\n\n[00:01.00]a\n"
    );
    assert_eq!(set_details("", &details), "[ti:Plain]\n");

    // A plain LRC with nothing XLRC gets no version header.
    assert!(!set_details("[00:01.00]a\n", &details).contains("[xlrc:"));
}

#[test]
fn times_strip_by_word_or_all() {
    let sheet =
        "[ti:x]\n[00:12.00][v:A]<00:12.00>Bring <00:12.40>me<00:13.00>\n[>en]b <3\n[00:14.00]\n";
    assert_eq!(
        strip_times(sheet, true),
        "[ti:x]\n[00:12.00][v:A]Bring me\n[>en]b <3\n[00:14.00]\n"
    );
    assert_eq!(
        strip_times(sheet, false),
        "[ti:x]\n[v:A]Bring me\n[>en]b <3\n\n"
    );
    assert_eq!(strip_times("[00:01.00]i <3 u ", true), "[00:01.00]i <3 u ");
}

#[test]
fn a_splice_covers_only_what_changed() {
    assert_eq!(splice("abcdef", "abXdef"), (2..3, 2..3));
    assert_eq!(splice("abc", "abc"), (3..3, 3..3));
    assert_eq!(splice("aaa", "aaaa"), (3..3, 3..4));
    assert_eq!(splice("", "x"), (0..0, 0..1));

    // Never inside a character: 私 and 秘 share their first two bytes.
    let (old, new) = splice("私", "秘");
    assert_eq!((old, new), (0..3, 0..3));

    assert_eq!(carry_cursor("abcdef", "abXXdef", 1), 1);
    assert_eq!(carry_cursor("abcdef", "abXXdef", 5), 6);
    assert_eq!(line_col("ab\n私x", 7), (1, 2));
}

#[test]
fn every_format_reads_from_the_sheet() {
    assert_eq!(parse_sheet("words").format(), Format::Plain);
    assert_eq!(parse_sheet("[00:01.00]words").format(), Format::Lrc);
    assert_eq!(parse_sheet("[00:01.00]w\n[>en]x").format(), Format::Xlrc);
    assert_eq!(
        parse_sheet("[xlrc:0.1]\n[00:01.00]w").format(),
        Format::Xlrc
    );
}

#[test]
fn edits_leave_a_sheet_the_parser_reads_cleanly() {
    let mut text = "[00:01.00]私が歌う\n[00:04.00]君の声".to_string();
    text = set_translation(&text, 0, "en", "I sing").text;
    let spot = reading_spot(&text, 10..10).unwrap();
    text = set_reading(&text, spot.base, "わたし").unwrap().text;
    text = set_voice(&text, 0..1, Some("A")).text;
    text = stamp_word(&text, 0, 1.0).unwrap().text;
    text = set_details(
        &text,
        &Details {
            lang: "ja".into(),
            ..Details::default()
        },
    );

    let sheet = parse_sheet(&text);
    let unexpected: Vec<&(usize, Warning)> = sheet.warnings.iter().collect();
    assert!(unexpected.is_empty(), "{text}\n{unexpected:?}");
    assert_eq!(sheet.lines[0].voice.as_deref(), Some("A"));
    assert_eq!(sheet.lines[0].translations[0].text, "I sing");
    assert_eq!(sheet.meta.langs, ["ja", "en"]);
    assert_eq!(sheet.format(), Format::Xlrc);
}

#[test]
fn a_numbered_voice_is_replaced_or_taken_off_like_any_other() {
    let text = "[00:01.00]v1: <00:01.00>one\nv2: two";
    assert_eq!(voices(text), ["v1"]);

    assert_eq!(
        set_voice(text, 0..1, Some("A")).text,
        "[00:01.00][v:A] <00:01.00>one\nv2: two"
    );
    assert_eq!(
        set_voice(text, 0..1, None).text,
        "[00:01.00]<00:01.00>one\nv2: two"
    );
}

const BACKED: &str = "[00:10.00]v1:Lanterns over\n[bg: ooh ahh ]\n[>en]translated\n[00:20.00]next";

#[test]
fn a_background_row_is_lyrics_to_the_word_tap() {
    assert_eq!(row_kind("[bg:<00:12.30>ooh <00:12.90>]\r"), Row::Background);

    let mut text = BACKED.to_string();
    let mut row = 0;
    for at in [10.0, 11.0, 12.0, 13.0, 20.0] {
        let edited = stamp_word(&text, row, at).unwrap();
        row = line_col(&edited.text, edited.cursor).0 as usize;
        text = edited.text;
    }
    assert_eq!(
        text,
        "[00:10.00]v1:<00:10.00>Lanterns <00:11.00>over\n\
         [bg: <00:12.00>ooh <00:13.00>ahh ]\n[>en]translated\n[00:20.00]<00:20.00>next"
    );

    // One with no line above it may be some tool's header.
    let edited = stamp_word("[bg:dark]\n[00:01.00]a", 0, 1.0).unwrap();
    assert_eq!(edited.text, "[bg:dark]\n[00:01.00]<00:01.00>a");
}

#[test]
fn a_background_row_takes_no_line_stamp_and_speaks_for_its_line() {
    let edited = stamp_line(BACKED, 0, Some(11.0));
    assert_eq!(line_col(&edited.text, edited.cursor), (3, 0));
    let edited = stamp_line(BACKED, 1, Some(21.0));
    assert!(edited.text.contains("\n[bg: ooh ahh ]\n") && edited.text.contains("[00:21.00]next"));

    assert_eq!(lyric_row(BACKED, 1), Some(0));
    assert_eq!(voices(BACKED), ["v1"]);
    let edited = set_voice(BACKED, 0..3, None);
    assert!(edited.text.contains("[bg: ooh ahh ]"));
}

#[test]
fn a_translation_is_found_and_written_past_a_background_row() {
    assert_eq!(
        translation_of(BACKED, 0, "en").as_deref(),
        Some("translated")
    );

    let edited = set_translation("[00:01.00]a\n[bg:ooh]\n[00:02.00]b", 0, "en", "A");
    assert_eq!(edited.text, "[00:01.00]a\n[>en]A\n[bg:ooh]\n[00:02.00]b");
    assert_eq!(line_col(&edited.text, edited.cursor), (3, 0));
}

#[test]
fn background_times_shift_and_strip_with_the_rest() {
    let sheet = "[bg:#fff]\n[00:10.00]a\r\n[bg: <00:12.30>歌[うた] <00:12.90>]\r\n[00:20.00]b";
    let shifted = shift_stamps(sheet, 0.5);
    assert_eq!(
        shifted,
        "[bg:#fff]\n[00:10.50]a\r\n[bg: <00:12.80>歌[うた] <00:13.40>]\r\n[00:20.50]b"
    );
    assert_eq!(shift_stamps(&shifted, -0.5), sheet);

    assert_eq!(
        strip_times(sheet, true),
        "[bg:#fff]\n[00:10.00]a\r\n[bg: 歌[うた]]\r\n[00:20.00]b"
    );
}

#[test]
fn a_reading_goes_over_kanji_in_a_background_row() {
    let sheet = "[00:01.00]a\n[bg:歌]";
    let at = next_bare_kanji(sheet, 0).unwrap();
    let spot = reading_spot(sheet, at..at).unwrap();

    let edited = set_reading(sheet, spot.base, "うた").unwrap();
    assert_eq!(edited.text, "[00:01.00]a\n[bg:歌[うた]]");
    assert!(parse_sheet(&edited.text).warnings.is_empty());
}
