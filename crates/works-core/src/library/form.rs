//! The form for adding or correcting an entry, as what the owner has
//! typed so far. Everything is text until it is saved; saving turns
//! it into a record or says, in words, which field is wrong and why.
//!
//! The window shows the fields and collects the typing; what the
//! fields are for each kind of work, and what makes them valid, is
//! decided here, where it can be tested.

use crate::model::{Contributor, PersonName, ReadingDetails, WorkDetails};
use crate::text::{Invalid, Why};
use crate::{Date, Format, Line, Prose, Rating, Role, WorkType, Year};

/// A field of the form about the work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    Title,
    Subtitle,
    /// The book, journal, site, or programme the work is part of.
    PartOf,
    /// A journal's volume and issue.
    Number,
    /// Pages, or for a performance or a broadcast the venue or station.
    Location,
    Publisher,
    PublisherShort,
    City,
    /// A year, a year and month, or a full date.
    Published,
    FirstPublished,
    Accessed,
    Edition,
    Volume,
    Series,
    Format,
    Medium,
    Isbn,
    Language,
    PageCount,
    Categories,
    /// What the work is and is about, apart from the owner's notes.
    Description,
    Notes,
    /// A citation typed by hand, used in place of the made one.
    CiteAs,
}

impl Field {
    /// What the field is called on the form, for this kind of work.
    pub fn label(self, kind: WorkType) -> &'static str {
        match (self, kind) {
            (Self::Title, _) => "Title",
            (Self::Subtitle, _) => "Subtitle",
            (Self::PartOf, WorkType::Article) => "Journal, magazine, or newspaper",
            (Self::PartOf, WorkType::Web) => "Site",
            (Self::PartOf, WorkType::Television) => "Programme",
            (Self::PartOf, WorkType::Book) => "Larger volume it is in",
            (Self::PartOf, _) => "Book or collection it is in",
            (Self::Number, _) => "Volume and issue",
            (Self::Location, WorkType::Performance) => "Venue",
            (Self::Location, WorkType::Television) => "Station",
            (Self::Location, _) => "Pages",
            (Self::Publisher, WorkType::Film | WorkType::Recording) => "Distributor, as printed",
            (Self::Publisher, WorkType::Television) => "Network",
            (Self::Publisher, WorkType::Web) => "Publisher or sponsor of the site",
            (Self::Publisher, _) => "Publisher, as printed",
            (Self::PublisherShort, _) => "Publisher, as cited (short form)",
            (Self::City, _) => "City",
            (Self::Published, WorkType::Performance) => "Date seen",
            (Self::Published, WorkType::Television) => "Date broadcast",
            (Self::Published, _) => "Published (year, or year-month, or date)",
            (Self::FirstPublished, _) => "First published (if this is a later edition)",
            (Self::Accessed, _) => "Date read on the web",
            (Self::Edition, _) => "Edition",
            (Self::Volume, _) => "Volume",
            (Self::Series, _) => "Series",
            (Self::Format, _) => "Form",
            (Self::Medium, _) => "Medium, if not the usual one",
            (Self::Isbn, _) => "ISBN",
            (Self::Language, _) => "Language",
            (Self::PageCount, _) => "Number of pages",
            (Self::Categories, _) => "Categories, separated by commas",
            (Self::Description, _) => "Description",
            (Self::Notes, _) => "Notes on the work",
            (Self::CiteAs, _) => "Cite as (typed by hand; *asterisks* for italics)",
        }
    }
    /// What the field is for, in a sentence or two, for the form to
    /// show when the pointer rests on it.
    pub fn help(self, kind: WorkType) -> &'static str {
        match (self, kind) {
            (Self::Title, _) => {
                "The title as printed on the title page, without the subtitle. \
                 The citation adds the italics or quotation marks. If the title names a \
                 book or a film, put *asterisks* around that name to set it apart."
            }
            (Self::Subtitle, _) => {
                "What follows the title after a colon on the title page. Leave out the colon."
            }
            (Self::PartOf, WorkType::Article) => {
                "The name of the journal, magazine, or newspaper the article appeared in."
            }
            (Self::PartOf, WorkType::Web) => "The name of the website the page belongs to.",
            (Self::PartOf, WorkType::Television) => {
                "The name of the programme, when the title above is one episode of it."
            }
            (Self::PartOf, WorkType::Book) => {
                "Only for a book printed inside a larger one, such as a novel in an omnibus: \
                 the title of the larger volume. Usually empty."
            }
            (Self::PartOf, _) => {
                "The title of the book, anthology, or collection this piece was read in."
            }
            (Self::Number, _) => {
                "The volume and issue of the journal or magazine, as in 12.3 for volume 12, issue 3."
            }
            (Self::Location, WorkType::Performance) => {
                "The theatre or hall where the performance was seen."
            }
            (Self::Location, WorkType::Television) => {
                "The local station it was watched on, if one applies."
            }
            (Self::Location, _) => {
                "The pages this piece takes up in the larger work, as in 45-67. \
                 Empty for a whole book."
            }
            (Self::Publisher, WorkType::Film | WorkType::Recording) => {
                "The company that distributed it, in full, as printed on the case or in the credits."
            }
            (Self::Publisher, WorkType::Television) => "The network that broadcast it.",
            (Self::Publisher, WorkType::Web) => {
                "The organisation that publishes or sponsors the site."
            }
            (Self::Publisher, _) => {
                "The publisher's full name as printed on the title page. It is kept for the \
                 record; the citation uses the short form below."
            }
            (Self::PublisherShort, _) => {
                "The publisher's name as MLA cites it: without Inc., Co., Books, Press, or first \
                 names, and with UP for University Press. Left empty, it is worked out from \
                 the full name."
            }
            (Self::City, _) => "The city of publication. When several are printed, use the first.",
            (Self::Published, WorkType::Performance) => {
                "The day the performance was seen, as 2026-12-31."
            }
            (Self::Published, WorkType::Television) => {
                "The day it was broadcast, as 2026-12-31, or the year alone."
            }
            (Self::Published, _) => {
                "When this edition was published. A book takes the year alone, as in 2019. \
                 A magazine or newspaper takes 2019-03 or 2019-03-14."
            }
            (Self::FirstPublished, _) => {
                "The year the work first appeared, when the copy read is a later edition or a \
                 reprint. Empty for a first edition."
            }
            (Self::Accessed, _) => "The day the page was read on the web, as 2026-12-31.",
            (Self::Edition, _) => {
                "The edition, when the book names one, as in 2nd or Rev. Empty for a first edition."
            }
            (Self::Volume, _) => "The number of this volume in a work of several volumes, as in 2.",
            (Self::Series, _) => {
                "The name of the series the book belongs to, with its number in the series if \
                 it has one."
            }
            (Self::Format, _) => "Whether it was read in print, as an e-book, or as an audiobook.",
            (Self::Medium, _) => {
                "The medium the citation ends with, only when it is not the usual one for the \
                 form chosen, as in DVD or Kindle file."
            }
            (Self::Isbn, _) => {
                "The ISBN of this edition, from the copyright page or the back cover. \
                 It is not printed in the citation."
            }
            (Self::Language, _) => {
                "The language it was read in. It is not printed in the citation."
            }
            (Self::PageCount, _) => {
                "How many pages it has. It is not printed in the citation; it is kept for \
                 the statistics."
            }
            (Self::Categories, _) => {
                "Your own labels for the work, such as fiction or history, separated by commas. \
                 They are not printed in the citation."
            }
            (Self::Description, _) => {
                "What the work is and what it is about, in a sentence or two. Not printed in \
                 the citation."
            }
            (Self::Notes, _) => {
                "Anything worth remembering about the work itself. Not printed in the citation."
            }
            (Self::CiteAs, _) => {
                "A citation typed by hand, used word for word in place of the one built from \
                 the fields. Put *asterisks* around what should be italic. Leave it empty \
                 unless the built citation cannot be made right."
            }
        }
    }
}

