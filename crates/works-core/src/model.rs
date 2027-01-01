//! The records of a reading list, as the rest of the app sees them.
//!
//! A *work* is one thing that can be cited: a particular edition of a
//! book, an article, a film. A *person* did something on a work. A
//! *reading* is one occasion of finishing a work; a work read twice has
//! two. An *entry* is a reading together with its work, which is what
//! one line of the list shows.

use std::collections::BTreeSet;

use crate::text::{Invalid, Why};
use crate::{
    AttributeSource, Date, FirstPublished, Format, Isbn13, LegacyStatus, Line, PartialDate, Prose,
    Rating, Role, Timestamp, Uid, WorkType, Year,
};

macro_rules! row_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub(crate) i64);
    };
}

row_id!(
    /// Where a work is in this database. Not kept across export and
    /// import; a work's lasting identity is its [`Uid`].
    WorkId
);
row_id!(PersonId);
row_id!(ReadingId);
row_id!(CategoryId);
row_id!(LegacyId);

/// How a contributor is named.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PersonName {
    /// A person with a family name, cited family name first.
    Personal {
        family: Line,
        given: Option<Line>,
        /// "Jr.", "III".
        suffix: Option<Line>,
    },
    /// An organisation, or a person known by one name, cited as it
    /// stands.
    Literal(Line),
}

impl PersonName {
    /// What the name sorts by: lower case, family name first.
    pub fn sort_key(&self) -> String {
        match self {
            Self::Personal {
                family,
                given,
                suffix,
            } => [Some(family), given.as_ref(), suffix.as_ref()]
                .into_iter()
                .flatten()
                .map(|part| part.as_str().to_lowercase())
                .collect::<Vec<_>>()
                .join(" "),
            Self::Literal(name) => name.as_str().to_lowercase(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub id: PersonId,
    pub uid: Uid,
    pub name: PersonName,
}

/// One person's part in a work.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Contributor {
    pub name: PersonName,
    pub role: Role,
}

/// A soft fact about a work, used for statistics and never in a
/// citation: a genre, a country.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub key: Line,
    pub value: Line,
    pub source: AttributeSource,
    /// Whether the owner has confirmed a fact that came from elsewhere.
    pub confirmed: bool,
}

/// Everything the owner can say about a work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkDetails {
    pub work_type: WorkType,
    pub title: Line,
    pub subtitle: Option<Line>,
    /// The journal, anthology, or site the work appeared in.
    pub container_title: Option<Line>,
    pub container_number: Option<Line>,
    /// Pages, or the venue of a performance.
    pub location: Option<Line>,
    /// When it was published: a year for a book, a month or a day
    /// for an issue of a periodical or a performance.
    pub publication_date: Option<PartialDate>,
    /// The day a web page was read, which its citation gives.
    pub accessed_on: Option<Date>,
    /// The publisher as printed.
    pub publisher: Option<Line>,
    /// The shortened form of the publisher that a citation shows.
    pub publisher_short: Option<Line>,
    pub publication_city: Option<Line>,
    /// When it first appeared, if this is a later publication of it.
    pub original_publication: Option<FirstPublished>,
    pub edition_statement: Option<Line>,
    pub volume: Option<Line>,
    pub series: Option<Line>,
    pub format: Format,
    /// The medium a citation names, when not the usual one for the
    /// format.
    pub medium: Option<Line>,
    pub isbn13: Option<Isbn13>,
    pub language: Option<Line>,
    pub page_count: Option<u32>,
    /// What the work is and what it is about, in a sentence or two.
    /// The owner's own remarks go in the notes.
    pub description: Option<Prose>,
    pub notes: Option<Prose>,
    /// A citation typed by hand, for a work the formatter cannot
    /// express.
    pub citation_override: Option<Line>,
    pub needs_review: bool,
    /// In the order printed on the work.
    pub contributors: Vec<Contributor>,
    /// The owner's headings this work is filed under.
    pub categories: Vec<Line>,
    pub attributes: Vec<Attribute>,
}

