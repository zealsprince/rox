pub const NAME_MAX: usize = 64;
pub const VERSION_MAX: usize = 32;
pub const DESCRIPTION_MAX: usize = 1000;

pub const TITLE_MAX: usize = 200;

/// Any of these could make a name pass for another, or hide or reorder a line.
pub fn misleads(c: char) -> bool {
    c.is_control()
        || matches!(
            u32::from(c),
            0x061C
                | 0x200B
                | 0x200E
                | 0x200F
                | 0x2028
                | 0x2029
                | 0x202A..=0x202E
                | 0x2060..=0x2069
                | 0xFEFF
        )
}

fn breaks(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{0085}' | '\u{2028}' | '\u{2029}')
}

pub fn plain(text: &str, max: usize, lines: bool) -> String {
    let mut kept: Vec<String> = Vec::new();

    for raw in text.replace("\r\n", "\n").split(breaks) {
        let line: String = raw
            .chars()
            .map(|c| if c.is_whitespace() { ' ' } else { c })
            .filter(|&c| !misleads(c))
            .collect();
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");

        let blank_run = line.is_empty() && kept.last().is_none_or(|last| last.is_empty());
        if !blank_run {
            kept.push(line);
        }
    }
    while kept.last().is_some_and(|last| last.is_empty()) {
        kept.pop();
    }

    let joined = match lines {
        true => kept.join("\n"),
        false => kept
            .into_iter()
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
    };
    cut(&joined, max)
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }

    let room = max.saturating_sub(3);
    let head: String = text.chars().take(room).collect();
    let dots = &"..."[..max.min(3)];

    format!("{}{dots}", head.trim_end())
}

/// Tag and stream text on its way to another program, which may choke on it: a Wayland title
/// with a NUL panics, a D-Bus string with one drops the connection. Every control character
/// and line break becomes a space, runs of spaces close up, and the line stops at `max_bytes`,
/// cut on a character boundary.
pub fn single_line(text: &str, max_bytes: usize) -> String {
    let spaced: String = text
        .chars()
        .map(|c| if c.is_control() || breaks(c) { ' ' } else { c })
        .collect();
    let line = spaced
        .split(' ')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    cut_bytes(&line, max_bytes)
}

fn cut_bytes(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }

    let dots = &"..."[..max.min(3)];
    let head = &text[..text.floor_char_boundary(max - dots.len())];

    format!("{}{dots}", head.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_cant_hide_or_reorder_what_is_around_it() {
        assert_eq!(
            plain(
                "First.\r\nRuns\u{202e} in\u{0007} a box\u{2028}line",
                100,
                true
            ),
            "First.\nRuns in a box\nline"
        );
        assert_eq!(plain("a\u{2029}b\u{2028}c\td", 100, false), "a b c d");
        assert_eq!(plain("  short  ", NAME_MAX, false), "short");
        assert_eq!(
            plain("zero\u{200b}width\u{feff} and\u{2060}joined", 100, false),
            "zerowidth andjoined"
        );
        assert_eq!(plain("spaced     \u{00a0} out", 100, false), "spaced out");
        assert_eq!(plain("one\n\n\n\ntwo\n\n", 100, true), "one\n\ntwo");
        assert_eq!(plain("one\n\n\n\ntwo\n\n", 100, false), "one two");
        assert_eq!(plain("\u{202e}\u{2066}\u{0007}", 100, false), "");
    }

    #[test]
    fn a_long_text_is_cut_to_its_cap_and_stays_cut() {
        let long = "x".repeat(10_000);
        let once = plain(&long, NAME_MAX, false);
        assert_eq!(once.chars().count(), NAME_MAX);
        assert!(once.ends_with("..."));
        assert_eq!(plain(&once, NAME_MAX, false), once);

        let hidden = format!("{}name", "\u{202e}".repeat(10_000));
        assert_eq!(plain(&hidden, NAME_MAX, false), "name");

        assert_eq!(plain("abcdef", 2, false), "..");
        assert_eq!(plain("abcdef", 0, false), "");
    }

    #[test]
    fn a_single_line_has_no_controls_or_breaks() {
        assert_eq!(single_line("NUL\0HERE", 100), "NUL HERE");
        assert_eq!(
            single_line("CTRL\nBELL\u{7}ESC\u{1b}[31m", 100),
            "CTRL BELL ESC [31m"
        );
        assert_eq!(single_line(" a\r\n\tb\u{2028}c\u{85}d  ", 100), "a b c d");
        assert_eq!(single_line("\0\0", 100), "");

        // Bidi marks are real text in a mixed-direction title, so they stay.
        assert_eq!(single_line("abc \u{200f}xyz", 100), "abc \u{200f}xyz");
    }

    #[test]
    fn a_single_line_is_cut_to_bytes_on_a_character_boundary() {
        let long = "A".repeat(6_000);
        let once = single_line(&long, 1024);
        assert_eq!(once.len(), 1024);
        assert!(once.ends_with("..."));
        assert_eq!(single_line(&once, 1024), once);

        // Three bytes each, so the cut has to land between them.
        let wide = "\u{4e00}".repeat(1_000);
        let cut = single_line(&wide, 100);
        assert!(cut.len() <= 100);
        assert!(cut.ends_with("..."));
        assert_eq!(cut.trim_end_matches('.').chars().count(), 32);

        assert_eq!(single_line("abcdef", 2), "..");
        assert_eq!(single_line("abcdef", 0), "");
        assert_eq!(single_line("abcdef", 6), "abcdef");
    }

    #[test]
    fn the_separators_and_zero_width_characters_mislead_like_controls() {
        for c in [
            '\u{2028}', '\u{2029}', '\u{202e}', '\u{2066}', '\n', '\u{0085}', '\u{200b}',
            '\u{2060}', '\u{feff}', '\u{061c}',
        ] {
            assert!(misleads(c), "{c:?}");
        }
        for c in ['a', ' ', '\u{00e9}', '\u{4e00}', '-', '\u{0627}'] {
            assert!(!misleads(c), "{c:?}");
        }
    }
}