/// The fields a kind of work has, in the order the form shows them.
/// Categories, the description, notes, and the hand-typed citation
/// are for every kind.
pub fn fields(kind: WorkType) -> Vec<Field> {
    use Field::*;
    let mut fields = match kind {
        WorkType::Book => vec![
            Title,
            Subtitle,
            Publisher,
            PublisherShort,
            City,
            Published,
            FirstPublished,
            Edition,
            Volume,
            Series,
            Format,
            Medium,
            PartOf,
            Location,
            Isbn,
            Language,
            PageCount,
        ],
        WorkType::Essay | WorkType::Story | WorkType::Poem => vec![
            Title,
            Subtitle,
            PartOf,
            Location,
            Publisher,
            PublisherShort,
            City,
            Published,
            FirstPublished,
            Edition,
            Volume,
            Series,
            Format,
            Medium,
            Language,
        ],
        WorkType::Article => vec![
            Title, Subtitle, PartOf, Number, Published, Location, Accessed, Medium, Language,
        ],
        WorkType::Web => vec![
            Title, Subtitle, PartOf, Publisher, Published, Accessed, Language,
        ],
        WorkType::Film => vec![
            Title,
            Subtitle,
            Publisher,
            PublisherShort,
            Published,
            Medium,
            Language,
        ],
        WorkType::Performance => vec![Title, Subtitle, Location, City, Published],
        WorkType::Television => vec![Title, PartOf, Publisher, Location, City, Published, Medium],
        WorkType::Recording => vec![
            Title,
            Subtitle,
            Publisher,
            PublisherShort,
            Published,
            Medium,
        ],
        WorkType::Other => vec![
            Title,
            Subtitle,
            PartOf,
            Publisher,
            PublisherShort,
            City,
            Published,
            Location,
            Medium,
            Series,
            Language,
        ],
    };
    fields.extend([Categories, Description, Notes, CiteAs]);
    fields
}

