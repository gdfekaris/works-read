//! The data file: the whole reading list as one JSON document, for
//! keeping a copy outside the app and for moving to another machine.
//!
//! # The format, version 4
//!
//! Version 2 is version 1 with two more roles, foreword and afterword.
//! Version 3 is version 2 with one more, the author of the book a
//! piece is in. Version 4 is version 3 with a `description` on each
//! work. A file of an earlier version is read as it is, and its works
//! have no description.
//!
//! The file is UTF-8 JSON, one object:
//!
//! ```text
//! {
//!   "format": "works-read data",
//!   "version": 4,
//!   "exported_at": "2026-12-30T14:05:09Z",
//!   "people": [...], "categories": [...], "works": [...],
//!   "readings": [...], "legacy_entries": [...]
//! }
//! ```
//!
//! Every record has a `uuid`: a random identity in the usual lower-case
//! hyphenated form, given when the record was made and never changed.
//! Records refer to each other by it. Each list is sorted by `uuid`,
//! so the same data always gives the same file. A field with no value
//! is `null`. Moments are UTC, `YYYY-MM-DDTHH:MM:SSZ`; dates are
//! `YYYY-MM-DD`.
//!
//! - **people**: either `literal_name` (an organisation, or a single
//!   name, cited as it stands) or `family_name` with optional
//!   `given_names` and `suffix`.
//! - **categories**: `name`. The owner's own headings.
//! - **works**: one thing that can be cited. `work_type` is one of
//!   book, article, essay, story, poem, film, performance, television,
//!   recording, web, other. `format` is print, ebook, or audiobook.
//!   Then the citation's parts: `title`, `subtitle`, `container_title`
//!   and `container_number` (the journal or anthology the work is in),
//!   `location` (pages or venue), `publication_date` (as exactly as
//!   known: `YYYY`, `YYYY-MM`, or `YYYY-MM-DD`), `accessed_on` (the
//!   date a web page was read), `publisher` (as printed),
//!   `publisher_short` (as cited), `publication_city`,
//!   `original_publication` (a year, or years such as `1964-66`),
//!   `edition_statement`, `volume`,
//!   `series`, `medium`, `isbn13` (13 digits), `language`,
//!   `page_count`, `description` (what the work is and is about),
//!   `notes`, `citation_override` (a citation typed by
//!   hand, in which asterisks mark italics), `needs_review`.
//!   `contributors` lists, in the order printed on the work, a
//!   `person` (a uuid from people) and a `role`: author, book_author
//!   (who wrote the book that a piece by someone else is in), editor,
//!   translator, illustrator, narrator, introduction, foreword,
//!   afterword, director,
//!   performer, or for a comic writer, artist, penciller, inker,
//!   colorist, or letterer. `categories` lists uuids from categories.
//!   `attributes` are soft facts for statistics, each a `key`, a
//!   `value`, a `source` (owner, catalog, or model) and whether the
//!   owner `confirmed` it. `deleted_at` is set if the work is in the
//!   trash.
//! - **readings**: one occasion of finishing a `work` (a uuid from
//!   works): `year_read`, `finished_on` (a date in that year, if
//!   known), `position_in_year` (order among undated readings),
//!   `rating` (1 to 5), `notes`, `deleted_at`.
//! - **legacy_entries**: entries of the document the list was first
//!   kept in, exactly as found: `source_file`, `source_hash`,
//!   `position` in the document, `year_read`, `original_text`,
//!   `italic_runs` (pairs of start and end, counted in characters, of
//!   the italic stretches of the text), `status` (parsed, needs_review,
//!   or skipped), `skip_reason`, and the `reading` it became, if any.
//!
//! The file is read as untrusted: it may have been edited, damaged, or
//! made by something else. Reading it checks its size, its version,
//! every value against the same rules the app applies to what the owner
//! types, and every reference between records, before one row is
//! written. It is only ever read into an empty reading list, in one
//! transaction, so a refused file changes nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use super::Database;
use super::records::{
    load_reading, load_work, name, name_columns, stored, stored_opt, write_work_fields, year_opt,
};
use crate::model::{LegacyDetails, PersonName, ReadingDetails, Verbatim, WorkDetails};
use crate::{
    AttributeSource, Date, Error, FirstPublished, Format, Isbn13, LegacyStatus, Line, PartialDate,
    Prose, Rating, Role, Timestamp, Uid, WorkType, Year,
};

