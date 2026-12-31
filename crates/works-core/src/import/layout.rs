//! Finding the years, sections, and entries in a reading list kept as
//! a document.
//!
//! The layout read here is the plain one such a list has: a line that
//! is only a year, with or without a count after it, opens that year; a short line with no full stop in
//! it ("Books", "Films") opens a section of the year; a number in
//! brackets is the count the owner kept of the section; and every
//! other paragraph beneath a year is an entry. Whatever stands above
//! the first year belongs to no year and is not an entry.

use super::odt::Paragraph;
use crate::Year;

/// The longest a section's label may be. Longer lines are entries,
/// however they are punctuated.
const MAX_LABEL_CHARS: usize = 60;

/// What one paragraph of the document is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A line that is only a year.
    YearHeading(Year),
    /// The name of a section of a year, with the count that follows it
    /// on the same line if there is one.
    Label { name: String, count: Option<u32> },
    /// A count on a line of its own: "(20)".
    Count(u32),
    /// One citation, with the year and section it stands under.
    Entry { year: Year, section: Option<String> },
    /// Something above the first year: a title, a total.
    Preamble,
}

impl Kind {
    /// Why a paragraph that is not an entry was not imported as one.
    pub fn skip_reason(&self) -> Option<&'static str> {
        match self {
            Self::YearHeading(_) => Some("a year heading"),
            Self::Label { .. } => Some("a section label"),
            Self::Count(_) => Some("a count of entries"),
            Self::Preamble => Some("above the first year heading"),
            Self::Entry { .. } => None,
        }
    }
}

/// A section of a year as the document lays it out, for checking the
/// owner's own counts against what was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub year: Year,
    /// Nothing if entries stand directly under the year.
    pub name: Option<String>,
    /// The count the document states, if it states one.
    pub stated: Option<u32>,
    /// The entries found.
    pub found: u32,
}

/// The digits of "(20)", read as a number.
fn bracketed(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('(')?.strip_suffix(')')?;
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}

/// A year, alone on its line or followed only by a count of its
/// entries: "2020", "2020 (12)".
fn year_heading(text: &str) -> Option<Year> {
    let text = match text.rsplit_once(' ') {
        Some((year, count)) if bracketed(count).is_some() => year.trim_end(),
        _ => text,
    };
    (text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok().and_then(|n| Year::new(n).ok()))
        .flatten()
        // A reading list does not reach back before printing.
        .filter(|year| year.get() >= 1500)
}

/// A label, with its count if one ends the line: "Films (8)".
///
/// Italics do not tell a label from an entry, since a label may be
/// set in italics throughout. What an entry has and a label lacks is
/// a full stop.
fn label(text: &str) -> Option<(String, Option<u32>)> {
    if text.chars().count() > MAX_LABEL_CHARS || text.contains('.') {
        return None;
    }
    if let Some((name, rest)) = text.rsplit_once(' ')
        && let Some(count) = bracketed(rest)
    {
        return Some((name.trim().to_owned(), Some(count)));
    }
    Some((text.to_owned(), None))
}