/// The roles a kind of work is likely to credit, most likely first.
/// Any role can still be chosen; these come first in the menu.
pub fn usual_roles(kind: WorkType) -> &'static [Role] {
    match kind {
        WorkType::Film | WorkType::Television => &[
            Role::Director,
            Role::Performer,
            Role::Author,
            Role::Narrator,
        ],
        WorkType::Performance => &[Role::Author, Role::Director, Role::Performer],
        WorkType::Recording => &[Role::Author, Role::Performer, Role::Narrator],
        _ => &[
            Role::Author,
            Role::Editor,
            Role::Translator,
            Role::Illustrator,
            Role::Introduction,
            Role::Foreword,
            Role::Afterword,
            Role::Narrator,
            Role::Writer,
            Role::Artist,
        ],
    }
}

/// One person on the form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonEntry {
    pub role: Role,
    /// Family name, or the whole name of an organisation or of someone
    /// known by a single name.
    pub family: String,
    /// Given names; left empty for an organisation or a single name.
    pub given: String,
    /// "Jr.", "III".
    pub suffix: String,
}

impl PersonEntry {
    pub fn new(role: Role) -> Self {
        Self {
            role,
            family: String::new(),
            given: String::new(),
            suffix: String::new(),
        }
    }

    fn is_blank(&self) -> bool {
        [&self.family, &self.given, &self.suffix]
            .iter()
            .all(|part| part.trim().is_empty())
    }
}

/// A name as one line of text, for correcting it: "Family, Given" or
/// "Family, Given, Jr."; an organisation or a single name as it is.
pub fn name_as_text(name: &PersonName) -> String {
    match name {
        PersonName::Personal {
            family,
            given,
            suffix,
        } => [Some(family), given.as_ref(), suffix.as_ref()]
            .into_iter()
            .flatten()
            .map(Line::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        PersonName::Literal(name) => name.to_string(),
    }
}

/// The name typed on one line. With a comma it is a person, family
/// name first, and a second comma sets off a suffix; with none it is
/// an organisation or a single name and stands as typed.
pub fn name_from_text(text: &str) -> Result<PersonName, Invalid> {
    let mut parts = text.splitn(3, ',').map(str::trim);
    let family = Line::new(parts.next().unwrap_or("")).map_err(|why| Invalid::new("name", why))?;
    match (parts.next(), parts.next()) {
        (None, _) => Ok(PersonName::Literal(family)),
        (Some(given), suffix) => Ok(PersonName::Personal {
            family,
            given: Some(Line::new(given).map_err(|why| Invalid::new("given name", why))?),
            suffix: line("suffix", suffix.unwrap_or(""))?,
        }),
    }
}

/// What has been typed about a work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkForm {
    pub kind: WorkType,
    pub format: Format,
    pub needs_review: bool,
    pub people: Vec<PersonEntry>,
    /// Soft facts about the work, which the form does not show and
    /// carries through unchanged.
    attributes: Vec<crate::model::Attribute>,
    /// Text typed into each text field; a field not in the map is
    /// empty.
    text: std::collections::BTreeMap<Field, String>,
}

