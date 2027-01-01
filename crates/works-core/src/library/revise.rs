//! Corrections to works already on the list, read from a file.
//!
//! Where many entries need the same kind of correcting, typing each
//! into the form is slow. A corrections file says, for each work, what
//! the form would hold once corrected. Every correction passes the
//! form's own checks, and the file is applied whole or not at all.
//!
//! Each correction also gives the citation the work shows now. A file
//! made from an older state of the list therefore cannot write over
//! something corrected since: it is refused.
//!
//! The file is JSON:
//!
//! ```json
//! {
//!   "format": "works-read corrections",
//!   "version": 1,
//!   "corrections": [
//!     {
//!       "work": "2f1c0f0e-8a3b-4c56-9d1e-7b8a9c0d1e2f",
//!       "was": "Okafor, Ada. The Salt Road. Boston: Harbor. 2019. Print.",
//!       "type": "book",
//!       "format": "print",
//!       "people": [{ "role": "author", "name": "Okafor, Ada" }],
//!       "title": "The Salt Road",
//!       "publisher": "Harbor",
//!       "city": "Boston",
//!       "published": "2019",
//!       "remarks": ["The year followed a full stop, not a comma."]
//!     }
//!   ]
//! }
//! ```
//!
//! `work` is the work's permanent identity, as a data file gives it.
//! `was` is its citation as the list shows it, in plain text. `type`
//! and `format` take the words a data file uses; `format` is `print`
//! when left out. A name is written as on the form: "Family, Given",
//! "Family, Given, Jr.", or a single name as it stands. The text
//! fields are the form's: `title`, `subtitle`, `part_of`, `number`,
//! `pages`, `publisher`, `publisher_short`, `city`, `published`,
//! `first_published`, `accessed`, `edition`, `volume`, `series`,
//! `medium`, `isbn`, `language`, `page_count`, `description`, `notes`,
//! and `cite_as`.
//! `remarks` are for whoever reviews the file, and are not stored.
//!
//! A correction states the whole work: a field it leaves out is left
//! empty. Only the work's categories and the soft facts recorded
//! about it are carried over. A corrected work is no longer marked as
//! needing review.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::Read;
use std::path::Path;

use serde::Deserialize;

use super::form::{Field, WorkForm, name_from_text};
use crate::mla::{Citation, Style, cite};
use crate::model::{Contributor, Work, WorkDetails};
use crate::text::{Invalid, Prose};
use crate::{Error, Format, Role, Uid, WorkType};

/// The largest corrections file read. A correction is a few hundred
/// bytes, so this is room for many thousands.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The most corrections one file may hold.
pub const MAX_CORRECTIONS: usize = 10_000;

const FORMAT: &str = "works-read corrections";
const VERSION: u32 = 1;

/// Why a corrections file was refused. Nothing is changed by a file
/// that is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The file is larger than any corrections file would be.
    TooLarge,
    /// The file is not JSON of the shape described above.
    Unreadable {
        line: usize,
        column: usize,
        what: String,
    },
    /// The file does not say it is a corrections file.
    NotCorrections,
    /// The file is of a version this app does not know.
    Version(u32),
    /// It holds more corrections than a file may.
    TooMany,
    /// Two corrections are for the same work.
    Twice { number: usize },
    /// No work on the list has the identity a correction names.
    NotOnList { number: usize },
    /// The work no longer shows the citation the correction expects.
    Changed { number: usize, shows: String },
    /// What the correction says the work should hold was refused.
    Invalid { number: usize, invalid: Invalid },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => write!(f, "The corrections file is too large to be one."),
            Self::Unreadable { line, column, what } => write!(
                f,
                "The corrections file could not be read at line {line}, column {column}: {what}."
            ),
            Self::NotCorrections => write!(f, "The file is not a works-read corrections file."),
            Self::Version(found) => write!(
                f,
                "The corrections file is of version {found}, and this app reads version {VERSION}."
            ),
            Self::TooMany => write!(f, "The file holds more than {MAX_CORRECTIONS} corrections."),
            Self::Twice { number } => write!(
                f,
                "Correction {number} is for a work an earlier correction already changes."
            ),
            Self::NotOnList { number } => {
                write!(
                    f,
                    "Correction {number} is for a work that is not on the list."
                )
            }
            Self::Changed { number, shows } => write!(
                f,
                "Correction {number} expects a citation the work no longer shows. It shows: {shows}"
            ),
            Self::Invalid { number, invalid } => write!(f, "Correction {number}: {invalid}"),
        }
    }
}

