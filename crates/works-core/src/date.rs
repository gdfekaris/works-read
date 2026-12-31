//! Calendar dates and moments in time, written out by hand so the core
//! needs no date library.

use std::fmt;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::text::Why;

/// A calendar date in the Gregorian calendar, years 1 to 9999.
///
/// Stored as `YYYY-MM-DD` text, which sorts in date order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Date {
    // Field order matters: the derived ordering compares year, then
    // month, then day.
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    pub const MIN: Self = Self {
        year: 1,
        month: 1,
        day: 1,
    };
    pub const MAX: Self = Self {
        year: 9999,
        month: 12,
        day: 31,
    };

    pub fn new(year: u16, month: u8, day: u8) -> Result<Self, Why> {
        if !(1..=9999).contains(&year)
            || !(1..=12).contains(&month)
            || day == 0
            || day > days_in_month(year, month)
        {
            return Err(Why::NoSuchDate);
        }
        Ok(Self { year, month, day })
    }

    pub fn year(self) -> Year {
        Year(self.year)
    }

    pub fn month(self) -> u8 {
        self.month
    }

    pub fn day(self) -> u8 {
        self.day
    }

    /// The date `days` days later (or earlier, if negative), or `None`
    /// if that falls outside years 1 to 9999.
    pub fn add_days(self, days: i64) -> Option<Self> {
        from_day_number(self.day_number().checked_add(days)?)
    }

    /// Days since 1970-01-01.
    fn day_number(self) -> i64 {
        // The usual era-based method: the year is taken to start in
        // March so the leap day falls at its end, then counted in
        // 400-year eras.
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let m = i64::from(self.month);
        let d = i64::from(self.day);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }
}

fn from_day_number(days: i64) -> Option<Date> {
    // Checked first so the arithmetic below cannot overflow.
    if !(Date::MIN.day_number()..=Date::MAX.day_number()).contains(&days) {
        return None;
    }
    // The inverse of day_number.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    Date::new(
        u16::try_from(year).ok()?,
        u8::try_from(month).ok()?,
        u8::try_from(day).ok()?,
    )
    .ok()
}

fn is_leap_year(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The number written in `digits`, or nothing if any is not an ASCII
/// digit.
fn number(digits: &[u8]) -> Option<u16> {
    digits.iter().try_fold(0u16, |n, c| {
        c.is_ascii_digit()
            .then(|| n.checked_mul(10)?.checked_add(u16::from(c - b'0')))?
    })
}

impl FromStr for Date {
    type Err = Why;

    fn from_str(s: &str) -> Result<Self, Why> {
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return Err(Why::DateFormat);
        }
        let part = |range: std::ops::Range<usize>| number(&b[range]).ok_or(Why::DateFormat);
        let month = u8::try_from(part(5..7)?).map_err(|_| Why::NoSuchDate)?;
        let day = u8::try_from(part(8..10)?).map_err(|_| Why::NoSuchDate)?;
        Self::new(part(0..4)?, month, day)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl TryFrom<String> for Date {
    type Error = Why;

    fn try_from(text: String) -> Result<Self, Why> {
        text.parse()
    }
}

impl From<Date> for String {
    fn from(date: Date) -> String {
        date.to_string()
    }
}

/// When something was published, as exactly as is known: a year, a
/// year and month, or a full date. A book has a year; a magazine issue
/// a month or a day.
///
/// Stored as `YYYY`, `YYYY-MM`, or `YYYY-MM-DD`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PartialDate {
    year: u16,
    month: Option<u8>,
    day: Option<u8>,
}

impl PartialDate {
    pub fn in_year(year: Year) -> Self {
        Self {
            year: year.0,
            month: None,
            day: None,
        }
    }

    pub fn year(self) -> Year {
        Year(self.year)
    }

    pub fn month(self) -> Option<u8> {
        self.month
    }

    /// The day of the month, present only when the month is.
    pub fn day(self) -> Option<u8> {
        self.day
    }
}

impl From<Date> for PartialDate {
    fn from(date: Date) -> Self {
        Self {
            year: date.year,
            month: Some(date.month),
            day: Some(date.day),
        }
    }
}

impl FromStr for PartialDate {
    type Err = Why;

    fn from_str(s: &str) -> Result<Self, Why> {
        let b = s.as_bytes();
        match b.len() {
            4 => {
                let year = number(b).ok_or(Why::PartialDateFormat)?;
                let year = Year::new(i64::from(year)).map_err(|_| Why::NoSuchDate)?;
                Ok(Self::in_year(year))
            }
            7 if b[4] == b'-' => {
                // The first of the month exists whenever the month does.
                let first: Date = format!("{s}-01").parse().map_err(|why| match why {
                    Why::DateFormat => Why::PartialDateFormat,
                    other => other,
                })?;
                Ok(Self {
                    year: first.year,
                    month: Some(first.month),
                    day: None,
                })
            }
            10 => s.parse::<Date>().map(Self::from).map_err(|why| match why {
                Why::DateFormat => Why::PartialDateFormat,
                other => other,
            }),
            _ => Err(Why::PartialDateFormat),
        }
    }
}

impl fmt::Display for PartialDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}", self.year)?;
        if let Some(month) = self.month {
            write!(f, "-{month:02}")?;
        }
        if let Some(day) = self.day {
            write!(f, "-{day:02}")?;
        }
        Ok(())
    }
}

