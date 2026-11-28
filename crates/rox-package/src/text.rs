//! Words from outside as rox shows them. A package, a workspace, an object,
//! a catalog listing and a running plugin all hand rox text written by
//! someone else, and none of it may hide, reorder or crowd out the words rox
//! puts around it. Each format passes what it shows through [`plain`] once,
//! where it reads the text in, so what rox draws from it is already clean.
//!
//! Ids, paths, keys and values stay as written: rox looks them up, and a
//! lookup that misses is refused where it's made.

/// How long a name, a label or an author can run.
pub const NAME_MAX: usize = 64;
pub const VERSION_MAX: usize = 32;
pub const DESCRIPTION_MAX: usize = 1000;
/// A name other parts of the same file refer to, like a layout or a pool
/// shader. Longer than a label, so no name a person typed is cut and its
/// references part ways with it.
pub const TITLE_MAX: usize = 200;

/// A character that draws nothing or moves what's around it: the controls,
/// the bidi marks, embeddings, overrides and isolates, the line and
/// paragraph separators, and the zero-width ones. Any of them could make a
/// name pass for another, or hide or reorder a line.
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

/// `text` with no character that [`misleads`], every run of spaces one
/// space, and at most `max` characters, ending in "..." when it was cut.
/// With `lines` its line breaks stay, a run of blank lines kept to one;
/// otherwise each break is a space. Running it again changes nothing.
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

/// At most `max` characters, the last three of them "..." when it's cut.
fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }

    let room = max.saturating_sub(3);
    let head: String = text.chars().take(room).collect();
    let dots = &"..."[..max.min(3)];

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

        // Dropped characters don't count against the cap.
        let hidden = format!("{}name", "\u{202e}".repeat(10_000));
        assert_eq!(plain(&hidden, NAME_MAX, false), "name");

        assert_eq!(plain("abcdef", 2, false), "..");
        assert_eq!(plain("abcdef", 0, false), "");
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