impl std::error::Error for Problem {}

fn print() -> Format {
    Format::Print
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: String,
    version: u32,
    corrections: Vec<Stated>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Credit {
    role: Role,
    name: String,
}

/// One correction as the file states it. Everything is text until it
/// has passed the form's checks.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stated {
    work: Uid,
    was: String,
    #[serde(rename = "type")]
    kind: WorkType,
    #[serde(default = "print")]
    format: Format,
    #[serde(default)]
    people: Vec<Credit>,
    title: String,
    #[serde(default)]
    subtitle: String,
    #[serde(default)]
    part_of: String,
    #[serde(default)]
    number: String,
    #[serde(default)]
    pages: String,
    #[serde(default)]
    publisher: String,
    #[serde(default)]
    publisher_short: String,
    #[serde(default)]
    city: String,
    #[serde(default)]
    published: String,
    #[serde(default)]
    first_published: String,
    #[serde(default)]
    accessed: String,
    #[serde(default)]
    edition: String,
    #[serde(default)]
    volume: String,
    #[serde(default)]
    series: String,
    #[serde(default)]
    medium: String,
    #[serde(default)]
    isbn: String,
    #[serde(default)]
    language: String,
    #[serde(default)]
    page_count: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    cite_as: String,
    #[serde(default)]
    remarks: Vec<String>,
}

impl Stated {
    /// The form's text fields, each with what the correction gives it.
    fn text(&self) -> [(Field, &str); 21] {
        [
            (Field::Title, &self.title),
            (Field::Subtitle, &self.subtitle),
            (Field::PartOf, &self.part_of),
            (Field::Number, &self.number),
            (Field::Location, &self.pages),
            (Field::Publisher, &self.publisher),
            (Field::PublisherShort, &self.publisher_short),
            (Field::City, &self.city),
            (Field::Published, &self.published),
            (Field::FirstPublished, &self.first_published),
            (Field::Accessed, &self.accessed),
            (Field::Edition, &self.edition),
            (Field::Volume, &self.volume),
            (Field::Series, &self.series),
            (Field::Medium, &self.medium),
            (Field::Isbn, &self.isbn),
            (Field::Language, &self.language),
            (Field::PageCount, &self.page_count),
            (Field::Description, &self.description),
            (Field::Notes, &self.notes),
            (Field::CiteAs, &self.cite_as),
        ]
        .map(|(field, text)| (field, text.as_str()))
    }

    /// The work as corrected: the form filled in from the correction
    /// and checked as the form checks what is typed into it.
    fn corrected(&self, now: &WorkDetails) -> Result<WorkDetails, Invalid> {
        // Starting from the work as it is carries over its categories
        // and the soft facts the form does not show.
        let mut form = WorkForm::from_details(now);
        form.kind = self.kind;
        form.format = self.format;
        form.needs_review = false;
        form.people.clear();
        for (field, text) in self.text() {
            form.set(field, text);
        }
        let mut work = form.to_details()?;
        for credit in &self.people {
            work.contributors.push(Contributor {
                name: name_from_text(&credit.name)?,
                role: credit.role,
            });
        }
        work.check()?;
        Ok(work)
    }
}

/// A corrections file that has been read but not yet held against the
/// list.
#[derive(Debug)]
pub struct Corrections(Vec<Stated>);

/// One work as it is and as a correction would leave it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    pub work: Work,
    pub corrected: WorkDetails,
    /// What the file says to whoever reviews it.
    pub remarks: Vec<Prose>,
}

impl Corrections {
    /// Reads the text of a corrections file.
    pub fn from_json(text: &[u8]) -> Result<Self, Problem> {
        if u64::try_from(text.len()).map_or(true, |n| n > MAX_BYTES) {
            return Err(Problem::TooLarge);
        }
        let file: File = serde_json::from_slice(text).map_err(|e| Problem::Unreadable {
            line: e.line(),
            column: e.column(),
            what: e.to_string(),
        })?;
        if file.format != FORMAT {
            return Err(Problem::NotCorrections);
        }
        if file.version != VERSION {
            return Err(Problem::Version(file.version));
        }
        if file.corrections.len() > MAX_CORRECTIONS {
            return Err(Problem::TooMany);
        }
        Ok(Self(file.corrections))
    }

