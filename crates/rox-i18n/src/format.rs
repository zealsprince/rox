use std::cell::RefCell;
use std::sync::{OnceLock, RwLock};

use fixed_decimal::{Decimal, FloatPrecision};
use fluent_bundle::FluentValue;
use fluent_bundle::types::{FluentNumber, FluentNumberOptions};
use icu_calendar::{Date, Gregorian};
use icu_datetime::fieldsets::{E, M, MD, MDE, T, YMD, YMDT};
use icu_datetime::options::TimePrecision;
use icu_datetime::{DateTimeFormatter, FixedCalendarDateTimeFormatter, NoCalendarFormatter};
use icu_decimal::DecimalFormatter;
use icu_locale_core::Locale;
use icu_time::{DateTime, Time};
use intl_memoizer::concurrent::IntlLangMemoizer;

struct Formatters {
    number: DecimalFormatter,
    date: DateTimeFormatter<YMD>,
    month_day: DateTimeFormatter<MD>,
    weekday_month_day: DateTimeFormatter<MDE>,
    datetime: DateTimeFormatter<YMDT>,
    month: FixedCalendarDateTimeFormatter<Gregorian, M>,
    month_short: FixedCalendarDateTimeFormatter<Gregorian, M>,
    weekday: DateTimeFormatter<E>,
    hour: NoCalendarFormatter<T>,
    time: NoCalendarFormatter<T>,
}

static FORMATTERS: OnceLock<RwLock<Formatters>> = OnceLock::new();

thread_local! {
    static PINNED: RefCell<Option<Formatters>> = const { RefCell::new(None) };
}

fn build(id: &str) -> Formatters {
    let locale: Locale = id.parse().unwrap_or_else(|_| {
        log::error!("i18n: {id} is not a parseable locale, formatting from root data");
        Locale::UNKNOWN
    });
    Formatters {
        number: DecimalFormatter::try_new((&locale).into(), Default::default())
            .expect("decimal data is compiled in"),
        date: DateTimeFormatter::try_new((&locale).into(), YMD::medium())
            .expect("date data is compiled in"),
        month_day: DateTimeFormatter::try_new((&locale).into(), MD::medium())
            .expect("date data is compiled in"),
        weekday_month_day: DateTimeFormatter::try_new((&locale).into(), MDE::medium())
            .expect("date data is compiled in"),
        datetime: DateTimeFormatter::try_new((&locale).into(), YMDT::medium())
            .expect("datetime data is compiled in"),
        month: FixedCalendarDateTimeFormatter::try_new((&locale).into(), M::long())
            .expect("month data is compiled in"),
        month_short: FixedCalendarDateTimeFormatter::try_new((&locale).into(), M::medium())
            .expect("month data is compiled in"),
        weekday: DateTimeFormatter::try_new((&locale).into(), E::long())
            .expect("weekday data is compiled in"),
        hour: NoCalendarFormatter::try_new(
            (&locale).into(),
            T::short().with_time_precision(TimePrecision::Hour),
        )
        .expect("time data is compiled in"),
        time: NoCalendarFormatter::try_new(
            (&locale).into(),
            T::short().with_time_precision(TimePrecision::Minute),
        )
        .expect("time data is compiled in"),
    }
}

fn with<T>(f: impl FnOnce(&Formatters) -> T) -> T {
    PINNED.with_borrow(|pinned| match pinned {
        Some(formatters) => f(formatters),
        None => {
            let lock = FORMATTERS.get_or_init(|| RwLock::new(build(crate::locale())));
            f(&lock.read().unwrap())
        }
    })
}

pub(crate) fn retarget(id: &str) {
    let lock = FORMATTERS.get_or_init(|| RwLock::new(build(id)));
    *lock.write().unwrap() = build(id);
}

pub(crate) fn pin_thread(id: &str) {
    let formatters = build(id);
    PINNED.with_borrow_mut(|pinned| *pinned = Some(formatters));
}

pub fn format_int(n: i64) -> String {
    with(|f| f.number.format(&Decimal::from(n)).to_string())
}

pub fn format_float(value: f64, max_frac: u8) -> String {
    let decimal = Decimal::try_from_f64(value, FloatPrecision::Magnitude(-i16::from(max_frac)))
        .unwrap_or_else(|_| Decimal::from(0));
    with(|f| f.number.format(&decimal).to_string())
}