fn line(field: &'static str, text: &str) -> Result<Option<Line>, Invalid> {
    Line::optional(text).map_err(|why| Invalid::new(field, why))
}

impl WorkForm {
    /// An empty form for a new work of this kind.
    pub fn new(kind: WorkType) -> Self {
        Self {
            kind,
            format: Format::Print,
            needs_review: false,
            people: vec![PersonEntry::new(usual_roles(kind)[0])],
            attributes: Vec::new(),
            text: std::collections::BTreeMap::new(),
        }
    }

    pub fn get(&self, field: Field) -> &str {
        self.text.get(&field).map_or("", String::as_str)
    }

    pub fn set(&mut self, field: Field, text: &str) {
        self.text.insert(field, text.to_owned());
    }

    /// The form filled in from a work already on the list.
    pub fn from_details(work: &WorkDetails) -> Self {
        let mut form = Self::new(work.work_type);
        form.format = work.format;
        form.needs_review = work.needs_review;
        form.attributes = work.attributes.clone();
        form.people = work
            .contributors
            .iter()
            .map(|c| match &c.name {
                PersonName::Personal {
                    family,
                    given,
                    suffix,
                } => PersonEntry {
                    role: c.role,
                    family: family.to_string(),
                    given: given.as_ref().map(ToString::to_string).unwrap_or_default(),
                    suffix: suffix.as_ref().map(ToString::to_string).unwrap_or_default(),
                },
                PersonName::Literal(name) => PersonEntry {
                    role: c.role,
                    family: name.to_string(),
                    given: String::new(),
                    suffix: String::new(),
                },
            })
            .collect();
        let text = |value: &Option<Line>| value.as_ref().map(ToString::to_string);
        let all = [
            (Field::Title, Some(work.title.to_string())),
            (Field::Subtitle, text(&work.subtitle)),
            (Field::PartOf, text(&work.container_title)),
            (Field::Number, text(&work.container_number)),
            (Field::Location, text(&work.location)),
            (Field::Publisher, text(&work.publisher)),
            (Field::PublisherShort, text(&work.publisher_short)),
            (Field::City, text(&work.publication_city)),
            (
                Field::Published,
                work.publication_date.map(|d| d.to_string()),
            ),
            (
                Field::FirstPublished,
                work.original_publication.as_ref().map(ToString::to_string),
            ),
            (Field::Accessed, work.accessed_on.map(|d| d.to_string())),
            (Field::Edition, text(&work.edition_statement)),
            (Field::Volume, text(&work.volume)),
            (Field::Series, text(&work.series)),
            (Field::Medium, text(&work.medium)),
            (Field::Isbn, work.isbn13.as_ref().map(ToString::to_string)),
            (Field::Language, text(&work.language)),
            (Field::PageCount, work.page_count.map(|n| n.to_string())),
            (
                Field::Categories,
                (!work.categories.is_empty()).then(|| {
                    let names: Vec<&str> = work.categories.iter().map(Line::as_str).collect();
                    names.join(", ")
                }),
            ),
            (
                Field::Description,
                work.description.as_ref().map(ToString::to_string),
            ),
            (Field::Notes, work.notes.as_ref().map(ToString::to_string)),
            (Field::CiteAs, text(&work.citation_override)),
        ];
        for (field, value) in all {
            if let Some(value) = value {
                form.text.insert(field, value);
            }
        }
        form
    }