    /// Reads the corrections file at `path`.
    pub fn read_from(path: &Path) -> Result<Result<Self, Problem>, Error> {
        let mut text = Vec::new();
        std::fs::File::open(path)
            // One byte past the limit is enough to know it was passed.
            .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut text))
            .map_err(|e| Error::file("read the corrections file", path, e))?;
        Ok(Self::from_json(&text))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Holds every correction against the works on the list, and gives
    /// each work as it is and as it would become. The first correction
    /// that does not fit refuses the whole file.
    pub fn plan(&self, works: &[Work]) -> Result<Vec<Revision>, Problem> {
        let listed: BTreeMap<Uid, &Work> = works.iter().map(|work| (work.uid, work)).collect();
        let mut seen = BTreeSet::new();
        let mut revisions = Vec::with_capacity(self.0.len());
        for (number, stated) in (1..).zip(&self.0) {
            if !seen.insert(stated.work) {
                return Err(Problem::Twice { number });
            }
            let work = *listed
                .get(&stated.work)
                .ok_or(Problem::NotOnList { number })?;
            let shows = cite(&work.details, Style::Mla7).plain();
            if shows != stated.was {
                return Err(Problem::Changed { number, shows });
            }
            let invalid = |invalid| Problem::Invalid { number, invalid };
            let remarks = stated
                .remarks
                .iter()
                .map(|remark| Prose::new(remark).map_err(|why| Invalid::new("remark", why)))
                .collect::<Result<Vec<_>, _>>()
                .map_err(invalid)?;
            revisions.push(Revision {
                work: work.clone(),
                corrected: stated.corrected(&work.details).map_err(invalid)?,
                remarks,
            });
        }
        Ok(revisions)
    }
}