impl WorkDetails {
    /// A printed book with this title and nothing else filled in.
    pub fn new(title: Line) -> Self {
        Self {
            work_type: WorkType::Book,
            title,
            subtitle: None,
            container_title: None,
            container_number: None,
            location: None,
            publication_date: None,
            accessed_on: None,
            publisher: None,
            publisher_short: None,
            publication_city: None,
            original_publication: None,
            edition_statement: None,
            volume: None,
            series: None,
            format: Format::Print,
            medium: None,
            isbn13: None,
            language: None,
            page_count: None,
            description: None,
            notes: None,
            citation_override: None,
            needs_review: false,
            contributors: Vec::new(),
            categories: Vec::new(),
            attributes: Vec::new(),
        }
    }

    /// The rules that span more than one field. Each field's own rules
    /// are kept by its type.
    pub fn check(&self) -> Result<(), Invalid> {
        if self.page_count == Some(0) {
            let why = Why::OutOfRange {
                min: 1,
                max: i64::from(u32::MAX),
            };
            return Err(Invalid::new("page count", why));
        }
        let mut seen = BTreeSet::new();
        if !self
            .contributors
            .iter()
            .all(|c| seen.insert((&c.name, c.role)))
        {
            return Err(Invalid::new("list of contributors", Why::Repeated));
        }
        let mut seen = BTreeSet::new();
        if !self
            .categories
            .iter()
            .all(|c| seen.insert(c.as_str().to_ascii_lowercase()))
        {
            return Err(Invalid::new("list of categories", Why::Repeated));
        }
        let mut seen = BTreeSet::new();
        if !self
            .attributes
            .iter()
            .all(|a| seen.insert((&a.key, &a.value)))
        {
            return Err(Invalid::new("list of attributes", Why::Repeated));
        }
        Ok(())
    }

    /// The first person credited as author, if any.
    pub fn first_author(&self) -> Option<&PersonName> {
        self.contributors
            .iter()
            .find(|c| c.role == Role::Author)
            .map(|c| &c.name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub id: WorkId,
    pub uid: Uid,
    pub details: WorkDetails,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// When the work was put in the trash, if it is there.
    pub deleted_at: Option<Timestamp>,
}

/// Everything the owner can say about one occasion of finishing a work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadingDetails {
    pub year_read: Year,
    /// The day it was finished, when known.
    pub finished_on: Option<Date>,
    /// Order within the year among readings with no date: the order of
    /// the document the list was first kept in.
    pub position_in_year: Option<u32>,
    pub rating: Option<Rating>,
    pub notes: Option<Prose>,
}

impl ReadingDetails {
    /// A reading finished on `day`.
    pub fn finished(day: Date) -> Self {
        Self {
            year_read: day.year(),
            finished_on: Some(day),
            position_in_year: None,
            rating: None,
            notes: None,
        }
    }

    /// A reading known only by its year.
    pub fn in_year(year: Year) -> Self {
        Self {
            year_read: year,
            finished_on: None,
            position_in_year: None,
            rating: None,
            notes: None,
        }
    }