    /// The work as typed, or the first field that is wrong and why.
    ///
    /// A field the work's kind does not show is still kept if it holds
    /// something: changing the kind of an entry never throws away what
    /// was recorded about it.
    pub fn to_details(&self) -> Result<WorkDetails, Invalid> {
        let title = Line::new(self.get(Field::Title)).map_err(|why| Invalid::new("title", why))?;
        let mut work = WorkDetails::new(title);
        work.work_type = self.kind;
        work.format = self.format;
        work.needs_review = self.needs_review;
        work.attributes = self.attributes.clone();
        work.subtitle = line("subtitle", self.get(Field::Subtitle))?;
        work.container_title = line("larger work", self.get(Field::PartOf))?;
        work.container_number = line("volume and issue", self.get(Field::Number))?;
        work.location = line("pages", self.get(Field::Location))?;
        work.publisher = line("publisher", self.get(Field::Publisher))?;
        work.publisher_short = line(
            "short form of the publisher",
            self.get(Field::PublisherShort),
        )?;
        work.publication_city = line("city", self.get(Field::City))?;
        work.edition_statement = line("edition", self.get(Field::Edition))?;
        work.volume = line("volume", self.get(Field::Volume))?;
        work.series = line("series", self.get(Field::Series))?;
        work.medium = line("medium", self.get(Field::Medium))?;
        work.language = line("language", self.get(Field::Language))?;
        work.citation_override = line("citation", self.get(Field::CiteAs))?;
        work.description = Prose::optional(self.get(Field::Description))
            .map_err(|why| Invalid::new("description", why))?;
        work.notes =
            Prose::optional(self.get(Field::Notes)).map_err(|why| Invalid::new("notes", why))?;

        let typed = |field: Field| Some(self.get(field).trim()).filter(|text| !text.is_empty());
        if let Some(text) = typed(Field::Published) {
            let date = text
                .parse()
                .map_err(|why| Invalid::new("date published", why))?;
            work.publication_date = Some(date);
        }
        if let Some(text) = typed(Field::FirstPublished) {
            let years = text
                .parse()
                .map_err(|why| Invalid::new("year first published", why))?;
            work.original_publication = Some(years);
        }
        if let Some(text) = typed(Field::Accessed) {
            let day = text
                .parse()
                .map_err(|why| Invalid::new("date read on the web", why))?;
            work.accessed_on = Some(day);
        }
        if let Some(text) = typed(Field::Isbn) {
            let isbn = text.parse().map_err(|why| Invalid::new("ISBN", why))?;
            work.isbn13 = Some(isbn);
        }
        if let Some(text) = typed(Field::PageCount) {
            let pages: u32 = text.parse().map_err(|_| {
                Invalid::new(
                    "number of pages",
                    Why::OutOfRange {
                        min: 1,
                        max: i64::from(u32::MAX),
                    },
                )
            })?;
            work.page_count = Some(pages);
        }
        for name in self.get(Field::Categories).split(',') {
            if let Some(category) = line("category", name)? {
                work.categories.push(category);
            }
        }
        // In alphabetical order, which is how they come back.
        work.categories
            .sort_by_key(|category| category.as_str().to_lowercase());

        for person in self.people.iter().filter(|person| !person.is_blank()) {
            let family = Line::new(&person.family).map_err(|why| Invalid::new("name", why))?;
            let given = line("given name", &person.given)?;
            let suffix = line("suffix", &person.suffix)?;
            let name = match (&given, &suffix) {
                // With no given name it is an organisation or a single
                // name, and stands as typed.
                (None, None) => PersonName::Literal(family),
                _ => PersonName::Personal {
                    family,
                    given,
                    suffix,
                },
            };
            work.contributors.push(Contributor {
                name,
                role: person.role,
            });
        }
        work.check()?;
        Ok(work)
    }
}

/// A day the way the owner writes one: month, day, year.
pub fn month_day_year(day: Date) -> String {
    format!(
        "{:02}-{:02}-{:04}",
        day.month(),
        day.day(),
        day.year().get()
    )
}