/// What each paragraph is, in order, and the sections they make up.
pub fn read(paragraphs: &[Paragraph]) -> (Vec<Kind>, Vec<Section>) {
    let mut kinds = Vec::with_capacity(paragraphs.len());
    let mut sections: Vec<Section> = Vec::new();
    let mut year: Option<Year> = None;
    for paragraph in paragraphs {
        let text = paragraph.text.as_str().trim();
        let kind = if let Some(heading) = year_heading(text) {
            year = Some(heading);
            Kind::YearHeading(heading)
        } else if let Some(current) = year {
            // The section the paragraph falls in is the last one opened
            // under the current year, if any has been.
            let open = sections.last_mut().filter(|s| s.year == current);
            if let Some(count) = bracketed(text) {
                if let Some(section) = open
                    && section.stated.is_none()
                    && section.found == 0
                {
                    section.stated = Some(count);
                }
                Kind::Count(count)
            } else if let Some((name, count)) = label(text) {
                sections.push(Section {
                    year: current,
                    name: Some(name.clone()),
                    stated: count,
                    found: 0,
                });
                Kind::Label { name, count }
            } else {
                let section = match open {
                    Some(section) => {
                        section.found += 1;
                        section.name.clone()
                    }
                    None => {
                        sections.push(Section {
                            year: current,
                            name: None,
                            stated: None,
                            found: 1,
                        });
                        None
                    }
                };
                Kind::Entry {
                    year: current,
                    section,
                }
            }
        } else {
            Kind::Preamble
        };
        kinds.push(kind);
    }
    (kinds, sections)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::Verbatim;

    /// A paragraph from text in which asterisks mark the italics.
    pub(crate) fn paragraph(marked: &str) -> Paragraph {
        let mut text = String::new();
        let mut runs = Vec::new();
        let mut open = None;
        for c in marked.chars() {
            let at = u32::try_from(text.chars().count()).unwrap();
            if c != '*' {
                text.push(c);
            } else if let Some(start) = open.take() {
                runs.push((start, at));
            } else {
                open = Some(at);
            }
        }
        Paragraph {
            text: Verbatim::new(&text).unwrap(),
            italic_runs: runs,
        }
    }

    fn laid_out(lines: &[&str]) -> (Vec<Kind>, Vec<Section>) {
        let paragraphs: Vec<Paragraph> = lines.iter().map(|l| paragraph(l)).collect();
        read(&paragraphs)
    }

    fn year(n: i64) -> Year {
        Year::new(n).unwrap()
    }

    const ENTRY: &str = "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.";

    #[test]
    fn a_list_laid_out_by_year_and_section() {
        let (kinds, sections) = laid_out(&[
            "My Reading",
            "2019-2020",
            "total: 4",
            "2020",
            "Books",
            "(2)",
            ENTRY,
            ENTRY,
            "Films (1)",
            "*Low Tide*. Dir. Ben Reyes. Harbor, 2010. Film.",
            " 2019 ",
            "Books ",
            "(1)",
            ENTRY,
        ]);
        let entry = |y: i64, section: &str| Kind::Entry {
            year: year(y),
            section: Some(section.to_owned()),
        };
        let label = |name: &str, count| Kind::Label {
            name: name.to_owned(),
            count,
        };
        assert_eq!(
            kinds,
            [
                Kind::Preamble,
                Kind::Preamble,
                Kind::Preamble,
                Kind::YearHeading(year(2020)),
                label("Books", None),
                Kind::Count(2),
                entry(2020, "Books"),
                entry(2020, "Books"),
                label("Films", Some(1)),
                entry(2020, "Films"),
                Kind::YearHeading(year(2019)),
                label("Books", None),
                Kind::Count(1),
                entry(2019, "Books"),
            ]
        );
        let summary: Vec<_> = sections
            .iter()
            .map(|s| (s.year.get(), s.name.as_deref(), s.stated, s.found))
            .collect();
        assert_eq!(
            summary,
            [
                (2020, Some("Books"), Some(2), 2),
                (2020, Some("Films"), Some(1), 1),
                (2019, Some("Books"), Some(1), 1),
            ]
        );
    }

    #[test]
    fn entries_directly_under_a_year_have_no_section() {
        let (kinds, sections) = laid_out(&["2021", ENTRY, ENTRY]);
        assert_eq!(
            kinds[1],
            Kind::Entry {
                year: year(2021),
                section: None
            }
        );
        assert_eq!(
            (sections.len(), sections[0].found, sections[0].stated),
            (1, 2, None)
        );
    }

    #[test]
    fn a_short_line_is_an_entry_if_it_reads_like_one() {
        // A full stop makes a line a citation however short. Italics do
        // not: a label may be italic throughout.
        let (kinds, _) = laid_out(&[
            "2021",
            "*Books*",
            "*Beowulf*.",
            "Anon. Untitled.",
            "& Other Things",
        ]);
        assert!(matches!(kinds[1], Kind::Label { .. }));
        assert!(matches!(kinds[2], Kind::Entry { .. }));
        assert!(matches!(kinds[3], Kind::Entry { .. }));
        assert!(matches!(kinds[4], Kind::Label { .. }));
        // A long line is an entry even with no full stop.
        let long = "x".repeat(MAX_LABEL_CHARS + 1);
        let (kinds, _) = laid_out(&["2021", &long]);
        assert!(matches!(kinds[1], Kind::Entry { .. }));
    }

    #[test]
    fn only_a_line_that_is_a_year_alone_opens_a_year() {
        for not_a_heading in ["2021.", "20210", "Year 2021", "1066", "20x1", "２０２１"] {
            let (kinds, _) = laid_out(&[not_a_heading]);
            assert_eq!(kinds[0], Kind::Preamble, "{not_a_heading}");
        }
        let (kinds, _) = laid_out(&["1999"]);
        assert_eq!(kinds[0], Kind::YearHeading(year(1999)));
        // With a count of the year's entries after it, as the app
        // itself writes a year's heading.
        let (kinds, _) = laid_out(&["1999 (12)", "2000 (x)"]);
        assert_eq!(kinds[0], Kind::YearHeading(year(1999)));
        assert!(matches!(kinds[1], Kind::Label { .. }));
    }

    #[test]
    fn a_count_belongs_to_the_section_it_follows_directly() {
        // A bracketed number after entries have begun is only a number.
        let (kinds, sections) = laid_out(&["2021", "Books", ENTRY, "(7)", "(x)", "()"]);
        assert_eq!(kinds[3], Kind::Count(7));
        assert_eq!(sections[0].stated, None);
        // The two lines that are not counts are short lines without a
        // full stop, and so are read as labels.
        assert!(matches!(kinds[4], Kind::Label { .. }));
        assert!(matches!(kinds[5], Kind::Label { .. }));
    }

    #[test]
    fn every_paragraph_that_is_not_an_entry_says_why() {
        let (kinds, _) = laid_out(&["Title", "2021", "Books", "(1)", ENTRY]);
        let reasons: Vec<_> = kinds.iter().map(Kind::skip_reason).collect();
        assert_eq!(
            reasons,
            [
                Some("above the first year heading"),
                Some("a year heading"),
                Some("a section label"),
                Some("a count of entries"),
                None,
            ]
        );
    }
}