/// What the `format` field of every data file says.
pub const FORMAT: &str = "works-read data";
/// The version of the format this build writes, and the newest it
/// reads.
pub const VERSION: u32 = 4;
/// The largest file read. A list of ten thousand works with notes on
/// each is a few megabytes.
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// Why a data file was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataFileProblem {
    TooLarge,
    /// Not JSON, or not shaped like a data file, at this line and
    /// column. The text itself is not repeated: it may be the owner's
    /// notes, and this message may be logged.
    Unreadable {
        line: usize,
        column: usize,
    },
    /// JSON, but not a works-read data file.
    NotOurs,
    /// Written by a newer version of the app.
    Newer {
        found: u32,
    },
    /// The records contradict each other. Says how.
    Inconsistent(&'static str),
    /// The reading list already holds something.
    NotEmpty,
}

impl std::fmt::Display for DataFileProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => f.write_str("The data file is larger than any reading list could be."),
            Self::Unreadable { line, column } => write!(
                f,
                "The data file cannot be read: something is wrong at line {line}, column {column}."
            ),
            Self::NotOurs => f.write_str("That file is not a works-read data file."),
            Self::Newer { found } => write!(
                f,
                "The data file was written by a newer works-read (its format is version {found}; this app reads up to {VERSION})."
            ),
            Self::Inconsistent(how) => write!(f, "The data file contradicts itself: {how}."),
            Self::NotEmpty => f.write_str(
                "A data file can only be read into an empty reading list, and this one already holds entries.",
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonRecord {
    pub uuid: Uid,
    pub family_name: Option<Line>,
    pub given_names: Option<Line>,
    pub suffix: Option<Line>,
    pub literal_name: Option<Line>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategoryRecord {
    pub uuid: Uid,
    pub name: Line,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContributorRecord {
    pub person: Uid,
    pub role: Role,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttributeRecord {
    pub key: Line,
    pub value: Line,
    pub source: AttributeSource,
    pub confirmed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkRecord {
    pub uuid: Uid,
    pub work_type: WorkType,
    pub title: Line,
    pub subtitle: Option<Line>,
    pub container_title: Option<Line>,
    pub container_number: Option<Line>,
    pub location: Option<Line>,
    pub publication_date: Option<PartialDate>,
    pub accessed_on: Option<Date>,
    pub publisher: Option<Line>,
    pub publisher_short: Option<Line>,
    pub publication_city: Option<Line>,
    pub original_publication: Option<FirstPublished>,
    pub edition_statement: Option<Line>,
    pub volume: Option<Line>,
    pub series: Option<Line>,
    pub format: Format,
    pub medium: Option<Line>,
    pub isbn13: Option<Isbn13>,
    pub language: Option<Line>,
    pub page_count: Option<u32>,
    /// Absent from files older than version 4.
    #[serde(default)]
    pub description: Option<Prose>,
    pub notes: Option<Prose>,
    pub citation_override: Option<Line>,
    pub needs_review: bool,
    pub contributors: Vec<ContributorRecord>,
    pub categories: Vec<Uid>,
    pub attributes: Vec<AttributeRecord>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadingRecord {
    pub uuid: Uid,
    pub work: Uid,
    pub year_read: Year,
    pub finished_on: Option<Date>,
    pub position_in_year: Option<u32>,
    pub rating: Option<Rating>,
    pub notes: Option<Prose>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyRecord {
    pub uuid: Uid,
    pub source_file: Line,
    pub source_hash: Line,
    pub position: u32,
    pub year_read: Option<Year>,
    pub original_text: Verbatim,
    pub italic_runs: Vec<(u32, u32)>,
    pub status: LegacyStatus,
    pub skip_reason: Option<Line>,
    pub reading: Option<Uid>,
}

/// A whole reading list, out of the database.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataFile {
    pub format: String,
    pub version: u32,
    pub exported_at: Timestamp,
    pub people: Vec<PersonRecord>,
    pub categories: Vec<CategoryRecord>,
    pub works: Vec<WorkRecord>,
    pub readings: Vec<ReadingRecord>,
    pub legacy_entries: Vec<LegacyRecord>,
}

/// The two fields that say what a file is, read before anything else
/// is expected of it.
#[derive(Deserialize)]
struct Header {
    format: String,
    version: u32,
}

/// How many records a data file brought in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Imported {
    pub works: usize,
    pub readings: usize,
    pub people: usize,
    pub categories: usize,
    pub legacy_entries: usize,
}

fn unreadable(e: &serde_json::Error) -> Error {
    Error::DataFile(DataFileProblem::Unreadable {
        line: e.line(),
        column: e.column(),
    })
}

fn inconsistent(how: &'static str) -> Error {
    Error::DataFile(DataFileProblem::Inconsistent(how))
}

impl DataFile {
    /// The file's text: indented JSON, one field to a line, so that it
    /// can be read by eye and compared between two exports.
    pub fn to_json(&self) -> Result<String, Error> {
        let mut text = serde_json::to_string_pretty(self).map_err(|e| unreadable(&e))?;
        text.push('\n');
        Ok(text)
    }

    /// Reads a data file's text, refusing anything that is not a whole
    /// and self-consistent file of a version this build knows.
    pub fn from_json(text: &[u8]) -> Result<Self, Error> {
        if u64::try_from(text.len()).map_or(true, |n| n > MAX_BYTES) {
            return Err(Error::DataFile(DataFileProblem::TooLarge));
        }
        let header: Header = serde_json::from_slice(text).map_err(|e| {
            // JSON that lacks the two header fields is someone else's.
            if e.is_data() {
                Error::DataFile(DataFileProblem::NotOurs)
            } else {
                unreadable(&e)
            }
        })?;
        if header.format != FORMAT || header.version == 0 {
            return Err(Error::DataFile(DataFileProblem::NotOurs));
        }
        if header.version > VERSION {
            return Err(Error::DataFile(DataFileProblem::Newer {
                found: header.version,
            }));
        }
        let file: Self = serde_json::from_slice(text).map_err(|e| unreadable(&e))?;
        file.check()?;
        Ok(file)
    }

    /// Writes the file to `path`, which must not exist yet, readable by
    /// the owner alone.
    pub fn write_to(&self, path: &Path) -> Result<(), Error> {
        let text = self.to_json()?;
        let write = || -> std::io::Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()
        };
        write().map_err(|e| Error::file("write the data file", path, e))
    }

    /// Reads the data file at `path`.
    pub fn read_from(path: &Path) -> Result<Self, Error> {
        let mut text = Vec::new();
        std::fs::File::open(path)
            // One byte past the limit is enough to know it was passed,
            // however large the file claims or turns out to be.
            .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut text))
            .map_err(|e| Error::file("read the data file", path, e))?;
        Self::from_json(&text)
    }

    /// The rules that span more than one value: identities are not
    /// shared, and every reference leads to a record in the file.
    fn check(&self) -> Result<(), Error> {
        let mut seen = BTreeSet::new();
        let ids = (self.people.iter().map(|r| r.uuid))
            .chain(self.categories.iter().map(|r| r.uuid))
            .chain(self.works.iter().map(|r| r.uuid))
            .chain(self.readings.iter().map(|r| r.uuid))
            .chain(self.legacy_entries.iter().map(|r| r.uuid));
        for id in ids {
            if !seen.insert(id) {
                return Err(inconsistent("two records share one identity"));
            }
        }

        for person in &self.people {
            person.name()?;
        }
        let people: BTreeSet<Uid> = self.people.iter().map(|r| r.uuid).collect();
        let categories: BTreeSet<Uid> = self.categories.iter().map(|r| r.uuid).collect();
        let works: BTreeSet<Uid> = self.works.iter().map(|r| r.uuid).collect();
        let readings: BTreeSet<Uid> = self.readings.iter().map(|r| r.uuid).collect();

        let mut names = BTreeSet::new();
        for category in &self.categories {
            if !names.insert(category.name.as_str().to_ascii_lowercase()) {
                return Err(inconsistent("two categories share one name"));
            }
        }
        for work in &self.works {
            if work.page_count == Some(0) {
                return Err(inconsistent("a work has no pages"));
            }
            let mut credits = BTreeSet::new();
            for contributor in &work.contributors {
                if !people.contains(&contributor.person) {
                    return Err(inconsistent(
                        "a work credits a person who is not in the file",
                    ));
                }
                if !credits.insert((contributor.person, contributor.role)) {
                    return Err(inconsistent("a work credits one person twice in one role"));
                }
            }
            let mut filed = BTreeSet::new();
            for category in &work.categories {
                if !categories.contains(category) {
                    return Err(inconsistent(
                        "a work is filed under a category that is not in the file",
                    ));
                }
                if !filed.insert(category) {
                    return Err(inconsistent("a work is filed twice under one category"));
                }
            }
            let mut facts = BTreeSet::new();
            if !work
                .attributes
                .iter()
                .all(|a| facts.insert((&a.key, &a.value)))
            {
                return Err(inconsistent("a work states one fact twice"));
            }
        }
        for reading in &self.readings {
            if !works.contains(&reading.work) {
                return Err(inconsistent(
                    "a reading is of a work that is not in the file",
                ));
            }
            reading.details().check()?;
        }
        let mut places = BTreeSet::new();
        for entry in &self.legacy_entries {
            if entry
                .reading
                .is_some_and(|reading| !readings.contains(&reading))
            {
                return Err(inconsistent(
                    "an old entry points to a reading that is not in the file",
                ));
            }
            if !places.insert((&entry.source_hash, entry.position)) {
                return Err(inconsistent(
                    "two old entries share one place in their document",
                ));
            }
            entry.details().check()?;
        }
        Ok(())
    }
}

impl PersonRecord {
    fn name(&self) -> Result<PersonName, Error> {
        match (&self.literal_name, &self.family_name) {
            (Some(literal), None) if self.given_names.is_none() && self.suffix.is_none() => {
                Ok(PersonName::Literal(literal.clone()))
            }
            (None, Some(family)) => Ok(PersonName::Personal {
                family: family.clone(),
                given: self.given_names.clone(),
                suffix: self.suffix.clone(),
            }),
            _ => Err(inconsistent(
                "a person has neither a family name nor a single name, or has both",
            )),
        }
    }
}

impl WorkRecord {
    /// The work's own fields, without the lists that refer to other
    /// records.
    fn fields(&self) -> WorkDetails {
        WorkDetails {
            work_type: self.work_type,
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            container_title: self.container_title.clone(),
            container_number: self.container_number.clone(),
            location: self.location.clone(),
            publication_date: self.publication_date,
            accessed_on: self.accessed_on,
            publisher: self.publisher.clone(),
            publisher_short: self.publisher_short.clone(),
            publication_city: self.publication_city.clone(),
            original_publication: self.original_publication.clone(),
            edition_statement: self.edition_statement.clone(),
            volume: self.volume.clone(),
            series: self.series.clone(),
            format: self.format,
            medium: self.medium.clone(),
            isbn13: self.isbn13.clone(),
            language: self.language.clone(),
            page_count: self.page_count,
            description: self.description.clone(),
            notes: self.notes.clone(),
            citation_override: self.citation_override.clone(),
            needs_review: self.needs_review,
            contributors: Vec::new(),
            categories: Vec::new(),
            attributes: Vec::new(),
        }
    }
}

impl ReadingRecord {
    fn details(&self) -> ReadingDetails {
        ReadingDetails {
            year_read: self.year_read,
            finished_on: self.finished_on,
            position_in_year: self.position_in_year,
            rating: self.rating,
            notes: self.notes.clone(),
        }
    }
}

impl LegacyRecord {
    fn details(&self) -> LegacyDetails {
        LegacyDetails {
            source_file: self.source_file.clone(),
            source_hash: self.source_hash.clone(),
            position: self.position,
            year_read: self.year_read,
            original_text: self.original_text.clone(),
            italic_runs: self.italic_runs.clone(),
            status: self.status,
            skip_reason: self.skip_reason.clone(),
            // Linked by identity in the file, not by row.
            reading: None,
        }
    }
}

/// The ids a statement selects, in its order.
fn ids(conn: &Connection, sql: &'static str) -> Result<Vec<i64>, Error> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The identities a statement selects for one row of another table.
fn uids(conn: &Connection, sql: &'static str, id: i64) -> Result<Vec<Uid>, Error> {
    let mut stmt = conn.prepare(sql)?;
    let mut rows = stmt.query([id])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        found.push(stored(row, "uuid")?);
    }
    Ok(found)
}

impl Database {
    /// The whole reading list, trash included, as a data file stamped
    /// with `now`.
    pub fn export(&self, now: Timestamp) -> Result<DataFile, Error> {
        // One transaction, so the file is the list at a single moment.
        let tx = self.conn.unchecked_transaction()?;

        let mut people = Vec::new();
        let mut stmt = tx.prepare(
            "SELECT uuid, family_name, given_names, suffix, literal_name
             FROM person ORDER BY uuid",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let [family, given, suffix, literal] = name_columns(&name(row)?).map(|part| {
                // Already checked by reading the name.
                part.and_then(|text| Line::new(text).ok())
            });
            people.push(PersonRecord {
                uuid: stored(row, "uuid")?,
                family_name: family,
                given_names: given,
                suffix,
                literal_name: literal,
            });
        }

        let mut categories = Vec::new();
        let mut stmt = tx.prepare("SELECT uuid, name FROM category ORDER BY uuid")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            categories.push(CategoryRecord {
                uuid: stored(row, "uuid")?,
                name: stored(row, "name")?,
            });
        }

        let mut works = Vec::new();
        for id in ids(&tx, "SELECT id FROM work ORDER BY uuid")? {
            let work = load_work(&tx, id)?;
            let credited = uids(
                &tx,
                "SELECT p.uuid FROM work_contributor c JOIN person p ON p.id = c.person_id
                 WHERE c.work_id = ?1 ORDER BY c.position",
                id,
            )?;
            let d = work.details;
            works.push(WorkRecord {
                uuid: work.uid,
                work_type: d.work_type,
                title: d.title,
                subtitle: d.subtitle,
                container_title: d.container_title,
                container_number: d.container_number,
                location: d.location,
                publication_date: d.publication_date,
                accessed_on: d.accessed_on,
                publisher: d.publisher,
                publisher_short: d.publisher_short,
                publication_city: d.publication_city,
                original_publication: d.original_publication,
                edition_statement: d.edition_statement,
                volume: d.volume,
                series: d.series,
                format: d.format,
                medium: d.medium,
                isbn13: d.isbn13,
                language: d.language,
                page_count: d.page_count,
                description: d.description,
                notes: d.notes,
                citation_override: d.citation_override,
                needs_review: d.needs_review,
                // Both come in the order printed on the work.
                contributors: credited
                    .into_iter()
                    .zip(d.contributors)
                    .map(|(person, c)| ContributorRecord {
                        person,
                        role: c.role,
                    })
                    .collect(),
                categories: uids(
                    &tx,
                    "SELECT c.uuid FROM work_category wc JOIN category c ON c.id = wc.category_id
                     WHERE wc.work_id = ?1 ORDER BY c.uuid",
                    id,
                )?,
                attributes: d
                    .attributes
                    .into_iter()
                    .map(|a| AttributeRecord {
                        key: a.key,
                        value: a.value,
                        source: a.source,
                        confirmed: a.confirmed,
                    })
                    .collect(),
                created_at: work.created_at,
                updated_at: work.updated_at,
                deleted_at: work.deleted_at,
            });
        }

        let mut readings = Vec::new();
        for id in ids(&tx, "SELECT id FROM reading ORDER BY uuid")? {
            let reading = load_reading(&tx, id)?;
            let work = uids(&tx, "SELECT uuid FROM work WHERE id = ?1", reading.work.0)?
                .pop()
                .ok_or(Error::NotFound("work"))?;
            readings.push(ReadingRecord {
                uuid: reading.uid,
                work,
                year_read: reading.details.year_read,
                finished_on: reading.details.finished_on,
                position_in_year: reading.details.position_in_year,
                rating: reading.details.rating,
                notes: reading.details.notes,
                created_at: reading.created_at,
                updated_at: reading.updated_at,
                deleted_at: reading.deleted_at,
            });
        }

        let mut legacy_entries = Vec::new();
        let mut stmt = tx.prepare(
            "SELECT l.uuid, l.source_file, l.source_hash, l.position, l.year_read,
                    l.original_text, l.italic_runs, l.status, l.skip_reason,
                    r.uuid AS reading_uuid
             FROM legacy_entry l LEFT JOIN reading r ON r.id = l.reading_id
             ORDER BY l.uuid",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let runs: String = row.get("italic_runs")?;
            let position: i64 = row.get("position")?;
            legacy_entries.push(LegacyRecord {
                uuid: stored(row, "uuid")?,
                source_file: stored(row, "source_file")?,
                source_hash: stored(row, "source_hash")?,
                position: u32::try_from(position)
                    .map_err(|_| Error::BadStoredValue { column: "position" })?,
                year_read: year_opt(row, "year_read")?,
                original_text: stored(row, "original_text")?,
                italic_runs: serde_json::from_str(&runs).map_err(|_| Error::BadStoredValue {
                    column: "italic_runs",
                })?,
                status: stored(row, "status")?,
                skip_reason: stored_opt(row, "skip_reason")?,
                reading: stored_opt(row, "reading_uuid")?,
            });
        }

        Ok(DataFile {
            format: FORMAT.to_owned(),
            version: VERSION,
            exported_at: now,
            people,
            categories,
            works,
            readings,
            legacy_entries,
        })
    }

    /// Reads a data file into this reading list, which must be empty.
    /// Either every record arrives or, if anything is refused, none.
    pub fn import(&self, file: &DataFile) -> Result<Imported, Error> {
        // A file built in memory rather than read from text has not
        // been checked yet, and checking twice costs little.
        file.check()?;
        let tx = self.conn.unchecked_transaction()?;
        for count in super::backup::ROW_COUNTS {
            let rows: i64 = tx.query_row(count, [], |row| row.get(0))?;
            if rows != 0 {
                return Err(Error::DataFile(DataFileProblem::NotEmpty));
            }
        }

        let mut people = BTreeMap::new();
        for person in &file.people {
            let name = person.name()?;
            let [family, given, suffix, literal] = name_columns(&name);
            tx.execute(
                "INSERT INTO person (uuid, family_name, given_names, suffix, literal_name,
                                     sort_key)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    person.uuid.to_string(),
                    family,
                    given,
                    suffix,
                    literal,
                    name.sort_key()
                ],
            )?;
            people.insert(person.uuid, tx.last_insert_rowid());
        }

        let mut categories = BTreeMap::new();
        for category in &file.categories {
            tx.execute(
                "INSERT INTO category (uuid, name) VALUES (?1, ?2)",
                params![category.uuid.to_string(), category.name.as_str()],
            )?;
            categories.insert(category.uuid, tx.last_insert_rowid());
        }

        // check() has confirmed every reference below leads somewhere.
        let missing = || inconsistent("a record refers to one that is not in the file");
        let mut works = BTreeMap::new();
        for work in &file.works {
            tx.execute(
                "INSERT INTO work (uuid, title, created_at, updated_at, deleted_at)
                 VALUES (?1, ?2, ?3, ?3, ?4)",
                params![
                    work.uuid.to_string(),
                    work.title.as_str(),
                    work.created_at.to_string(),
                    work.deleted_at.map(|t| t.to_string())
                ],
            )?;
            let id = tx.last_insert_rowid();
            write_work_fields(&tx, id, &work.fields(), work.updated_at)?;
            for (position, contributor) in (0i64..).zip(&work.contributors) {
                let person = people.get(&contributor.person).ok_or_else(missing)?;
                tx.execute(
                    "INSERT INTO work_contributor (work_id, position, person_id, role)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![id, position, person, contributor.role.as_str()],
                )?;
            }
            for category in &work.categories {
                let category = categories.get(category).ok_or_else(missing)?;
                tx.execute(
                    "INSERT INTO work_category (work_id, category_id) VALUES (?1, ?2)",
                    params![id, category],
                )?;
            }
            for attribute in &work.attributes {
                tx.execute(
                    "INSERT INTO work_attribute (work_id, key, value, source, confirmed)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        id,
                        attribute.key.as_str(),
                        attribute.value.as_str(),
                        attribute.source.as_str(),
                        attribute.confirmed
                    ],
                )?;
            }
            works.insert(work.uuid, id);
        }

        let mut readings = BTreeMap::new();
        for reading in &file.readings {
            let work = works.get(&reading.work).ok_or_else(missing)?;
            tx.execute(
                "INSERT INTO reading (uuid, work_id, year_read, finished_on, position_in_year,
                                      rating, notes, created_at, updated_at, deleted_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    reading.uuid.to_string(),
                    work,
                    reading.year_read.get(),
                    reading.finished_on.map(|day| day.to_string()),
                    reading.position_in_year,
                    reading.rating.map(|rating| rating.get()),
                    reading.notes.as_ref().map(|notes| notes.as_str()),
                    reading.created_at.to_string(),
                    reading.updated_at.to_string(),
                    reading.deleted_at.map(|t| t.to_string())
                ],
            )?;
            readings.insert(reading.uuid, tx.last_insert_rowid());
        }

        for entry in &file.legacy_entries {
            let reading = match entry.reading {
                Some(reading) => Some(readings.get(&reading).ok_or_else(missing)?),
                None => None,
            };
            let runs = serde_json::to_string(&entry.italic_runs).map_err(|e| unreadable(&e))?;
            tx.execute(
                "INSERT INTO legacy_entry (uuid, source_file, source_hash, position, year_read,
                                           original_text, italic_runs, status, skip_reason,
                                           reading_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    entry.uuid.to_string(),
                    entry.source_file.as_str(),
                    entry.source_hash.as_str(),
                    entry.position,
                    entry.year_read.map(Year::get),
                    entry.original_text.as_str(),
                    runs,
                    entry.status.as_str(),
                    entry.skip_reason.as_ref().map(Line::as_str),
                    reading
                ],
            )?;
        }
        tx.commit()?;
        Ok(Imported {
            works: file.works.len(),
            readings: file.readings.len(),
            people: file.people.len(),
            categories: file.categories.len(),
            legacy_entries: file.legacy_entries.len(),
        })
    }
}
