use super::{Cut, Order, RATING_SCALE, UNKNOWN, Units, offers};
use crate::projection::{Projection, SortKey};
use crate::{rating, sort};

/// What a jump rail reads at one of its marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The first letter of a sort name, or "#" for a name that starts with none.
    Letter(String),
    Year(u16),
    /// A decade, by its first year.
    Decade(u16),
    /// A month, 1 to 12, of the year the nearest year mark before it names.
    Month(u8),
    /// A whole number of stars, 1 to 5.
    Stars(u8),
    Unrated,
    /// The things with no value under the key the rail goes by.
    Unknown,
}

/// The most years a rail marks one by one. A longer span is marked by decade.
const MOST_YEARS: usize = 30;

/// The most years of dates added, changed or played a rail marks by month.
const MONTHS_WITHIN: usize = 2;

impl Units {
    /// The marks of a jump rail over tiles in `order`, `units` being the tiles' units as
    /// they run: each mark with the place of its first tile. Names are marked by initial,
    /// release dates by year, the dates a thing was added, changed or played by year or month, and
    /// ratings by star. `local` gives the year and the month, 1 to 12, of unix seconds in
    /// the zone dates are shown in.
    ///
    /// An order led by a count or a length has no marks, since neither has a scale a rail
    /// could name.
    pub fn marks(
        &self,
        p: &Projection,
        order: &Order,
        units: impl Iterator<Item = u32>,
        local: impl Fn(i64) -> (u16, u8),
    ) -> Vec<(Mark, usize)> {
        let Some(key) = self.leading(order) else {
            return Vec::new();
        };

        match key {
            SortKey::Year => years(units.map(|unit| {
                let date = self.date[unit as usize];

                (date != UNKNOWN).then_some((date >> 16) as u16)
            })),

            key if self.names_by(key) || (self.cut, key) == (Cut::Album, SortKey::AlbumArtist) => {
                letters(units.map(|unit| self.sort_name(p, key, unit)))
            }

            SortKey::Added => times(units.map(|unit| {
                let at = self.added[unit as usize];

                (at > 0).then(|| local(at))
            })),

            SortKey::LastPlayed | SortKey::Modified | SortKey::Intake => {
                let Some(latest) = self.column(p, key) else {
                    return Vec::new();
                };

                times(units.map(|unit| {
                    let at = latest[unit as usize];

                    (at != UNKNOWN).then(|| local(at as i64))
                }))
            }

            SortKey::Rating => {
                let Some(rated) = self.column(p, key) else {
                    return Vec::new();
                };

                stars(units.map(|unit| {
                    let mean = rated[unit as usize];

                    (mean != UNKNOWN).then(|| (mean as f32 / RATING_SCALE as f32).round() as u8)
                }))
            }

            SortKey::Extra(tag) => letters(units.map(|unit| {
                self.tagged(p, tag, unit)
                    .map_or("", |row| p.extra(tag, row))
            })),

            _ => Vec::new(),
        }
    }

    /// The key the units run by under `order`: its first sort on a key the cut has, as a
    /// sort on any other is skipped.
    fn leading(&self, order: &Order) -> Option<SortKey> {
        let kind = self.kind();

        order
            .sorts()
            .iter()
            .map(|sort| sort.key)
            .find(|&key| offers(kind, key))
            .or_else(|| Some(Order::default().leading(kind)?.key))
    }

    /// The name a unit sorts by under `key`, which for an album is its artist's or its own.
    fn sort_name<'a>(&'a self, p: &'a Projection, key: SortKey, unit: u32) -> &'a str {
        let held = self.key(unit);

        match (self.cut, key) {
            (Cut::Album, SortKey::AlbumArtist) => p.album_artists.sort_key((held >> 32) as usize),

            (Cut::Album, _) => p.albums.sort_key(held as u32 as usize),

            (Cut::Artist | Cut::ArtistHeading, _) => p.album_artists.sort_key(held as usize),

            (Cut::TrackArtist, _) => p.artists.sort_key(held as usize),

            _ => self.name(p, unit),
        }
    }
}

/// Each mark where it starts, a run of tiles under one mark counting once.
fn runs(marks: impl Iterator<Item = Mark>) -> Vec<(Mark, usize)> {
    let mut rail: Vec<(Mark, usize)> = Vec::new();

    for (ix, mark) in marks.enumerate() {
        if rail.last().map(|(last, _)| last) != Some(&mark) {
            rail.push((mark, ix));
        }
    }

    rail
}

/// A tile with no name opens the rail under "#" when it comes first, and anywhere else
/// falls under the letter before it.
fn letters<'a>(names: impl Iterator<Item = &'a str>) -> Vec<(Mark, usize)> {
    let mut rail: Vec<(Mark, usize)> = Vec::new();

    for (ix, name) in names.enumerate() {
        if name.is_empty() && !rail.is_empty() {
            continue;
        }

        let letter = Mark::Letter(sort::initial(name));
        if rail.last().map(|(last, _)| last) != Some(&letter) {
            rail.push((letter, ix));
        }
    }

    rail
}