pub fn format_date(year: i32, month: u8, day: u8) -> String {
    let Ok(date) = Date::try_new_iso(year, month, day) else {
        return format!("{year}-{month:02}-{day:02}");
    };
    with(|f| f.date.format(&date).to_string())
}

/// A day of the year without its year: "May 10".
pub fn format_month_day(year: i32, month: u8, day: u8) -> String {
    let Ok(date) = Date::try_new_iso(year, month, day) else {
        return format!("{month:02}-{day:02}");
    };
    with(|f| f.month_day.format(&date).to_string())
}

/// A day of the year with its weekday and without its year: "Sun, May 10".
pub fn format_weekday_month_day(year: i32, month: u8, day: u8) -> String {
    let Ok(date) = Date::try_new_iso(year, month, day) else {
        return format!("{month:02}-{day:02}");
    };
    with(|f| f.weekday_month_day.format(&date).to_string())
}

/// A month's name standing alone, `month` 1 to 12: "March".
pub fn format_month(month: u8) -> String {
    let Ok(date) = Date::try_new_gregorian(2001, month, 1) else {
        return month.to_string();
    };
    with(|f| f.month.format(&date).to_string())
}

/// A month's short name standing alone, `month` 1 to 12: "Mar".
pub fn format_month_short(month: u8) -> String {
    let Ok(date) = Date::try_new_gregorian(2001, month, 1) else {
        return month.to_string();
    };
    with(|f| f.month_short.format(&date).to_string())
}

/// A weekday's name standing alone, `weekday` 0 for Monday to 6 for Sunday: "Thursday".
pub fn format_weekday(weekday: u8) -> String {
    // January 1 2001 was a Monday.
    let Ok(date) = Date::try_new_iso(2001, 1, 1 + weekday.min(6)) else {
        return weekday.to_string();
    };
    with(|f| f.weekday.format(&date).to_string())
}

/// An hour of the day on the locale's clock, `hour` 0 to 23: "9 PM" or "21".
pub fn format_hour(hour: u8) -> String {
    let Ok(time) = Time::try_new(hour, 0, 0, 0) else {
        return hour.to_string();
    };
    with(|f| f.hour.format(&time).to_string())
}

/// A time of day to the minute on the locale's clock: "9:30 PM" or "21:30".
pub fn format_time(hour: u8, minute: u8) -> String {
    let Ok(time) = Time::try_new(hour, minute, 0, 0) else {
        return format!("{hour:02}:{minute:02}");
    };
    with(|f| f.time.format(&time).to_string())
}

pub fn format_datetime(year: i32, month: u8, day: u8, hour: u8, minute: u8) -> String {
    format_datetime_seconds(year, month, day, hour, minute, 0)
}

pub fn format_datetime_seconds(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
) -> String {
    let (Ok(date), Ok(time)) = (
        Date::try_new_iso(year, month, day),
        Time::try_new(hour, minute, second, 0),
    ) else {
        return format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}");
    };
    with(|f| f.datetime.format(&DateTime { date, time }).to_string())
}

pub fn format_unit(value: f64, max_frac: u8, symbol: &str) -> String {
    format!("{} {symbol}", format_float(value, max_frac))
}

pub fn format_hz(value: f64, max_frac: u8) -> String {
    format_unit(value, max_frac, &crate::t!("unit-hz"))
}

pub fn format_khz(value: f64, max_frac: u8) -> String {
    format_unit(value, max_frac, &crate::t!("unit-khz"))
}

pub fn format_percent(value: f64) -> String {
    crate::t!("unit-percent", value = value).to_string()
}

pub fn format_iso_date(text: &str) -> String {
    let parts: Vec<&str> = text.trim().split('-').collect();
    let [year, month, day] = parts[..] else {
        return text.to_string();
    };
    let (Ok(year), Ok(month), Ok(day)) =
        (year.parse::<i32>(), month.parse::<u8>(), day.parse::<u8>())
    else {
        return text.to_string();
    };
    format_date(year, month, day)
}

/// A count with a fraction, for a message that takes `$count`: it prints with at most
/// `max_frac` decimals and still picks the plural its language gives that number.
pub fn fraction(value: f64, max_frac: u8) -> FluentValue<'static> {
    let options = FluentNumberOptions {
        maximum_fraction_digits: Some(usize::from(max_frac)),
        ..Default::default()
    };
    FluentValue::Number(FluentNumber::new(value, options))
}