impl TryFrom<String> for PartialDate {
    type Error = Why;

    fn try_from(text: String) -> Result<Self, Why> {
        text.parse()
    }
}

impl From<PartialDate> for String {
    fn from(date: PartialDate) -> String {
        date.to_string()
    }
}

/// When a work first appeared, for one published again later: a
/// year, or as much as the owner records of a longer history, such as
/// "1964-66" for a serial or "1943, 1963" for a revised text.
///
/// Always begins with a four-digit year, and holds nothing but years,
/// hyphens or dashes between them, and commas.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct FirstPublished(String);

impl FirstPublished {
    pub fn in_year(year: Year) -> Self {
        Self(format!("{:04}", year.0))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The year it first appeared.
    pub fn first_year(&self) -> Year {
        // The text was checked to begin with a valid year.
        Year(number(&self.0.as_bytes()[..4]).unwrap_or(1))
    }
}

impl FromStr for FirstPublished {
    type Err = Why;

    fn from_str(s: &str) -> Result<Self, Why> {
        // Each stretch between commas is a year, or a year, a hyphen
        // or dash, and one to four more digits.
        let span = |text: &str| {
            let (from, to) = match text.split_once(['-', '–']) {
                Some((from, to)) => (from, Some(to)),
                None => (text, None),
            };
            let year = from.len() == 4
                && number(from.as_bytes()).is_some_and(|y| Year::new(i64::from(y)).is_ok());
            let rest = to.is_none_or(|to| {
                (1..=4).contains(&to.len()) && to.bytes().all(|b| b.is_ascii_digit())
            });
            year && rest
        };
        if s.len() <= 60 && s.split(", ").all(span) {
            Ok(Self(s.to_owned()))
        } else {
            Err(Why::FirstPublishedFormat)
        }
    }
}

impl TryFrom<String> for FirstPublished {
    type Error = Why;

    fn try_from(text: String) -> Result<Self, Why> {
        text.parse()
    }
}

impl From<FirstPublished> for String {
    fn from(years: FirstPublished) -> String {
        years.0
    }
}

impl fmt::Display for FirstPublished {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A year: of publication, or the one a work was finished in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct Year(u16);

impl Year {
    pub fn new(year: i64) -> Result<Self, Why> {
        match u16::try_from(year) {
            Ok(y) if (1..=9999).contains(&y) => Ok(Self(y)),
            _ => Err(Why::OutOfRange { min: 1, max: 9999 }),
        }
    }

    pub fn get(self) -> u16 {
        self.0
    }
}

impl TryFrom<u16> for Year {
    type Error = Why;

    fn try_from(year: u16) -> Result<Self, Why> {
        Self::new(i64::from(year))
    }
}

impl From<Year> for u16 {
    fn from(year: Year) -> u16 {
        year.0
    }
}

impl fmt::Display for Year {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// A moment, to the second, in UTC. Stored as `YYYY-MM-DDTHH:MM:SSZ`
/// text, which sorts in time order.
///
/// The core never reads the clock: whoever calls it passes the time in,
/// so everything that stamps a record can be tested.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Timestamp {
    date: Date,
    seconds_in_day: u32,
}

impl Timestamp {
    /// The moment `seconds` after the start of 1970, or nothing if it
    /// falls outside years 1 to 9999.
    pub fn from_unix(seconds: i64) -> Option<Self> {
        let date = from_day_number(seconds.div_euclid(86_400))?;
        let seconds_in_day = u32::try_from(seconds.rem_euclid(86_400)).ok()?;
        Some(Self {
            date,
            seconds_in_day,
        })
    }

    /// The moment a system clock reading stands for. A clock set before
    /// 1970 or absurdly far ahead reads as the start of 1970, which is
    /// plainly wrong on sight and harms nothing.
    pub fn from_system(time: SystemTime) -> Self {
        let seconds = time
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_secs()).ok());
        seconds.and_then(Self::from_unix).unwrap_or(Self {
            date: Date {
                year: 1970,
                month: 1,
                day: 1,
            },
            seconds_in_day: 0,
        })
    }

