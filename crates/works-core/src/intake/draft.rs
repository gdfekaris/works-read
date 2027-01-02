//! What the book catalog says about an edition, and the draft entry
//! made from the photos and the catalog together for the owner to
//! check. The photo of the book in hand is the better witness: the
//! catalog only fills what the photos did not show, and where the two
//! disagree the owner is told and the photo's reading stands.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Extracted;
use crate::describe::Suggestion;
use crate::library::form::{Field, PersonEntry, WorkForm};
use crate::{Line, Role};

/// The most authors kept from a catalog record.
pub const MAX_CATALOG_AUTHORS: usize = 20;

/// An edition as the catalog has it. Every part is a line of text
/// within the reading list's own limits; nothing else is kept from the
/// catalog's answer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogRecord {
    pub title: Option<Line>,
    pub subtitle: Option<Line>,
    /// Names as the catalog writes them, given names first.
    pub authors: Vec<Line>,
    pub publisher: Option<Line>,
    pub city: Option<Line>,
    /// The date of publication as the catalog writes it, which may be a
    /// year, a month and year, or a full date in words.
    pub published: Option<Line>,
    pub pages: Option<u32>,
}

impl CatalogRecord {
    /// Whether the catalog had the edition but said nothing usable.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The year in the catalog's date: its only run of exactly four
    /// digits, if it has just one.
    pub fn year(&self) -> Option<String> {
        let date = self.published.as_ref()?.as_str();
        let mut years = date
            .split(|c: char| !c.is_ascii_digit())
            .filter(|run| run.len() == 4);
        let year = years.next()?;
        years.next().is_none().then(|| year.to_owned())
    }

    /// The record as kept in the cache.
    pub fn to_stored(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// A record read back from the cache; nothing if it is not one the
    /// app wrote.
    pub fn from_stored(text: &str) -> Option<Self> {
        let record: Self = serde_json::from_str(text).ok()?;
        (record.authors.len() <= MAX_CATALOG_AUTHORS).then_some(record)
    }
}

/// Where a field of the draft came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Photo,
    Catalog,
    /// The model's own words about the work, not read from anything.
    Model,
}

impl Source {
    /// The words shown beside a field.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Photo => "read from the photos",
            Self::Catalog => "from the catalog",
            Self::Model => "written by the model",
        }
    }
}

/// A field the photos and the catalog give differently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub field: Field,
    pub photo: String,
    pub catalog: String,
}

/// How the catalog lookup went, for the owner to be told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Looked {
    /// No ISBN was read, so nothing was looked up.
    NoIsbn,
    /// The catalog has no edition with that ISBN.
    NotFound,
    /// The catalog could not be asked; the text says why.
    Failed(String),
    Found(CatalogRecord),
}

/// A draft entry: the form filled in, where each field came from, and
/// what the owner should look at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub form: WorkForm,
    pub sources: BTreeMap<Field, Source>,
    /// Whether the people on the form were read from the photos or
    /// taken from the catalog; nothing if there are none.
    pub people: Option<Source>,
    pub differences: Vec<Difference>,
    /// Sentences for the owner, most important first.
    pub notes: Vec<String>,
}

impl Draft {
    /// Adds what the model suggests for the work to the draft, marked
    /// as the model's own. A field the draft already fills is left.
    pub fn suggest(&mut self, suggestion: &Suggestion) {
        let mut filled = false;
        if let Some(description) = &suggestion.description
            && self.form.get(Field::Description).is_empty()
        {
            self.form.set(Field::Description, description.as_str());
            self.sources.insert(Field::Description, Source::Model);
            filled = true;
        }
        if !suggestion.categories.is_empty() && self.form.get(Field::Categories).is_empty() {
            self.form
                .set(Field::Categories, &suggestion.categories_text());
            self.sources.insert(Field::Categories, Source::Model);
            filled = true;
        }
        if filled {
            self.notes.push(
                "The description and categories were written by the model from what it knows \
                 of the book, not read from the photos. Check them."
                    .to_owned(),
            );
        }
        if suggestion.description_too_long {
            self.notes.push(
                "The model's description was longer than a description may be, so it was left \
                 out."
                    .to_owned(),
            );
        } else if suggestion.is_empty() {
            self.notes.push(
                "The model did not recognise the book well enough to describe it, so the \
                 description and categories are left to you."
                    .to_owned(),
            );
        }
    }