/// A day typed month first, with hyphens or slashes between the parts.
/// Year first is read too, since four digits in front can mean nothing
/// else and that is how a day is written in the data file.
fn typed_day(typed: &str) -> Result<Date, Why> {
    let parts: Vec<&str> = typed.split(['-', '/']).collect();
    let number = |part: &str, most: usize| -> Option<u16> {
        ((1..=most).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse().ok())?
    };
    let [first, second, third] = parts[..] else {
        return Err(Why::FinishedFormat);
    };
    let (year, month, day) = if first.len() == 4 {
        (number(first, 4), number(second, 2), number(third, 2))
    } else if third.len() == 4 {
        (number(third, 4), number(first, 2), number(second, 2))
    } else {
        return Err(Why::FinishedFormat);
    };
    let (Some(year), Some(month), Some(day)) = (year, month, day) else {
        return Err(Why::FinishedFormat);
    };
    let small = |n: u16| u8::try_from(n).map_err(|_| Why::NoSuchDate);
    Date::new(year, small(month)?, small(day)?).map_err(|_| Why::NoSuchDate)
}

/// What has been typed about one reading.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadingForm {
    /// The day finished, month first (`MM-DD-YYYY`), or only the year.
    pub finished: String,
    /// One to five, or nothing.
    pub rating: Option<u8>,
    pub notes: String,
}

impl ReadingForm {
    /// A form for something finished today.
    pub fn today(today: Date) -> Self {
        Self {
            finished: month_day_year(today),
            rating: None,
            notes: String::new(),
        }
    }

    pub fn from_details(reading: &ReadingDetails) -> Self {
        Self {
            finished: match reading.finished_on {
                Some(day) => month_day_year(day),
                None => reading.year_read.to_string(),
            },
            rating: reading.rating.map(Rating::get),
            notes: reading
                .notes
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
        }
    }