    pub fn check(&self) -> Result<(), Invalid> {
        match self.finished_on {
            Some(day) if day.year() != self.year_read => {
                Err(Invalid::new("date finished", Why::OutsideYearRead))
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub id: ReadingId,
    pub uid: Uid,
    pub work: WorkId,
    pub details: ReadingDetails,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

/// One line of the list: a reading and the work that was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub reading: Reading,
    pub work: Work,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    pub id: CategoryId,
    pub uid: Uid,
    pub name: Line,
}

/// Text kept exactly as it was found, whatever it holds. Only its
/// length is limited.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Verbatim(String);

impl Verbatim {
    pub const MAX_CHARS: usize = 20_000;

    pub fn new(text: &str) -> Result<Self, Why> {
        if text.chars().count() > Self::MAX_CHARS {
            return Err(Why::TooLong {
                max: Self::MAX_CHARS,
            });
        }
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Verbatim {
    type Error = Why;

    fn try_from(text: String) -> Result<Self, Why> {
        Self::new(&text)
    }
}

impl From<Verbatim> for String {
    fn from(text: Verbatim) -> String {
        text.0
    }
}

/// One entry of the document the reading list was first kept in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyDetails {
    /// The document's file name, without its folder.
    pub source_file: Line,
    /// A hash of the document's contents.
    pub source_hash: Line,
    /// Order in the document.
    pub position: u32,
    /// The year the document files the entry under, if it could be
    /// told.
    pub year_read: Option<Year>,
    pub original_text: Verbatim,
    /// The italic stretches of the text, each from a start to an end
    /// counted in characters.
    pub italic_runs: Vec<(u32, u32)>,
    pub status: LegacyStatus,
    pub skip_reason: Option<Line>,
    /// The reading this entry became, if it became one.
    pub reading: Option<ReadingId>,
}

impl LegacyDetails {
    pub fn check(&self) -> Result<(), Invalid> {
        let length = self.original_text.as_str().chars().count();
        let mut reached = 0;
        for (start, end) in &self.italic_runs {
            let (start, end) = (*start as usize, *end as usize);
            if start < reached || start >= end || end > length {
                return Err(Invalid::new("italic text", Why::BadRuns));
            }
            reached = end;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyEntry {
    pub id: LegacyId,
    pub uid: Uid,
    pub details: LegacyDetails,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn line(text: &str) -> Line {
        Line::new(text).unwrap()
    }

    pub(crate) fn person(family: &str, given: &str) -> PersonName {
        PersonName::Personal {
            family: line(family),
            given: Some(line(given)),
            suffix: None,
        }
    }

    pub(crate) fn author(family: &str, given: &str) -> Contributor {
        Contributor {
            name: person(family, given),
            role: Role::Author,
        }
    }

    #[test]
    fn names_sort_family_first_in_lower_case() {
        assert_eq!(
            person("Le Guin", "Ursula K.").sort_key(),
            "le guin ursula k."
        );
        let junior = PersonName::Personal {
            family: line("Okafor"),
            given: None,
            suffix: Some(line("Jr.")),
        };
        assert_eq!(junior.sort_key(), "okafor jr.");
        let society = PersonName::Literal(line("Harbor Historical Society"));
        assert_eq!(society.sort_key(), "harbor historical society");
    }

    #[test]
    fn a_work_cannot_list_the_same_thing_twice() {
        let mut work = WorkDetails::new(line("The Salt Road"));
        work.contributors = vec![author("Okafor", "Ada"), author("Reyes", "Ben")];
        work.categories = vec![line("History"), line("Travel")];
        assert_eq!(work.check(), Ok(()));
        assert_eq!(work.first_author(), Some(&person("Okafor", "Ada")));

        // The same person may hold two roles, but not one role twice.
        work.contributors.push(Contributor {
            name: person("Okafor", "Ada"),
            role: Role::Illustrator,
        });
        assert_eq!(work.check(), Ok(()));
        work.contributors.push(author("Okafor", "Ada"));
        assert_eq!(work.check().unwrap_err().field, "list of contributors");
        work.contributors.pop();

        work.categories.push(line("history"));
        assert_eq!(work.check().unwrap_err().field, "list of categories");
        work.categories.pop();

        work.page_count = Some(0);
        assert_eq!(work.check().unwrap_err().field, "page count");
    }

    #[test]
    fn a_reading_is_finished_within_its_year() {
        let day: Date = "2026-12-30".parse().unwrap();
        let mut reading = ReadingDetails::finished(day);
        assert_eq!(reading.year_read.get(), 2026);
        assert_eq!(reading.check(), Ok(()));
        reading.year_read = Year::new(2025).unwrap();
        assert_eq!(reading.check().unwrap_err().why, Why::OutsideYearRead);
    }

    #[test]
    fn italic_runs_lie_in_order_within_the_text() {
        let mut entry = LegacyDetails {
            source_file: line("list.odt"),
            source_hash: line("abc"),
            position: 0,
            year_read: None,
            // Counted in characters, so the accent is one.
            original_text: Verbatim::new("Varga. Éte. Print.").unwrap(),
            italic_runs: vec![(7, 10)],
            status: LegacyStatus::NeedsReview,
            skip_reason: None,
            reading: None,
        };
        assert_eq!(entry.check(), Ok(()));
        for bad in [
            vec![(7, 7)],
            vec![(10, 7)],
            vec![(7, 19)],
            vec![(7, 10), (9, 12)],
            vec![(11, 12), (7, 10)],
        ] {
            entry.italic_runs = bad;
            assert_eq!(entry.check().unwrap_err().why, Why::BadRuns);
        }
        entry.italic_runs = vec![(0, 6), (6, 18)];
        assert_eq!(entry.check(), Ok(()));
    }
}