pub(crate) fn fluent_number(
    value: &FluentValue<'_>,
    _memoizer: &IntlLangMemoizer,
) -> Option<String> {
    let FluentValue::Number(number) = value else {
        return None;
    };
    if let Some(max) = number.options.maximum_fraction_digits {
        return Some(format_float(number.value, max.min(u8::MAX as usize) as u8));
    }
    if number.value.fract() == 0.0 && number.value.abs() < 1e15 {
        Some(format_int(number.value as i64))
    } else {
        Some(format_float(number.value, 2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouping_follows_locale() {
        crate::pin_thread_locale("de");
        assert_eq!(format_int(12345), "12.345");
        crate::pin_thread_locale("en-CA");
        assert_eq!(format_int(12345), "12,345");
    }

    #[test]
    fn units_localize_the_number_and_leave_the_symbol() {
        crate::pin_thread_locale("de");
        assert_eq!(format_unit(44.1, 1, "kHz"), "44,1 kHz");
        crate::pin_thread_locale("en-CA");
        assert_eq!(format_unit(44.1, 1, "kHz"), "44.1 kHz");
    }

    #[test]
    #[cfg(not(feature = "verified-languages"))]
    fn hertz_takes_the_locales_symbol() {
        crate::pin_thread_locale("ru");
        assert_eq!(format_hz(120.0, 0), "120 Гц");
        assert_eq!(format_khz(1.5, 1), "1,5 кГц");
        crate::pin_thread_locale("en-CA");
        assert_eq!(format_khz(1.5, 1), "1.5 kHz");
    }

    #[test]
    #[cfg(not(feature = "verified-languages"))]
    fn percent_placement_is_the_locales_call() {
        crate::pin_thread_locale("fr");
        assert_eq!(format_percent(50.0), "50 %");
        crate::pin_thread_locale("en-CA");
        assert_eq!(format_percent(50.0), "50%");
    }

    #[test]
    fn iso_dates_render_in_the_locale() {
        crate::pin_thread_locale("en-CA");
        assert_eq!(format_iso_date("2026-01-02"), format_date(2026, 1, 2));
    }

    #[test]
    fn hand_typed_dates_pass_through_untouched() {
        crate::pin_thread_locale("en-CA");
        assert_eq!(format_iso_date("spring 2019"), "spring 2019");
        assert_eq!(format_iso_date(""), "");
        assert_eq!(format_iso_date("2026-13-45"), "2026-13-45");
    }

    #[test]
    fn dates_follow_locale() {
        crate::pin_thread_locale("de");
        let de = format_date(2026, 8, 25);
        crate::pin_thread_locale("en-CA");
        let en = format_date(2026, 8, 25);
        assert_ne!(de, en);
        assert!(en.contains("2026"));
    }

    #[test]
    fn months_weekdays_and_hours_take_the_locales_names() {
        crate::pin_thread_locale("en-CA");
        assert_eq!(format_month(3), "March");
        assert!(format_month_short(3).starts_with("Mar"));
        assert!(format_month_short(3).len() < "March".len());
        assert_eq!(format_weekday(0), "Monday");
        assert_eq!(format_weekday(3), "Thursday");
        assert!(format_hour(21).contains('9'), "{}", format_hour(21));
        assert!(format_time(21, 30).contains("9:30"));

        crate::pin_thread_locale("de");
        assert_eq!(format_month(3), "März");
        assert_eq!(format_weekday(6), "Sonntag");
        assert!(format_hour(21).contains("21"), "{}", format_hour(21));
        assert_eq!(format_time(21, 30), "21:30");
    }

    #[test]
    fn a_day_of_the_year_reads_without_its_year() {
        crate::pin_thread_locale("en-CA");
        assert_eq!(format_month_day(2020, 5, 10), "May 10");
        assert_eq!(format_weekday_month_day(2020, 5, 10), "Sun, May 10");

        for locale in crate::LOCALES.iter().map(|loc| loc.id) {
            crate::pin_thread_locale(locale);
            let day = format_month_day(2020, 5, 10);
            assert!(
                !day.contains("2020") && day.contains("10"),
                "{locale}: {day}"
            );
            assert!(format_weekday_month_day(2020, 5, 10).len() > day.len());
        }
        crate::pin_thread_locale("en-CA");
    }
}