    /// The reading as typed. `keep` is the reading being corrected, if
    /// one is, whose place among the undated readings of its year is
    /// kept when the year does not change.
    pub fn to_details(&self, keep: Option<&ReadingDetails>) -> Result<ReadingDetails, Invalid> {
        let typed = self.finished.trim();
        let mut reading = if typed.len() == 4 {
            let year = typed
                .parse()
                .ok()
                .and_then(|year| Year::new(year).ok())
                .ok_or(Invalid::new("date finished", Why::FinishedFormat))?;
            ReadingDetails::in_year(year)
        } else {
            let day = typed_day(typed).map_err(|why| Invalid::new("date finished", why))?;
            ReadingDetails::finished(day)
        };
        if let Some(old) = keep
            && old.year_read == reading.year_read
        {
            reading.position_in_year = old.position_in_year;
        }
        reading.rating = self
            .rating
            .map(|stars| Rating::new(i64::from(stars)))
            .transpose()
            .map_err(|why| Invalid::new("rating", why))?;
        reading.notes = Prose::optional(&self.notes)
            .map_err(|why| Invalid::new("notes on the reading", why))?;
        reading.check()?;
        Ok(reading)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mla::{Style, cite};
    use crate::storage::records_tests::{full_reading, full_work};

    fn typed(form: &mut WorkForm, fields: &[(Field, &str)]) {
        for (field, text) in fields {
            form.set(*field, text);
        }
    }

    #[test]
    fn a_book_typed_into_the_form_is_cited() {
        let mut form = WorkForm::new(WorkType::Book);
        typed(
            &mut form,
            &[
                (Field::Title, " The Salt Road "),
                (Field::Subtitle, "A Novel"),
                (Field::Publisher, "Harbor Books, Inc."),
                (Field::City, "Boston"),
                (Field::Published, "2019"),
                (Field::Categories, "Travel, history ,, Travel Writing"),
            ],
        );
        form.people[0].family = "Okafor".into();
        form.people[0].given = "Ada".into();
        form.people.push(PersonEntry {
            role: Role::Translator,
            family: "Hale".into(),
            given: "Tom".into(),
            suffix: "Jr.".into(),
        });
        // A row left blank is no person at all.
        form.people.push(PersonEntry::new(Role::Editor));
        let work = form.to_details().unwrap();
        assert_eq!(
            cite(&work, Style::Mla7).marked(),
            "Okafor, Ada. *The Salt Road: A Novel*. Trans. Tom Hale, Jr. Boston: Harbor, 2019. Print."
        );
        let categories: Vec<&str> = work.categories.iter().map(Line::as_str).collect();
        assert_eq!(categories, ["history", "Travel", "Travel Writing"]);
        assert_eq!(work.contributors.len(), 2);
    }

    #[test]
    fn a_name_with_no_given_name_stands_as_typed() {
        let mut form = WorkForm::new(WorkType::Book);
        form.set(Field::Title, "Annual Report");
        form.people[0].family = "Harbor Historical Society".into();
        let work = form.to_details().unwrap();
        assert!(
            matches!(&work.contributors[0].name, PersonName::Literal(name) if name.as_str() == "Harbor Historical Society")
        );
    }

    #[test]
    fn every_field_of_a_work_survives_the_form() {
        let work = full_work();
        let form = WorkForm::from_details(&work);
        assert_eq!(form.to_details().unwrap(), work);
        // And again from what that gave.
        let again = WorkForm::from_details(&form.to_details().unwrap());
        assert_eq!(again, form);
    }

    #[test]
    fn changing_the_kind_keeps_what_was_recorded() {
        let work = full_work();
        let mut form = WorkForm::from_details(&work);
        form.kind = WorkType::Film;
        // A film's form shows no ISBN or pages, but they are not lost.
        assert!(!fields(WorkType::Film).contains(&Field::Isbn));
        let as_film = form.to_details().unwrap();
        assert_eq!(as_film.isbn13, work.isbn13);
        assert_eq!(as_film.location, work.location);
        assert_eq!(as_film.work_type, WorkType::Film);
    }

    #[test]
    fn what_is_wrong_is_said_by_field() {
        let wrong = |fields: &[(Field, &str)]| {
            let mut form = WorkForm::new(WorkType::Book);
            form.set(Field::Title, "A Title");
            typed(&mut form, fields);
            form.to_details().unwrap_err().to_string()
        };
        assert_eq!(wrong(&[(Field::Title, "  ")]), "The title is empty.");
        assert_eq!(
            wrong(&[(Field::Published, "May 2016")]),
            "The date published must be written as YYYY, YYYY-MM, or YYYY-MM-DD."
        );
        assert_eq!(
            wrong(&[(Field::Isbn, "9780306406158")]),
            "The ISBN has a wrong check digit, so it was mistyped."
        );
        assert!(
            wrong(&[(Field::FirstPublished, "long ago")]).starts_with("The year first published")
        );
        assert!(wrong(&[(Field::Accessed, "2016-05")]).starts_with("The date read on the web"));
        assert!(wrong(&[(Field::PageCount, "many")]).starts_with("The number of pages"));
        assert!(wrong(&[(Field::PageCount, "0")]).starts_with("The page count"));
        assert!(wrong(&[(Field::Subtitle, "a\u{202E}b")]).starts_with("The subtitle holds"));
        assert!(
            wrong(&[(Field::Categories, "Travel, travel")]).contains("names the same thing twice")
        );
        let mut form = WorkForm::new(WorkType::Book);
        form.set(Field::Title, "A Title");
        form.people[0].given = "Ada".into();
        assert_eq!(
            form.to_details().unwrap_err().to_string(),
            "The name is empty."
        );
        form.people[0].family = "Okafor".into();
        form.people.push(form.people[0].clone());
        assert!(
            form.to_details()
                .unwrap_err()
                .to_string()
                .contains("names the same thing twice")
        );
    }

    #[test]
    fn every_kind_has_a_title_and_the_fields_all_kinds_share() {
        for kind in WorkType::ALL {
            let shown = fields(*kind);
            assert_eq!(shown[0], Field::Title, "{kind}");
            for always in [
                Field::Categories,
                Field::Description,
                Field::Notes,
                Field::CiteAs,
            ] {
                assert!(shown.contains(&always), "{kind}");
            }
            let mut unique = shown.clone();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), shown.len(), "{kind}");
            for field in shown {
                assert!(!field.label(*kind).is_empty());
            }
            assert!(!usual_roles(*kind).is_empty());
        }
        assert_eq!(Field::Location.label(WorkType::Performance), "Venue");
        assert_eq!(
            Field::PartOf.label(WorkType::Article),
            "Journal, magazine, or newspaper"
        );
    }

    #[test]
    fn a_name_on_one_line_reads_back_as_itself() {
        for text in [
            "Okafor, Ada",
            "Hale, Tom, Jr.",
            "Harbor Historical Society",
            "Le Guin, Una K.",
        ] {
            let name = name_from_text(text).unwrap();
            assert_eq!(name_as_text(&name), text);
        }
        assert!(
            matches!(name_from_text(" Tamsin ").unwrap(), PersonName::Literal(n) if n.as_str() == "Tamsin")
        );
        assert!(matches!(
            name_from_text("Okafor ,  Ada").unwrap(),
            PersonName::Personal { family, given: Some(given), suffix: None }
                if family.as_str() == "Okafor" && given.as_str() == "Ada"
        ));
        assert_eq!(
            name_from_text("").unwrap_err().to_string(),
            "The name is empty."
        );
        assert_eq!(
            name_from_text("Okafor,").unwrap_err().to_string(),
            "The given name is empty."
        );
    }

    #[test]
    fn a_reading_is_a_day_or_only_a_year() {
        let day: Date = "2026-12-30".parse().unwrap();
        let mut form = ReadingForm::today(day);
        assert_eq!(form.finished, "12-30-2026");
        form.rating = Some(4);
        form.notes = " Slow start; worth it. ".into();
        let reading = form.to_details(None).unwrap();
        assert_eq!(reading.finished_on, Some(day));
        assert_eq!(reading.year_read.get(), 2026);
        assert_eq!(reading.rating.unwrap().get(), 4);
        assert_eq!(reading.notes.unwrap().as_str(), "Slow start; worth it.");

        form.finished = " 2015 ".into();
        form.rating = None;
        form.notes.clear();
        let reading = form.to_details(None).unwrap();
        assert_eq!((reading.year_read.get(), reading.finished_on), (2015, None));
        assert_eq!((reading.rating, reading.notes), (None, None));

        // Month first, with hyphens or slashes and with or without the
        // leading noughts, or year first.
        for typed in ["12-30-2026", "12/30/2026", " 12-30-2026 ", "2026-12-30"] {
            form.finished = typed.into();
            assert_eq!(form.to_details(None).unwrap().finished_on, Some(day));
        }
        form.finished = "1/5/2026".into();
        assert_eq!(
            form.to_details(None).unwrap().finished_on,
            Some("2026-01-05".parse().unwrap())
        );

        for wrong in [
            "",
            "last week",
            "2026-13-01x",
            "26",
            "2026-12",
            "12-30-26",
            "12-30",
            "12-30-2026-1",
            "+1-05-2026",
            "123-05-2026",
        ] {
            form.finished = wrong.into();
            assert_eq!(
                form.to_details(None).unwrap_err().to_string(),
                "The date finished must be a date, MM-DD-YYYY, or a year alone.",
                "{wrong:?}"
            );
        }
        for wrong in ["02-30-2026", "13-01-2026", "2026-02-30", "00-10-2026"] {
            form.finished = wrong.into();
            assert_eq!(
                form.to_details(None).unwrap_err().to_string(),
                "The date finished is a date that does not exist.",
                "{wrong:?}"
            );
        }
        form.finished = "2026".into();
        form.rating = Some(9);
        assert!(
            form.to_details(None)
                .unwrap_err()
                .to_string()
                .starts_with("The rating must be")
        );
    }

    #[test]
    fn every_field_of_every_kind_is_explained() {
        for kind in WorkType::ALL {
            for field in fields(*kind) {
                let help = field.help(*kind);
                assert!(help.len() > 20 && help.ends_with('.'), "{field:?} {kind:?}");
                assert!(!help.contains("  "), "{field:?} {kind:?}: {help:?}");
            }
        }
    }

    #[test]
    fn a_corrected_reading_keeps_its_place_in_its_year() {
        let old = full_reading();
        let form = ReadingForm::from_details(&old);
        assert_eq!(form.to_details(Some(&old)).unwrap(), old);
        // Moved to another year, the old place means nothing.
        let mut moved = form.clone();
        moved.finished = "2020".into();
        assert_eq!(moved.to_details(Some(&old)).unwrap().position_in_year, None);
        // A reading with only a year, kept in its year.
        let mut undated = old.clone();
        undated.finished_on = None;
        let form = ReadingForm::from_details(&undated);
        assert_eq!(form.finished, "2026");
        assert_eq!(form.to_details(Some(&undated)).unwrap(), undated);
    }
}
