//! Dates as a citation prints them: day, month, year, with the longer
//! month names abbreviated.

use crate::{Date, PartialDate};

/// The handbook's abbreviations. May, June, and July are never
/// shortened.
const MONTHS: [&str; 12] = [
    "Jan.", "Feb.", "Mar.", "Apr.", "May", "June", "July", "Aug.", "Sept.", "Oct.", "Nov.", "Dec.",
];

fn month(number: u8) -> &'static str {
    usize::from(number)
        .checked_sub(1)
        .and_then(|index| MONTHS.get(index))
        .copied()
        .unwrap_or("")
}

/// "5 May 2015", "Sept. 2014", or "2010", as much as is known.
pub(super) fn partial(date: PartialDate) -> String {
    match (date.month(), date.day()) {
        (Some(m), Some(d)) => format!("{d} {} {}", month(m), date.year()),
        (Some(m), None) => format!("{} {}", month(m), date.year()),
        _ => date.year().to_string(),
    }
}

pub(super) fn full(date: Date) -> String {
    partial(date.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_is_day_month_year() {
        let p = |text: &str| partial(text.parse().unwrap());
        assert_eq!(p("2015-05-05"), "5 May 2015");
        assert_eq!(p("2014-09-12"), "12 Sept. 2014");
        assert_eq!(p("2014-09"), "Sept. 2014");
        assert_eq!(p("2010"), "2010");
        assert_eq!(full("2026-12-30".parse().unwrap()), "30 Dec. 2026");
    }

    #[test]
    fn every_month_has_its_abbreviation() {
        let all: Vec<String> = (1..=12)
            .map(|m| partial(format!("2015-{m:02}").parse().unwrap()))
            .collect();
        assert_eq!(
            all.join("|"),
            "Jan. 2015|Feb. 2015|Mar. 2015|Apr. 2015|May 2015|June 2015|July 2015|Aug. 2015|Sept. 2015|Oct. 2015|Nov. 2015|Dec. 2015"
        );
    }
}