    /// Notes that no suggestion came, with the reason in words.
    pub fn not_suggested(&mut self, why: &str) {
        self.notes.push(format!(
            "No description or categories were drafted. {why} \u{201c}Suggest Description \
             and Categories\u{201d} below asks again."
        ));
    }
}

/// Letters and digits only, lowered, for telling a real difference from
/// one of punctuation, spacing, or capitals.
fn essence(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether two readings of a field say the same thing. A publisher or a
/// title that one source gives more fully than the other is the same.
fn agree(field: Field, photo: &str, catalog: &str) -> bool {
    let (photo, catalog) = (essence(photo), essence(catalog));
    match field {
        Field::Publisher | Field::Title => photo.contains(&catalog) || catalog.contains(&photo),
        _ => photo == catalog,
    }
}

/// A catalog name, given names first, as a person on the form: the
/// last word is taken as the family name, for the owner to correct.
fn person(name: &Line) -> PersonEntry {
    let mut entry = PersonEntry::new(Role::Author);
    match name.as_str().rsplit_once(' ') {
        Some((given, family)) => {
            entry.family = family.to_owned();
            entry.given = given.trim().to_owned();
        }
        None => entry.family = name.to_string(),
    }
    entry
}

/// Makes the draft from what was read and how the lookup went.
pub fn draft(extracted: &Extracted, looked: &Looked) -> Draft {
    let mut form = extracted.to_form();
    let mut sources = BTreeMap::new();
    for (field, _) in &extracted.texts {
        sources.insert(*field, Source::Photo);
    }
    if extracted.isbn.is_some() {
        sources.insert(Field::Isbn, Source::Photo);
    }
    let mut people = (!extracted.people.is_empty()).then_some(Source::Photo);
    let mut differences = Vec::new();
    let mut notes = Vec::new();
    if extracted.is_empty() {
        notes.push("Nothing could be read from the photos.".to_owned());
    }
    if extracted.isbn_misread {
        notes.push(
            "An ISBN was read from the photos but its check digit fails, so it was left out. \
             Type it from the book."
                .to_owned(),
        );
    }
    match looked {
        Looked::NoIsbn => {
            notes.push("No ISBN was read, so the catalog was not asked.".to_owned());
        }
        Looked::NotFound => {
            notes.push("The catalog has no edition with this ISBN.".to_owned());
        }
        Looked::Failed(why) => {
            notes.push(format!("The catalog was not checked: {why}."));
        }
        Looked::Found(record) => {
            let year = record.year();
            let pages = record.pages.map(|pages| pages.to_string());
            let offered: [(Field, Option<&str>); 6] = [
                (Field::Title, record.title.as_ref().map(Line::as_str)),
                (Field::Subtitle, record.subtitle.as_ref().map(Line::as_str)),
                (
                    Field::Publisher,
                    record.publisher.as_ref().map(Line::as_str),
                ),
                (Field::City, record.city.as_ref().map(Line::as_str)),
                (Field::Published, year.as_deref()),
                (Field::PageCount, pages.as_deref()),
            ];
            for (field, catalog) in offered {
                let Some(catalog) = catalog else { continue };
                let photo = form.get(field).to_owned();
                if photo.is_empty() {
                    form.set(field, catalog);
                    sources.insert(field, Source::Catalog);
                } else if !agree(field, &photo, catalog) {
                    differences.push(Difference {
                        field,
                        photo,
                        catalog: catalog.to_owned(),
                    });
                }
            }
            if people.is_none() && !record.authors.is_empty() {
                form.people = record.authors.iter().map(person).collect();
                people = Some(Source::Catalog);
                notes.push(
                    "The names are from the catalog, split into family and given names by \
                     guess. Check them."
                        .to_owned(),
                );
            }
            if differences.is_empty() {
                notes.push("The catalog agrees with what was read.".to_owned());
            } else {
                notes.insert(
                    0,
                    "The catalog differs from the photos, as listed. The photos' reading was \
                     kept; check it against the book."
                        .to_owned(),
                );
            }
        }
    }
    Draft {
        form,
        sources,
        people,
        differences,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{
        "title": "Low Tide", "subtitle": null, "publisher": "Northlight Press",
        "city": null, "year_published": "2019", "year_first_published": null,
        "edition": null, "volume": null, "series": null, "isbn": "9780306406157",
        "people": [{"role": "author", "family_name": "Okafor", "given_names": "Ada",
                    "suffix": null}]}"#;

    fn line(text: &str) -> Option<Line> {
        Some(Line::new(text).unwrap())
    }

    fn read() -> Extracted {
        Extracted::from_answer(ANSWER).unwrap()
    }

    fn record() -> CatalogRecord {
        CatalogRecord {
            title: line("Low tide"),
            subtitle: line("a year on the harbor"),
            authors: vec![Line::new("Ada Okafor").unwrap()],
            publisher: line("Northlight"),
            city: line("Lakeland"),
            published: line("March 2019"),
            pages: Some(212),
        }
    }

    #[test]
    fn the_catalog_fills_only_what_the_photos_did_not_show() {
        let draft = draft(&read(), &Looked::Found(record()));
        // Read from the photos, and left as read.
        assert_eq!(draft.form.get(Field::Title), "Low Tide");
        assert_eq!(draft.form.get(Field::Publisher), "Northlight Press");
        assert_eq!(draft.sources[&Field::Title], Source::Photo);
        assert_eq!(draft.sources[&Field::Isbn], Source::Photo);
        // Not in the photos, so taken from the catalog and marked.
        assert_eq!(draft.form.get(Field::City), "Lakeland");
        assert_eq!(draft.form.get(Field::Subtitle), "a year on the harbor");
        assert_eq!(draft.form.get(Field::PageCount), "212");
        assert_eq!(draft.sources[&Field::City], Source::Catalog);
        assert_eq!(draft.sources[&Field::PageCount], Source::Catalog);
        // The people read from the photos stand.
        assert_eq!(draft.people, Some(Source::Photo));
        assert_eq!(draft.form.people[0].family, "Okafor");
        // Capitals and a fuller name are not differences.
        assert!(draft.differences.is_empty());
        assert_eq!(draft.notes, ["The catalog agrees with what was read."]);
        // The draft is a sound entry.
        assert!(draft.form.to_details().is_ok());
    }

    #[test]
    fn a_disagreement_is_shown_and_the_photo_stands() {
        let mut other = record();
        other.published = line("2011");
        other.publisher = line("Harbor House");
        let draft = draft(&read(), &Looked::Found(other));
        assert_eq!(draft.form.get(Field::Published), "2019");
        assert_eq!(draft.form.get(Field::Publisher), "Northlight Press");
        assert_eq!(
            draft.differences,
            [
                Difference {
                    field: Field::Publisher,
                    photo: "Northlight Press".into(),
                    catalog: "Harbor House".into()
                },
                Difference {
                    field: Field::Published,
                    photo: "2019".into(),
                    catalog: "2011".into()
                },
            ]
        );
        assert!(draft.notes[0].starts_with("The catalog differs"));
    }

    #[test]
    fn with_no_people_in_the_photos_the_catalogs_are_offered_as_a_guess() {
        let mut nobody = read();
        nobody.people.clear();
        let mut many = record();
        many.authors = vec![
            Line::new("George C. Abbot Jr.").unwrap(),
            Line::new("Harbor Historical Society").unwrap(),
            Line::new("Varga").unwrap(),
        ];
        let draft = draft(&nobody, &Looked::Found(many));
        assert_eq!(draft.people, Some(Source::Catalog));
        let names: Vec<(&str, &str)> = draft
            .form
            .people
            .iter()
            .map(|p| (p.family.as_str(), p.given.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("Jr.", "George C. Abbot"),
                ("Society", "Harbor Historical"),
                ("Varga", "")
            ]
        );
        assert!(draft.notes.iter().any(|note| note.contains("by guess")));
    }

    #[test]
    fn each_way_the_lookup_can_go_is_said() {
        for (looked, words) in [
            (Looked::NoIsbn, "No ISBN was read"),
            (Looked::NotFound, "no edition with this ISBN"),
            (
                Looked::Failed("the service could not be reached".into()),
                "The catalog was not checked: the service could not be reached.",
            ),
        ] {
            let draft = draft(&read(), &looked);
            assert!(
                draft.notes.iter().any(|note| note.contains(words)),
                "{words}"
            );
            assert!(draft.differences.is_empty());
            assert_eq!(draft.form, read().to_form());
            assert!(draft.sources.values().all(|s| *s == Source::Photo));
        }
        let mut misread = read();
        misread.isbn = None;
        misread.isbn_misread = true;
        let draft = draft(&misread, &Looked::NoIsbn);
        assert!(draft.notes[0].contains("check digit fails"));
        let nothing = draft_of_nothing();
        assert_eq!(nothing.notes[0], "Nothing could be read from the photos.");
        assert_eq!(nothing.people, None);
    }

    fn draft_of_nothing() -> Draft {
        draft(&Extracted::default(), &Looked::NoIsbn)
    }

    #[test]
    fn the_year_is_found_in_the_catalogs_many_ways_of_writing_a_date() {
        for (date, year) in [
            ("2019", Some("2019")),
            ("March 2019", Some("2019")),
            ("Mar 5, 2019", Some("2019")),
            ("2019-03-05", Some("2019")),
            ("c1987", Some("1987")),
            ("[1987?]", Some("1987")),
            ("1987, 1990", None),
            ("19871990", None),
            ("in the spring", None),
            ("87", None),
        ] {
            let mut record = record();
            record.published = line(date);
            assert_eq!(record.year().as_deref(), year, "{date}");
        }
        assert_eq!(CatalogRecord::default().year(), None);
    }

    #[test]
    fn a_record_goes_into_the_cache_and_comes_back() {
        let stored = record().to_stored();
        assert_eq!(CatalogRecord::from_stored(&stored), Some(record()));
        let empty = CatalogRecord::default();
        assert!(empty.is_empty());
        assert_eq!(CatalogRecord::from_stored(&empty.to_stored()), Some(empty));
        // What the app did not write is not trusted.
        let long = format!(r#"{{"title": "{}"}}"#, "x".repeat(Line::MAX_CHARS + 1));
        let many = format!(
            r#"{{"title":null,"subtitle":null,"authors":[{}],"publisher":null,"city":null,"published":null,"pages":null}}"#,
            vec!["\"A\""; MAX_CATALOG_AUTHORS + 1].join(",")
        );
        for bad in [
            "",
            "null",
            "[]",
            r#"{"title": 7}"#,
            &long,
            &many,
            &stored.replace("\"pages\"", "\"extra\":1,\"pages\""),
            &stored.replace("212", "-1"),
            &stored.replace("Lakeland", "Lake\\nland"),
        ] {
            assert_eq!(CatalogRecord::from_stored(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_the_model_suggests_is_added_and_marked_as_its_own() {
        use crate::describe::Suggestion;

        let mut drafted = draft(&read(), &Looked::Found(record()));
        assert!(!drafted.sources.contains_key(&Field::Description));
        let suggestion = Suggestion {
            description: Some(crate::Prose::new("A year on a harbor.").unwrap()),
            description_too_long: false,
            categories: vec!["Nonfiction".to_owned(), "Memoir".to_owned()],
        };
        drafted.suggest(&suggestion);
        assert_eq!(drafted.sources[&Field::Description], Source::Model);
        assert_eq!(drafted.sources[&Field::Categories], Source::Model);
        assert_eq!(drafted.sources[&Field::Title], Source::Photo);
        assert_eq!(drafted.form.get(Field::Description), "A year on a harbor.");
        assert_eq!(drafted.form.get(Field::Categories), "Nonfiction, Memoir");
        assert!(
            (drafted.notes.iter())
                .any(|note| note.contains("written by the model") && note.contains("Check them"))
        );
    }

    #[test]
    fn a_suggestion_that_did_not_come_is_said_and_nothing_filled() {
        let mut unknown = draft(&read(), &Looked::NoIsbn);
        unknown.suggest(&crate::describe::Suggestion::default());
        assert_eq!(unknown.form.get(Field::Description), "");
        assert!(!unknown.sources.contains_key(&Field::Categories));
        assert!((unknown.notes.iter()).any(|note| note.contains("did not recognise")));

        let mut long = draft(&read(), &Looked::NoIsbn);
        long.suggest(&crate::describe::Suggestion {
            description_too_long: true,
            categories: vec!["Memoir".to_owned()],
            ..Default::default()
        });
        assert_eq!(long.form.get(Field::Categories), "Memoir");
        assert!(long.notes.iter().any(|note| note.contains("left out")));

        let mut failed = draft(&read(), &Looked::NoIsbn);
        let before = failed.form.clone();
        failed.not_suggested("The model was not asked: the ceiling was reached.");
        assert_eq!(failed.form, before);
        assert!(
            (failed.notes.iter())
                .any(|note| note.contains("the ceiling") && note.contains("Suggest"))
        );
    }
}
