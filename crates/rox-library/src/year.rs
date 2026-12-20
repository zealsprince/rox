use lofty::tag::{ItemKey, Tag};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl Date {
    pub fn iso(self) -> Option<String> {
        match (self.year, self.month, self.day) {
            (0, _, _) | (_, 0, _) => None,
            (y, m, 0) => Some(format!("{y:04}-{m:02}")),
            (y, m, d) => Some(format!("{y:04}-{m:02}-{d:02}")),
        }
    }

    fn parts(self) -> u8 {
        u8::from(self.year != 0) + u8::from(self.month != 0) + u8::from(self.day != 0)
    }
}

pub fn read(tag: &Tag) -> Date {
    [ItemKey::RecordingDate, ItemKey::Year]
        .into_iter()
        .filter_map(|key| tag.get_string(key))
        .map(parse_date)
        .find(|date| date.year != 0)
        .unwrap_or_default()
}

/// lofty maps Vorbis `ORIGINALDATE` and `ORIGINALYEAR` to the one key, so a file can hold a full
/// date beside a bare year. The fullest value wins, the first of equals.
pub fn read_original(tag: &Tag) -> Date {
    original_text(tag).map(parse_date).unwrap_or_default()
}

/// The stored value `read_original` takes its date from.
pub fn original_text(tag: &Tag) -> Option<&str> {
    tag.get_strings(ItemKey::OriginalReleaseDate)
        .map(|text| (text, parse_date(text)))
        .filter(|(_, date)| date.year != 0)
        .fold(
            None,
            |best: Option<(&str, Date)>, (text, date)| match best {
                Some((_, kept)) if date.parts() <= kept.parts() => best,
                _ => Some((text, date)),
            },
        )
        .map(|(text, _)| text)
}

pub fn parse(value: &str) -> u16 {
    parse_date(value).year
}

pub fn parse_date(value: &str) -> Date {
    let value = value.trim();
    let groups: Vec<(usize, &str)> = value
        .char_indices()
        .filter(|(_, c)| c.is_ascii_digit())
        .fold(Vec::new(), |mut groups: Vec<(usize, &str)>, (ix, _)| {
            match groups.last_mut() {
                Some((start, run)) if *start + run.len() == ix => {
                    *run = &value[*start..=ix];
                }
                _ => groups.push((ix, &value[ix..=ix])),
            }
            groups
        });

    let plausible = |run: &str| {
        run.parse::<u16>()
            .ok()
            .filter(|year| (1000..=2999).contains(year))
    };

    if let Some(&(_, run)) = groups.iter().find(|(_, run)| run.len() == 8)
        && let Some(year) = plausible(&run[..4])
    {
        return with_parts(year, Some(&run[4..6]), Some(&run[6..8]));
    }

    let candidates: Vec<usize> = groups
        .iter()
        .enumerate()
        .filter(|(_, (_, run))| run.len() == 4 && plausible(run).is_some())
        .map(|(ix, _)| ix)
        .collect();
    let Some(&first) = candidates.first() else {
        return Date::default();
    };

    let at = if groups[first].0 == 0 {
        first
    } else {
        *candidates.last().unwrap_or(&first)
    };
    let year = plausible(groups[at].1).unwrap_or(0);

    let joined = |ix: usize| {
        let (start, run) = groups[ix - 1];
        let gap = &value[start + run.len()..groups[ix].0];
        (1..=2).contains(&gap.len()) && gap.chars().all(|c| matches!(c, '-' | '.' | '/' | ' '))
    };

    if at == 0 {
        let run = |ix: usize| (ix < groups.len() && (1..=ix).all(joined)).then(|| groups[ix].1);
        return with_parts(year, run(1), run(2));
    }

    let before: Vec<(usize, &str)> = (1..=2)
        .take_while(|&back| back <= at && joined(at - back + 1))
        .map(|back| groups[at - back])
        .collect();
    match before[..] {
        [(_, b), (a_start, a)] => {
            let sep = value[a_start + a.len()..].chars().next();
            let day_first = match (small(a), small(b)) {
                (Some(a), _) if a > 12 => true,
                (_, Some(b)) if b > 12 => false,
                _ => sep != Some('/'),
            };
            if day_first {
                with_parts(year, Some(b), Some(a))
            } else {
                with_parts(year, Some(a), Some(b))
            }
        }
        [(_, a)] => with_parts(year, Some(a), None),
        _ => with_parts(year, None, None),
    }
}

fn small(run: &str) -> Option<u8> {
    (run.len() <= 2).then(|| run.parse().ok()).flatten()
}

fn with_parts(year: u16, month: Option<&str>, day: Option<&str>) -> Date {
    let month = month
        .and_then(small)
        .filter(|m| (1..=12).contains(m))
        .unwrap_or(0);
    let day = if month == 0 {
        0
    } else {
        day.and_then(small)
            .filter(|d| (1..=31).contains(d))
            .unwrap_or(0)
    };
    Date { year, month, day }
}

#[cfg(test)]
mod tests {
    use super::{Date, parse, parse_date, read_original};

    fn date(year: u16, month: u8, day: u8) -> Date {
        Date { year, month, day }
    }