/// A page for reading through what a corrections file would do: for
/// each work, the citation it shows now and the one it would show,
/// with the description and notes it would carry and the file's
/// remarks.
///
/// The page holds the owner's own entries, so whoever writes it to
/// disk keeps it as private as the list.
pub fn review_page(revisions: &[Revision]) -> String {
    let text = |plain: &str| {
        let mut citation = Citation::new();
        citation.push(plain);
        citation.html()
    };
    let mut entries = String::new();
    for (number, revision) in (1..).zip(revisions) {
        let kind = |work: &WorkDetails| match work.format {
            Format::Print => work.work_type.as_str().to_owned(),
            other => format!("{}, {}", work.work_type.as_str(), other.as_str()),
        };
        entries.push_str(&format!(
            "<div class=\"e\"><div class=\"why\">{number}. {}</div>\
             <p class=\"was\">{}</p><p>{}</p>\n",
            text(&kind(&revision.corrected)),
            cite(&revision.work.details, Style::Mla7).html(),
            cite(&revision.corrected, Style::Mla7).html(),
        ));
        if let Some(description) = &revision.corrected.description {
            entries.push_str(&format!(
                "<div class=\"n\">Description: {}</div>\n",
                text(description.as_str())
            ));
        }
        if let Some(notes) = &revision.corrected.notes {
            entries.push_str(&format!(
                "<div class=\"n\">Notes: {}</div>\n",
                text(notes.as_str())
            ));
        }
        for remark in &revision.remarks {
            entries.push_str(&format!(
                "<div class=\"r\">{}</div>\n",
                text(remark.as_str())
            ));
        }
        entries.push_str("</div>\n");
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n\
         <title>works-read: corrections</title>\n<style>\n\
         body {{ font: 16px/1.45 Georgia, serif; max-width: 52em; margin: 2em auto; padding: 0 1em; }}\n\
         h1 {{ font-size: 1.4em; }}\n\
         .e {{ margin: 1.4em 0; }}\n\
         .why {{ font: 12px/1.4 sans-serif; color: #666; }}\n\
         p {{ margin: 0.15em 0; padding-left: 2em; text-indent: -2em; }}\n\
         .was {{ color: #777; }}\n\
         .n, .r {{ font: 13px/1.4 sans-serif; margin: 0.2em 0 0 2em; white-space: pre-wrap; }}\n\
         .r {{ color: #8a4b00; }}\n\
         </style></head><body>\n<h1>Corrections ({})</h1>\n\
         <p style=\"padding:0;text-indent:0\">In grey, each entry as the list shows it now; below \
         it, the citation it would show once corrected, then the description and notes it \
         would carry and \
         anything to look at before agreeing.</p>\n{entries}</body></html>\n",
        revisions.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{author, line};
    use crate::{Attribute, AttributeSource, Database, ReadingDetails, Timestamp, Year};

    const ID: &str = "2f1c0f0e-8a3b-4c56-9d1e-7b8a9c0d1e2f";

    /// A work kept as it was written, as an import leaves one it could
    /// not read.
    fn as_written() -> Work {
        let mut details = WorkDetails::new(line("The Salt Road"));
        details.citation_override = Some(line(
            "Okafor, Ada. *The Salt Road*. Boston: Harbor. 2019. Print.",
        ));
        details.needs_review = true;
        details.categories = vec![line("Fiction")];
        details.attributes = vec![Attribute {
            key: line("genre"),
            value: line("novel"),
            source: AttributeSource::Model,
            confirmed: false,
        }];
        let at = Timestamp::from_unix(1_798_639_509).unwrap();
        Work {
            id: crate::WorkId(1),
            uid: ID.parse().unwrap(),
            details,
            created_at: at,
            updated_at: at,
            deleted_at: None,
        }
    }

    fn file(corrections: &str) -> Vec<u8> {
        format!(
            "{{\"format\": \"works-read corrections\", \"version\": 1, \
             \"corrections\": [{corrections}]}}"
        )
        .into_bytes()
    }

    const WAS: &str = "Okafor, Ada. The Salt Road. Boston: Harbor. 2019. Print.";

    /// One correction to that work, as JSON. Each of `changes` is a
    /// key and its value as JSON, which takes the place of the usual
    /// value for that key or is added.
    fn correction(changes: &[(&str, &str)]) -> String {
        let id = format!("\"{ID}\"");
        let was = format!("\"{WAS}\"");
        let mut pairs = vec![
            ("work", id.as_str()),
            ("was", was.as_str()),
            ("type", "\"book\""),
            (
                "people",
                "[{\"role\": \"author\", \"name\": \"Okafor, Ada\"}]",
            ),
            ("title", "\"The Salt Road\""),
            ("publisher", "\"Harbor\""),
            ("city", "\"Boston\""),
            ("published", "\"2019\""),
        ];
        for change in changes {
            match pairs.iter_mut().find(|(key, _)| *key == change.0) {
                Some(pair) => pair.1 = change.1,
                None => pairs.push(*change),
            }
        }
        let pairs: Vec<String> = (pairs.iter())
            .map(|(key, value)| format!("\"{key}\": {value}"))
            .collect();
        format!("{{{}}}", pairs.join(", "))
    }

    fn planned(corrections: &str) -> Result<Vec<Revision>, Problem> {
        Corrections::from_json(&file(corrections))?.plan(&[as_written()])
    }

    #[test]
    fn a_correction_becomes_the_work_the_form_would_make() {
        let stated = correction(&[("remarks", "[\"Look at the year.\"]")]);
        let revisions = planned(&stated).unwrap();
        let [revision] = &revisions[..] else {
            panic!("one correction, one revision");
        };
        let work = &revision.corrected;
        assert_eq!(
            cite(work, Style::Mla7).plain(),
            "Okafor, Ada. The Salt Road. Boston: Harbor, 2019. Print."
        );
        assert_eq!(work.contributors, vec![author("Okafor", "Ada")]);
        assert_eq!(work.citation_override, None);
        assert!(!work.needs_review);
        assert_eq!(revision.remarks[0].as_str(), "Look at the year.");
    }

    #[test]
    fn categories_and_soft_facts_are_carried_over() {
        let revisions = planned(&correction(&[])).unwrap();
        let before = as_written().details;
        assert_eq!(revisions[0].corrected.categories, before.categories);
        assert_eq!(revisions[0].corrected.attributes, before.attributes);
    }

    #[test]
    fn a_field_left_out_is_left_empty() {
        let mut work = as_written();
        work.details.series = Some(line("Northern Voices"));
        let revisions = Corrections::from_json(&file(&correction(&[])))
            .unwrap()
            .plan(&[work])
            .unwrap();
        assert_eq!(revisions[0].corrected.series, None);
    }

    #[test]
    fn a_work_changed_since_the_file_was_made_refuses_it() {
        let mut work = as_written();
        work.details.citation_override = Some(line("Okafor, Ada. *The Salt Road*. Print."));
        let refused = Corrections::from_json(&file(&correction(&[])))
            .unwrap()
            .plan(&[work]);
        assert_eq!(
            refused,
            Err(Problem::Changed {
                number: 1,
                shows: "Okafor, Ada. The Salt Road. Print.".into()
            })
        );
    }

    #[test]
    fn a_work_not_on_the_list_or_named_twice_refuses_it() {
        let refused = Corrections::from_json(&file(&correction(&[])))
            .unwrap()
            .plan(&[]);
        assert_eq!(refused, Err(Problem::NotOnList { number: 1 }));
        let twice = format!("{}, {}", correction(&[]), correction(&[]));
        assert_eq!(planned(&twice), Err(Problem::Twice { number: 2 }));
    }

    #[test]
    fn what_the_form_would_refuse_is_refused_with_its_number() {
        for change in [
            ("published", "\"next year\""),
            ("isbn", "\"123\""),
            ("title", "\"\""),
            ("people", "[{\"role\": \"author\", \"name\": \"\"}]"),
            ("remarks", "[\"a\\u0007b\"]"),
        ] {
            assert!(
                matches!(
                    planned(&correction(&[change])),
                    Err(Problem::Invalid { number: 1, .. })
                ),
                "{change:?}"
            );
        }
    }

    #[test]
    fn a_file_of_another_shape_is_refused() {
        let read = |text: &[u8]| Corrections::from_json(text).map(|c| c.len());
        assert!(matches!(read(b"not json"), Err(Problem::Unreadable { .. })));
        assert_eq!(
            read(b"{\"format\": \"something else\", \"version\": 1, \"corrections\": []}"),
            Err(Problem::NotCorrections)
        );
        assert_eq!(
            read(b"{\"format\": \"works-read corrections\", \"version\": 2, \"corrections\": []}"),
            Err(Problem::Version(2))
        );
        // A word the file format does not have, a kind of work there
        // is not, and an identity that is not one.
        for change in [
            ("colour", "\"red\""),
            ("type", "\"scroll\""),
            ("work", "\"7\""),
        ] {
            assert!(
                matches!(
                    read(&file(&correction(&[change]))),
                    Err(Problem::Unreadable { .. })
                ),
                "{change:?}"
            );
        }
        let large = vec![b' '; usize::try_from(MAX_BYTES).unwrap() + 1];
        assert_eq!(read(&large), Err(Problem::TooLarge));
    }

    #[test]
    fn the_page_shows_both_citations_and_treats_everything_as_text() {
        let stated = correction(&[
            ("title", "\"The <i>Salt</i> Road\""),
            ("description", "\"A <em>caravan</em> crosses.\""),
            ("notes", "\"<b>Lent</b> by Ben.\""),
            ("remarks", "[\"<script>x</script>\"]"),
        ]);
        let page = review_page(&planned(&stated).unwrap());
        assert!(page.contains(
            "<p class=\"was\">Okafor, Ada. <i>The Salt Road</i>. Boston: Harbor. 2019. Print.</p>"
        ));
        assert!(
            page.contains("<i>The &lt;i&gt;Salt&lt;/i&gt; Road</i>. Boston: Harbor, 2019. Print.")
        );
        assert!(page.contains("Description: A &lt;em&gt;caravan&lt;/em&gt; crosses."));
        assert!(page.contains("Notes: &lt;b&gt;Lent&lt;/b&gt; by Ben."));
        assert!(page.contains("&lt;script&gt;x&lt;/script&gt;"));
        assert!(!page.contains("<script>") && !page.contains("<b>") && !page.contains("<em>"));
    }

    #[test]
    fn corrections_are_written_to_the_list_together() {
        let db = Database::open_in_memory().unwrap();
        let at = Timestamp::from_unix(1_798_639_509).unwrap();
        let reading = ReadingDetails::in_year(Year::new(2020).unwrap());
        let (first, _) = db.add_entry(&as_written().details, &reading, at).unwrap();
        let works: Vec<Work> = db.entries().unwrap().into_iter().map(|e| e.work).collect();
        let stated = correction(&[]).replace(ID, &works[0].uid.to_string());
        let revisions = Corrections::from_json(&file(&stated))
            .unwrap()
            .plan(&works)
            .unwrap();

        // With one that cannot be written, none is.
        let missing = (crate::WorkId(999), revisions[0].corrected.clone());
        let both = [(first, revisions[0].corrected.clone()), missing];
        assert!(db.revise(&both, at).is_err());
        assert!(db.work(first).unwrap().details.needs_review);

        db.revise(&both[..1], at).unwrap();
        let after = db.work(first).unwrap().details;
        assert_eq!(after, revisions[0].corrected);
        assert_eq!(
            cite(&after, Style::Mla7).plain(),
            "Okafor, Ada. The Salt Road. Boston: Harbor, 2019. Print."
        );
    }
}