    /// The UTC date this moment falls on.
    pub fn date(self) -> Date {
        self.date
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = self.seconds_in_day;
        write!(
            f,
            "{}T{:02}:{:02}:{:02}Z",
            self.date,
            s / 3600,
            s % 3600 / 60,
            s % 60
        )
    }
}

impl FromStr for Timestamp {
    type Err = Why;

    fn from_str(s: &str) -> Result<Self, Why> {
        let b = s.as_bytes();
        if b.len() != 20
            || !s.is_ascii()
            || b[10] != b'T'
            || b[13] != b':'
            || b[16] != b':'
            || b[19] != b'Z'
        {
            return Err(Why::TimeFormat);
        }
        let date: Date = s[..10].parse().map_err(|_| Why::TimeFormat)?;
        let part = |range: std::ops::Range<usize>, limit: u16| {
            number(&b[range])
                .filter(|n| *n < limit)
                .map(u32::from)
                .ok_or(Why::TimeFormat)
        };
        let seconds_in_day = part(11..13, 24)? * 3600 + part(14..16, 60)? * 60 + part(17..19, 60)?;
        Ok(Self {
            date,
            seconds_in_day,
        })
    }
}

impl TryFrom<String> for Timestamp {
    type Error = Why;

    fn try_from(text: String) -> Result<Self, Why> {
        text.parse()
    }
}