fn years(years: impl Iterator<Item = Option<u16>>) -> Vec<(Mark, usize)> {
    let years: Vec<Option<u16>> = years.collect();
    let by =
        |mark: fn(u16) -> Mark| runs(years.iter().map(|&year| year.map_or(Mark::Unknown, mark)));

    let rail = by(Mark::Year);
    let dated = rail.iter().filter(|(mark, _)| *mark != Mark::Unknown);
    if dated.count() <= MOST_YEARS {
        return rail;
    }

    by(|year| Mark::Decade(year - year % 10))
}

/// Dates within a couple of years are marked by month, each year's first month under the
/// year itself, so the rail reads as a ruler: 2024, 11, 10, 2023, 12.
fn times(times: impl Iterator<Item = Option<(u16, u8)>>) -> Vec<(Mark, usize)> {
    let times: Vec<Option<(u16, u8)>> = times.collect();

    let mut spanned: Vec<u16> = times.iter().flatten().map(|&(year, _)| year).collect();
    spanned.dedup();
    if spanned.len() > MONTHS_WITHIN {
        return years(times.into_iter().map(|at| at.map(|(year, _)| year)));
    }

    let mut rail = Vec::new();
    let mut last: Option<Option<(u16, u8)>> = None;

    for (ix, at) in times.into_iter().enumerate() {
        if last == Some(at) {
            continue;
        }

        let mark = match (at, last.flatten()) {
            (None, _) => Mark::Unknown,

            (Some((year, month)), Some((before, _))) if before == year => Mark::Month(month),

            (Some((year, _)), _) => Mark::Year(year),
        };
        rail.push((mark, ix));
        last = Some(at);
    }

    rail
}

fn stars(ratings: impl Iterator<Item = Option<u8>>) -> Vec<(Mark, usize)> {
    runs(ratings.map(|rating| match rating {
        Some(rating) => Mark::Stars(rating::stars(rating)),

        None => Mark::Unrated,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter(letter: &str) -> Mark {
        Mark::Letter(letter.into())
    }

    #[test]
    fn names_are_marked_by_initial_where_each_starts() {
        assert_eq!(
            letters(["", "10cc", "abba", "air", "beck", "", "élan"].into_iter()),
            [
                (letter("#"), 0),
                (letter("A"), 2),
                (letter("B"), 4),
                (letter("É"), 6)
            ],
            "a nameless tile after the first falls under the letter before it"
        );

        assert_eq!(
            letters(["zz top", "yes", "abba"].into_iter()),
            [(letter("Z"), 0), (letter("Y"), 1), (letter("A"), 2)],
            "the marks run the way the tiles do"
        );
    }

    #[test]
    fn dates_are_marked_by_year_with_the_undated_last() {
        let dated = [Some(2020), Some(2020), Some(2019), Some(1999), None, None];

        assert_eq!(
            years(dated.into_iter()),
            [
                (Mark::Year(2020), 0),
                (Mark::Year(2019), 2),
                (Mark::Year(1999), 3),
                (Mark::Unknown, 4)
            ]
        );
    }

    #[test]
    fn more_years_than_a_rail_holds_are_marked_by_decade() {
        let span = (1960..=2025).map(Some).chain([None]);
        let rail = years(span);

        assert_eq!(rail.len(), 8, "seven decades and the undated");
        assert_eq!(rail[0], (Mark::Decade(1960), 0));
        assert_eq!(rail[1], (Mark::Decade(1970), 10));
        assert_eq!(rail[6], (Mark::Decade(2020), 60));
        assert_eq!(rail[7], (Mark::Unknown, 66));

        let held = years((1996..=2025).map(Some).chain([None]));
        assert_eq!(held.len(), MOST_YEARS + 1, "thirty years and the undated");
        assert_eq!(held[0], (Mark::Year(1996), 0));
    }

    #[test]
    fn times_within_two_years_are_marked_by_month_under_each_year() {
        let added = [
            Some((2024, 11)),
            Some((2024, 11)),
            Some((2024, 10)),
            Some((2023, 12)),
            Some((2023, 2)),
            None,
        ];

        assert_eq!(
            times(added.into_iter()),
            [
                (Mark::Year(2024), 0),
                (Mark::Month(10), 2),
                (Mark::Year(2023), 3),
                (Mark::Month(2), 4),
                (Mark::Unknown, 5)
            ]
        );
    }

    #[test]
    fn times_over_more_years_are_marked_by_year() {
        let added = [
            Some((2021, 3)),
            Some((2022, 1)),
            Some((2022, 9)),
            Some((2024, 5)),
        ];

        assert_eq!(
            times(added.into_iter()),
            [
                (Mark::Year(2021), 0),
                (Mark::Year(2022), 1),
                (Mark::Year(2024), 3)
            ]
        );
    }

    #[test]
    fn ratings_are_marked_by_whole_stars_with_the_unrated_last() {
        let rated = [Some(100), Some(92), Some(80), Some(45), Some(10), None];

        assert_eq!(
            stars(rated.into_iter()),
            [
                (Mark::Stars(5), 0),
                (Mark::Stars(4), 2),
                (Mark::Stars(3), 3),
                (Mark::Stars(1), 4),
                (Mark::Unrated, 5)
            ]
        );
    }
}