    #[test]
    fn every_common_date_form_yields_its_year() {
        for value in [
            "2007",
            "2007-06-12",
            "2007-06",
            "12.06.2007",
            "12/06/2007",
            "06/12/2007",
            "2007.06.12",
            "2007-06-12T00:00:00",
            "20070612",
            "06/2007",
            " 2007 ",
        ] {
            assert_eq!(parse(value), 2007, "{value:?}");
        }
    }

    #[test]
    fn every_common_date_form_yields_its_parts() {
        for (value, want) in [
            ("2007", date(2007, 0, 0)),
            ("2007-06-12", date(2007, 6, 12)),
            ("2007-06", date(2007, 6, 0)),
            ("2007.06.12", date(2007, 6, 12)),
            ("2007/06/12", date(2007, 6, 12)),
            ("2007-06-12T00:00:00", date(2007, 6, 12)),
            ("20070612", date(2007, 6, 12)),
            ("12.06.2007", date(2007, 6, 12)),
            ("12-06-2007", date(2007, 6, 12)),
            ("06/2007", date(2007, 6, 0)),
            ("06.2007", date(2007, 6, 0)),
            (" 2007 ", date(2007, 0, 0)),
        ] {
            assert_eq!(parse_date(value), want, "{value:?}");
        }
    }

    #[test]
    fn slashes_read_month_first_unless_the_numbers_say_otherwise() {
        assert_eq!(parse_date("06/12/2007"), date(2007, 6, 12));
        assert_eq!(parse_date("25/12/2007"), date(2007, 12, 25));
        assert_eq!(parse_date("12/25/2007"), date(2007, 12, 25));
        assert_eq!(parse_date("25.12.2007"), date(2007, 12, 25));
        assert_eq!(parse_date("12.25.2007"), date(2007, 12, 25));
    }

    #[test]
    fn out_of_range_parts_keep_only_the_year() {
        assert_eq!(parse_date("2007-13-01"), date(2007, 0, 0));
        assert_eq!(parse_date("2007-06-32"), date(2007, 6, 0));
        assert_eq!(parse_date("32.13.2007"), date(2007, 0, 0));
        assert_eq!(parse_date("2007-00-00"), date(2007, 0, 0));
    }

    #[test]
    fn iso_form_stops_where_the_tag_does() {
        assert_eq!(date(2007, 6, 12).iso().as_deref(), Some("2007-06-12"));
        assert_eq!(date(2007, 6, 0).iso().as_deref(), Some("2007-06"));
        assert_eq!(date(2007, 0, 0).iso(), None);
        assert_eq!(Date::default().iso(), None);
    }

    #[test]
    fn junk_yields_no_year() {
        for value in [
            "",
            "unknown",
            "no year here",
            "0000",
            "12.06.07",
            "123456",
            "3000",
        ] {
            assert_eq!(parse(value), 0, "{value:?}");
            assert_eq!(parse_date(value), Date::default(), "{value:?}");
        }
    }

    #[test]
    fn several_candidates_pick_by_order() {
        assert_eq!(parse("2007/2008"), 2007, "ISO order keeps the first");
        assert_eq!(parse("1999 remaster, 12.06.2007"), 1999);
        assert_eq!(
            parse("rec. 1999, 12.06.2007"),
            2007,
            "day-first keeps the last"
        );
        assert_eq!(parse_date("rec. 1999, 12.06.2007"), date(2007, 6, 12));
    }

    #[test]
    fn parts_come_only_from_groups_joined_to_the_year() {
        assert_eq!(parse_date("1999 remaster, 12.06.2007"), date(1999, 0, 0));
        assert_eq!(parse_date("2007-06-12, reissued 2008"), date(2007, 6, 12));
        assert_eq!(parse_date("12.06, released 2008"), date(2008, 0, 0));
        assert_eq!(parse_date("disc 2, 06.2007"), date(2007, 6, 0));
        assert_eq!(parse_date("12. 06. 2007"), date(2007, 6, 12));
    }

    #[test]
    fn a_date_and_its_year_in_one_value_keep_the_date() {
        assert_eq!(parse_date("1995-10-01; 1995"), date(1995, 10, 1));
    }

    #[test]
    fn the_fullest_original_date_wins_over_a_bare_year() {
        use lofty::tag::{ItemKey, ItemValue, Tag, TagItem, TagType};

        let mut tag = Tag::new(TagType::VorbisComments);
        for value in ["1995", "1995-10-01", "1995-10", "junk"] {
            tag.push(TagItem::new(
                ItemKey::OriginalReleaseDate,
                ItemValue::Text(value.into()),
            ));
        }
        assert_eq!(read_original(&tag), date(1995, 10, 1));

        let mut equals = Tag::new(TagType::VorbisComments);
        for value in ["1995", "1996"] {
            equals.push(TagItem::new(
                ItemKey::OriginalReleaseDate,
                ItemValue::Text(value.into()),
            ));
        }
        assert_eq!(
            read_original(&equals),
            date(1995, 0, 0),
            "the first of equals"
        );
        assert_eq!(
            read_original(&Tag::new(TagType::VorbisComments)),
            Date::default()
        );
    }
}