impl From<Timestamp> for String {
    fn from(time: Timestamp) -> String {
        time.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(s: &str) -> Date {
        s.parse().unwrap()
    }

    #[test]
    fn parses_and_displays() {
        assert_eq!(date("1985-07-04").to_string(), "1985-07-04");
        assert_eq!(date("0001-01-01"), Date::MIN);
        assert_eq!(date("9999-12-31"), Date::MAX);
        assert_eq!(date("2026-12-30").year(), Year::new(2026).unwrap());
    }

    #[test]
    fn rejects_malformed_text() {
        for s in [
            "",
            "1985-7-04",
            "1985/07/04",
            "85-07-04",
            "1985-07-04 ",
            "+985-07-04",
            "１９８５-07-04",
            "1985-07-0é",
        ] {
            assert_eq!(s.parse::<Date>(), Err(Why::DateFormat), "{s:?}");
        }
    }

    #[test]
    fn rejects_dates_that_do_not_exist() {
        for s in [
            "0000-01-01",
            "1985-00-10",
            "1985-13-01",
            "1985-04-31",
            "2023-02-29",
            "1900-02-29",
            "1985-01-00",
        ] {
            assert_eq!(s.parse::<Date>(), Err(Why::NoSuchDate), "{s:?}");
        }
        assert!("2024-02-29".parse::<Date>().is_ok());
        assert!("2000-02-29".parse::<Date>().is_ok());
    }

    #[test]
    fn day_counts_are_right() {
        assert_eq!(date("1970-01-01").day_number(), 0);
        assert_eq!(date("2000-03-01").day_number(), 11_017);
        assert_eq!(date("2026-03-01").add_days(-1), Some(date("2026-02-28")));
        assert_eq!(date("2024-12-31").add_days(1), Some(date("2025-01-01")));
        assert_eq!(Date::MAX.add_days(1), None);
        assert_eq!(Date::MIN.add_days(-1), None);
        assert_eq!(Date::MIN.add_days(i64::MAX), None);
    }

    #[test]
    fn every_day_number_round_trips() {
        // Every day of eight centuries, which covers each kind of
        // century and leap year several times over.
        let mut previous = date("1599-12-31");
        for n in date("1600-01-01").day_number()..=date("2400-12-31").day_number() {
            let d = from_day_number(n).unwrap();
            assert_eq!(d.day_number(), n);
            assert_eq!(d.to_string().parse::<Date>(), Ok(d));
            assert!(d > previous);
            previous = d;
        }
    }

    #[test]
    fn a_date_may_be_known_only_in_part() {
        for text in ["2016", "2016-05", "2016-05-05", "0001", "9999-12-31"] {
            let parsed: PartialDate = text.parse().unwrap();
            assert_eq!(parsed.to_string(), text);
        }
        let month: PartialDate = "2014-09".parse().unwrap();
        assert_eq!(
            (month.year().get(), month.month(), month.day()),
            (2014, Some(9), None)
        );
        let full = PartialDate::from(date("2015-05-05"));
        assert_eq!((full.month(), full.day()), (Some(5), Some(5)));
        assert_eq!(
            PartialDate::in_year(Year::new(1813).unwrap()).to_string(),
            "1813"
        );
        // A year sorts before its months, and a month before its days.
        let order = ["2015", "2015-05", "2015-05-05", "2015-06", "2016"];
        let mut parsed: Vec<PartialDate> = order.iter().rev().map(|t| t.parse().unwrap()).collect();
        parsed.sort();
        assert_eq!(
            parsed.iter().map(ToString::to_string).collect::<Vec<_>>(),
            order
        );
    }

    #[test]
    fn a_partial_date_that_is_malformed_or_impossible_is_refused() {
        for text in [
            "",
            "16",
            "2016-",
            "2016-5",
            "2016/05",
            "201605",
            "2016-05-5",
            "May 2016",
            "２０１６",
            "2016-05-05T",
        ] {
            assert_eq!(
                text.parse::<PartialDate>(),
                Err(Why::PartialDateFormat),
                "{text:?}"
            );
        }
        for text in ["0000", "2016-00", "2016-13", "2016-02-30"] {
            assert_eq!(
                text.parse::<PartialDate>(),
                Err(Why::NoSuchDate),
                "{text:?}"
            );
        }
        assert!(serde_json::from_str::<PartialDate>("\"2016-05\"").is_ok());
        assert!(serde_json::from_str::<PartialDate>("2016").is_err());
    }

    #[test]
    fn a_first_publication_is_a_year_or_a_short_history_of_years() {
        for text in [
            "1813",
            "1964-66",
            "2011-2013",
            "2000-5",
            "1943, 1963",
            "1938–1940",
            "1999, 2001-03, 2010",
        ] {
            let parsed: FirstPublished = text.parse().unwrap();
            assert_eq!(parsed.to_string(), text);
        }
        let serial: FirstPublished = "1964-66".parse().unwrap();
        assert_eq!(serial.first_year().get(), 1964);
        assert_eq!(
            FirstPublished::in_year(Year::new(1813).unwrap()).as_str(),
            "1813"
        );
        for text in [
            "",
            "813",
            "18133",
            "1964-",
            "1964-66777",
            "1964 - 66",
            "c. 1600",
            "1943,1963",
            "1943, ",
            "0000",
            "about 1900",
            "１９６４",
        ] {
            assert_eq!(
                text.parse::<FirstPublished>(),
                Err(Why::FirstPublishedFormat),
                "{text:?}"
            );
        }
        assert!(serde_json::from_str::<FirstPublished>("\"1964-66\"").is_ok());
        assert!(serde_json::from_str::<FirstPublished>("1964").is_err());
    }

    #[test]
    fn years_have_bounds() {
        assert!(Year::new(0).is_err());
        assert!(Year::new(10_000).is_err());
        assert!(Year::new(-5).is_err());
        assert_eq!(Year::new(2014).unwrap().get(), 2014);
        assert!(serde_json::from_str::<Year>("0").is_err());
        assert!(serde_json::from_str::<Year>("2014").is_ok());
    }

    #[test]
    fn moments_are_right_across_leap_years_and_centuries() {
        for (seconds, expected) in [
            (0, "1970-01-01T00:00:00Z"),
            (-1, "1969-12-31T23:59:59Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (951_868_800, "2000-03-01T00:00:00Z"),
            (1_709_251_199, "2024-02-29T23:59:59Z"),
            (1_735_689_600, "2025-01-01T00:00:00Z"),
            (1_798_639_509, "2026-12-30T14:05:09Z"),
            (4_107_542_400, "2100-03-01T00:00:00Z"),
        ] {
            let moment = Timestamp::from_unix(seconds).unwrap();
            assert_eq!(moment.to_string(), expected);
            assert_eq!(expected.parse::<Timestamp>(), Ok(moment));
        }
        assert!(Timestamp::from_unix(i64::MAX).is_none());
    }

    #[test]
    fn moments_sort_as_their_text_does() {
        let a = Timestamp::from_unix(1_798_639_509).unwrap();
        let b = Timestamp::from_unix(1_798_639_510).unwrap();
        let c = Timestamp::from_unix(1_798_725_600).unwrap();
        assert!(a < b && b < c);
        assert!(a.to_string() < b.to_string() && b.to_string() < c.to_string());
        assert_eq!(c.date(), date("2026-12-31"));
    }

    #[test]
    fn malformed_moments_are_refused() {
        for s in [
            "",
            "2026-12-30",
            "2026-12-30 14:05:09Z",
            "2026-12-30T24:00:00Z",
            "2026-12-30T14:60:09Z",
            "2026-12-30T14:05:60Z",
            "2026-12-30T14:05:09+",
            "2026-02-30T14:05:09Z",
            "2026-12-30T14:05:0éZ",
        ] {
            assert_eq!(s.parse::<Timestamp>(), Err(Why::TimeFormat), "{s:?}");
        }
    }

    #[test]
    fn a_clock_before_1970_reads_as_its_start() {
        let early = UNIX_EPOCH - std::time::Duration::from_secs(5);
        assert_eq!(
            Timestamp::from_system(early).to_string(),
            "1970-01-01T00:00:00Z"
        );
    }
}
