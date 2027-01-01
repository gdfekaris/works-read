//! Storing and loading the records.
//!
//! Every function that changes anything does all of its work in one
//! transaction, so a record is never half written. None reads the
//! clock: the time a change is stamped with is passed in.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, Row, named_params, params};

use super::Database;
use crate::model::{
    Attribute, Category, CategoryId, Contributor, Entry, LegacyDetails, LegacyEntry, LegacyId,
    Person, PersonId, PersonName, Reading, ReadingDetails, ReadingId, Work, WorkDetails, WorkId,
};
use crate::{Error, Line, Timestamp, Uid, Year};

/// A text column, read through the type that checks it. A value the
/// type refuses can only have been put there from outside the app.
pub(super) fn stored<T: TryFrom<String>>(row: &Row<'_>, column: &'static str) -> Result<T, Error> {
    let text: String = row.get(column)?;
    T::try_from(text).map_err(|_| Error::BadStoredValue { column })
}

pub(super) fn stored_opt<T: TryFrom<String>>(
    row: &Row<'_>,
    column: &'static str,
) -> Result<Option<T>, Error> {
    let text: Option<String> = row.get(column)?;
    text.map(T::try_from)
        .transpose()
        .map_err(|_| Error::BadStoredValue { column })
}

pub(super) fn year(row: &Row<'_>, column: &'static str) -> Result<Year, Error> {
    Year::new(row.get(column)?).map_err(|_| Error::BadStoredValue { column })
}

pub(super) fn year_opt(row: &Row<'_>, column: &'static str) -> Result<Option<Year>, Error> {
    let number: Option<i64> = row.get(column)?;
    number
        .map(Year::new)
        .transpose()
        .map_err(|_| Error::BadStoredValue { column })
}

pub(super) fn count_opt(row: &Row<'_>, column: &'static str) -> Result<Option<u32>, Error> {
    let number: Option<i64> = row.get(column)?;
    number
        .map(u32::try_from)
        .transpose()
        .map_err(|_| Error::BadStoredValue { column })
}

pub(super) fn name(row: &Row<'_>) -> Result<PersonName, Error> {
    if let Some(literal) = stored_opt(row, "literal_name")? {
        return Ok(PersonName::Literal(literal));
    }
    Ok(PersonName::Personal {
        family: stored(row, "family_name")?,
        given: stored_opt(row, "given_names")?,
        suffix: stored_opt(row, "suffix")?,
    })
}

/// The four name columns, in the order the statements below bind them.
pub(super) fn name_columns(name: &PersonName) -> [Option<&str>; 4] {
    match name {
        PersonName::Personal {
            family,
            given,
            suffix,
        } => [
            Some(family.as_str()),
            given.as_ref().map(Line::as_str),
            suffix.as_ref().map(Line::as_str),
            None,
        ],
        PersonName::Literal(literal) => [None, None, None, Some(literal.as_str())],
    }
}

/// The person with exactly this name, made if there is none. Two works
/// by the same author thereby share one person.
fn person_named(conn: &Connection, name: &PersonName) -> Result<i64, Error> {
    let [family, given, suffix, literal] = name_columns(name);
    let found: Option<i64> = conn
        .query_row(
            "SELECT id FROM person
             WHERE family_name IS ?1 AND given_names IS ?2 AND suffix IS ?3
               AND literal_name IS ?4
             ORDER BY id LIMIT 1",
            params![family, given, suffix, literal],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = found {
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO person (uuid, family_name, given_names, suffix, literal_name, sort_key)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            Uid::random().to_string(),
            family,
            given,
            suffix,
            literal,
            name.sort_key()
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// The category with this name, whatever its capitals, made if there
/// is none.
fn category_named(conn: &Connection, name: &Line) -> Result<i64, Error> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT id FROM category WHERE name = ?1",
            [name.as_str()],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = found {
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO category (uuid, name) VALUES (?1, ?2)",
        params![Uid::random().to_string(), name.as_str()],
    )?;
    Ok(conn.last_insert_rowid())
}

/// People no work credits any more. They were only ever known through
/// their works, so nothing is lost with them.
fn drop_unused_people(conn: &Connection) -> Result<(), Error> {
    conn.execute(
        "DELETE FROM person WHERE id NOT IN (SELECT person_id FROM work_contributor)",
        [],
    )?;
    Ok(())
}

/// Writes every field of a work that the owner can change, leaving its
/// contributors, categories, and attributes as they are.
pub(super) fn write_work_fields(
    conn: &Connection,
    id: i64,
    details: &WorkDetails,
    now: Timestamp,
) -> Result<(), Error> {
    details.check()?;
    let text = |field: &Option<Line>| field.as_ref().map(|line| line.as_str().to_owned());
    let changed = conn.execute(
        "UPDATE work SET
             work_type = :work_type, title = :title, subtitle = :subtitle,
             container_title = :container_title, container_number = :container_number,
             location = :location, publication_date = :publication_date,
             accessed_on = :accessed_on,
             publisher = :publisher, publisher_short = :publisher_short,
             publication_city = :publication_city,
             original_publication = :original_publication,
             edition_statement = :edition_statement, volume = :volume, series = :series,
             format = :format, medium = :medium, isbn13 = :isbn13, language = :language,
             page_count = :page_count, description = :description, notes = :notes,
             citation_override = :citation_override, needs_review = :needs_review,
             updated_at = :updated_at
         WHERE id = :id",
        named_params! {
            ":id": id,
            ":work_type": details.work_type.as_str(),
            ":title": details.title.as_str(),
            ":subtitle": text(&details.subtitle),
            ":container_title": text(&details.container_title),
            ":container_number": text(&details.container_number),
            ":location": text(&details.location),
            ":publication_date": details.publication_date.map(|date| date.to_string()),
            ":accessed_on": details.accessed_on.map(|day| day.to_string()),
            ":publisher": text(&details.publisher),
            ":publisher_short": text(&details.publisher_short),
            ":publication_city": text(&details.publication_city),
            ":original_publication": details
                .original_publication
                .as_ref()
                .map(|years| years.as_str().to_owned()),
            ":edition_statement": text(&details.edition_statement),
            ":volume": text(&details.volume),
            ":series": text(&details.series),
            ":format": details.format.as_str(),
            ":medium": text(&details.medium),
            ":isbn13": details.isbn13.as_ref().map(|isbn| isbn.as_str().to_owned()),
            ":language": text(&details.language),
            ":page_count": details.page_count,
            ":description": details
                .description
                .as_ref()
                .map(|text| text.as_str().to_owned()),
            ":notes": details.notes.as_ref().map(|notes| notes.as_str().to_owned()),
            ":citation_override": text(&details.citation_override),
            ":needs_review": details.needs_review,
            ":updated_at": now.to_string(),
        },
    )?;
    if changed == 0 {
        return Err(Error::NotFound("work"));
    }
    Ok(())
}

/// Writes every field of a work that the owner can change, and replaces
/// its contributors, categories, and attributes.
fn write_work(
    conn: &Connection,
    id: i64,
    details: &WorkDetails,
    now: Timestamp,
) -> Result<(), Error> {
    write_work_fields(conn, id, details, now)?;

    conn.execute("DELETE FROM work_contributor WHERE work_id = ?1", [id])?;
    for (position, contributor) in (0i64..).zip(&details.contributors) {
        let person = person_named(conn, &contributor.name)?;
        conn.execute(
            "INSERT INTO work_contributor (work_id, position, person_id, role)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, position, person, contributor.role.as_str()],
        )?;
    }
    drop_unused_people(conn)?;

    conn.execute("DELETE FROM work_category WHERE work_id = ?1", [id])?;
    for category in &details.categories {
        let category = category_named(conn, category)?;
        conn.execute(
            "INSERT INTO work_category (work_id, category_id) VALUES (?1, ?2)",
            params![id, category],
        )?;
    }

    conn.execute("DELETE FROM work_attribute WHERE work_id = ?1", [id])?;
    for attribute in &details.attributes {
        conn.execute(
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
    Ok(())
}

fn insert_work(conn: &Connection, details: &WorkDetails, now: Timestamp) -> Result<i64, Error> {
    conn.execute(
        "INSERT INTO work (uuid, title, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![
            Uid::random().to_string(),
            details.title.as_str(),
            now.to_string()
        ],
    )?;
    let id = conn.last_insert_rowid();
    write_work(conn, id, details, now)?;
    Ok(id)
}

fn insert_reading(
    conn: &Connection,
    work: i64,
    details: &ReadingDetails,
    now: Timestamp,
) -> Result<i64, Error> {
    details.check()?;
    let live: Option<bool> = conn
        .query_row(
            "SELECT deleted_at IS NULL FROM work WHERE id = ?1",
            [work],
            |row| row.get(0),
        )
        .optional()?;
    match live {
        None => return Err(Error::NotFound("work")),
        Some(false) => return Err(Error::InTrash),
        Some(true) => {}
    }
    conn.execute(
        "INSERT INTO reading (uuid, work_id, year_read, finished_on, position_in_year,
                              rating, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        params![
            Uid::random().to_string(),
            work,
            details.year_read.get(),
            details.finished_on.map(|day| day.to_string()),
            details.position_in_year,
            details.rating.map(|rating| rating.get()),
            details.notes.as_ref().map(|notes| notes.as_str()),
            now.to_string()
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub(super) fn load_work(conn: &Connection, id: i64) -> Result<Work, Error> {
    let mut details_and_stamps = conn
        .prepare(
            "SELECT uuid, work_type, title, subtitle, container_title, container_number,
                    location, publication_date, accessed_on, publisher, publisher_short,
                    publication_city,
                    original_publication, edition_statement, volume,
                    series, format, medium, isbn13, language, page_count, description,
                    notes, citation_override, needs_review, created_at, updated_at, deleted_at
             FROM work WHERE id = ?1",
        )?
        .query_row([id], |row| {
            Ok((|| -> Result<_, Error> {
                let details = WorkDetails {
                    work_type: stored(row, "work_type")?,
                    title: stored(row, "title")?,
                    subtitle: stored_opt(row, "subtitle")?,
                    container_title: stored_opt(row, "container_title")?,
                    container_number: stored_opt(row, "container_number")?,
                    location: stored_opt(row, "location")?,
                    publication_date: stored_opt(row, "publication_date")?,
                    accessed_on: stored_opt(row, "accessed_on")?,
                    publisher: stored_opt(row, "publisher")?,
                    publisher_short: stored_opt(row, "publisher_short")?,
                    publication_city: stored_opt(row, "publication_city")?,
                    original_publication: stored_opt(row, "original_publication")?,
                    edition_statement: stored_opt(row, "edition_statement")?,
                    volume: stored_opt(row, "volume")?,
                    series: stored_opt(row, "series")?,
                    format: stored(row, "format")?,
                    medium: stored_opt(row, "medium")?,
                    isbn13: stored_opt(row, "isbn13")?,
                    language: stored_opt(row, "language")?,
                    page_count: count_opt(row, "page_count")?,
                    description: stored_opt(row, "description")?,
                    notes: stored_opt(row, "notes")?,
                    citation_override: stored_opt(row, "citation_override")?,
                    needs_review: row.get("needs_review")?,
                    contributors: Vec::new(),
                    categories: Vec::new(),
                    attributes: Vec::new(),
                };
                Ok(Work {
                    id: WorkId(id),
                    uid: stored(row, "uuid")?,
                    details,
                    created_at: stored(row, "created_at")?,
                    updated_at: stored(row, "updated_at")?,
                    deleted_at: stored_opt(row, "deleted_at")?,
                })
            })())
        })
        .optional()?
        .ok_or(Error::NotFound("work"))??;

    let mut stmt = conn.prepare(
        "SELECT p.family_name, p.given_names, p.suffix, p.literal_name, c.role
         FROM work_contributor c JOIN person p ON p.id = c.person_id
         WHERE c.work_id = ?1 ORDER BY c.position",
    )?;
    let mut rows = stmt.query([id])?;
    while let Some(row) = rows.next()? {
        details_and_stamps.details.contributors.push(Contributor {
            name: name(row)?,
            role: stored(row, "role")?,
        });
    }

    let mut stmt = conn.prepare(
        "SELECT c.name FROM work_category wc JOIN category c ON c.id = wc.category_id
         WHERE wc.work_id = ?1 ORDER BY c.name COLLATE NOCASE",
    )?;
    let mut rows = stmt.query([id])?;
    while let Some(row) = rows.next()? {
        details_and_stamps
            .details
            .categories
            .push(stored(row, "name")?);
    }

    let mut stmt = conn.prepare(
        "SELECT key, value, source, confirmed FROM work_attribute
         WHERE work_id = ?1 ORDER BY key, value",
    )?;
    let mut rows = stmt.query([id])?;
    while let Some(row) = rows.next()? {
        details_and_stamps.details.attributes.push(Attribute {
            key: stored(row, "key")?,
            value: stored(row, "value")?,
            source: stored(row, "source")?,
            confirmed: row.get("confirmed")?,
        });
    }
    Ok(details_and_stamps)
}

pub(super) fn load_reading(conn: &Connection, id: i64) -> Result<Reading, Error> {
    conn.prepare(
        "SELECT uuid, work_id, year_read, finished_on, position_in_year, rating, notes,
                created_at, updated_at, deleted_at
         FROM reading WHERE id = ?1",
    )?
    .query_row([id], |row| {
        Ok((|| -> Result<_, Error> {
            let rating: Option<i64> = row.get("rating")?;
            let details = ReadingDetails {
                year_read: year(row, "year_read")?,
                finished_on: stored_opt(row, "finished_on")?,
                position_in_year: count_opt(row, "position_in_year")?,
                rating: rating
                    .map(crate::Rating::new)
                    .transpose()
                    .map_err(|_| Error::BadStoredValue { column: "rating" })?,
                notes: stored_opt(row, "notes")?,
            };
            Ok(Reading {
                id: ReadingId(id),
                uid: stored(row, "uuid")?,
                work: WorkId(row.get("work_id")?),
                details,
                created_at: stored(row, "created_at")?,
                updated_at: stored(row, "updated_at")?,
                deleted_at: stored_opt(row, "deleted_at")?,
            })
        })())
    })
    .optional()?
    .ok_or(Error::NotFound("reading"))?
}

/// The entries the statement `sql` selects by reading id, in its order.
fn entries(conn: &Connection, sql: &'static str) -> Result<Vec<Entry>, Error> {
    let mut stmt = conn.prepare(sql)?;
    let mut rows = stmt.query([])?;
    // A work read twice is loaded once.
    let mut works: BTreeMap<WorkId, Work> = BTreeMap::new();
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let reading = load_reading(conn, row.get(0)?)?;
        let work = match works.get(&reading.work) {
            Some(work) => work.clone(),
            None => {
                let work = load_work(conn, reading.work.0)?;
                works.insert(reading.work, work.clone());
                work
            }
        };
        found.push(Entry { reading, work });
    }
    Ok(found)
}

/// Marks or unmarks one row as in the trash. The table is chosen by
/// which fixed statement is passed, never by building one.
fn set_deleted(
    conn: &Connection,
    sql: &'static str,
    id: i64,
    at: Option<Timestamp>,
    what: &'static str,
) -> Result<(), Error> {
    let changed = conn.execute(sql, params![at.map(|t| t.to_string()), id])?;
    if changed == 0 {
        Err(Error::NotFound(what))
    } else {
        Ok(())
    }
}

fn insert_legacy(conn: &Connection, details: &LegacyDetails) -> Result<i64, Error> {
    details.check()?;
    let runs = serde_json::to_string(&details.italic_runs).map_err(|_| Error::BadStoredValue {
        column: "italic_runs",
    })?;
    conn.execute(
        "INSERT INTO legacy_entry (uuid, source_file, source_hash, position, year_read,
                                   original_text, italic_runs, status, skip_reason,
                                   reading_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            Uid::random().to_string(),
            details.source_file.as_str(),
            details.source_hash.as_str(),
            details.position,
            details.year_read.map(Year::get),
            details.original_text.as_str(),
            runs,
            details.status.as_str(),
            details.skip_reason.as_ref().map(Line::as_str),
            details.reading.map(|reading| reading.0)
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

impl Database {
    /// Adds a work together with the first reading of it: one new line
    /// on the list.
    pub fn add_entry(
        &self,
        work: &WorkDetails,
        reading: &ReadingDetails,
        now: Timestamp,
    ) -> Result<(WorkId, ReadingId), Error> {
        let tx = self.conn.unchecked_transaction()?;
        let work = insert_work(&tx, work, now)?;
        let reading = insert_reading(&tx, work, reading, now)?;
        tx.commit()?;
        Ok((WorkId(work), ReadingId(reading)))
    }

    /// Adds another reading of a work already on the list.
    pub fn add_reading(
        &self,
        work: WorkId,
        reading: &ReadingDetails,
        now: Timestamp,
    ) -> Result<ReadingId, Error> {
        let tx = self.conn.unchecked_transaction()?;
        let reading = insert_reading(&tx, work.0, reading, now)?;
        tx.commit()?;
        Ok(ReadingId(reading))
    }

    pub fn work(&self, id: WorkId) -> Result<Work, Error> {
        load_work(&self.conn, id.0)
    }

    pub fn reading(&self, id: ReadingId) -> Result<Reading, Error> {
        load_reading(&self.conn, id.0)
    }

    /// Replaces everything the owner can say about a work.
    pub fn update_work(
        &self,
        id: WorkId,
        details: &WorkDetails,
        now: Timestamp,
    ) -> Result<(), Error> {
        let tx = self.conn.unchecked_transaction()?;
        write_work(&tx, id.0, details, now)?;
        tx.commit()?;
        Ok(())
    }

    /// Replaces everything the owner can say about each of several
    /// works: all of them, or if one cannot be written, none.
    pub fn revise(&self, works: &[(WorkId, WorkDetails)], now: Timestamp) -> Result<(), Error> {
        let tx = self.conn.unchecked_transaction()?;
        for (id, details) in works {
            write_work(&tx, id.0, details, now)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Replaces everything the owner can say about a reading.
    pub fn update_reading(
        &self,
        id: ReadingId,
        details: &ReadingDetails,
        now: Timestamp,
    ) -> Result<(), Error> {
        details.check()?;
        let changed = self.conn.execute(
            "UPDATE reading SET year_read = ?1, finished_on = ?2, position_in_year = ?3,
                                rating = ?4, notes = ?5, updated_at = ?6
             WHERE id = ?7",
            params![
                details.year_read.get(),
                details.finished_on.map(|day| day.to_string()),
                details.position_in_year,
                details.rating.map(|rating| rating.get()),
                details.notes.as_ref().map(|notes| notes.as_str()),
                now.to_string(),
                id.0
            ],
        )?;
        if changed == 0 {
            Err(Error::NotFound("reading"))
        } else {
            Ok(())
        }
    }

    /// The list: every reading not in the trash, with its work. Newest
    /// year first; within a year in the order finished. Readings with
    /// no date come before the dated ones of their year, in the order
    /// of the document they came from. Nothing in the order depends on
    /// row numbers, so it is the same after an export and import.
    pub fn entries(&self) -> Result<Vec<Entry>, Error> {
        entries(
            &self.conn,
            "SELECT r.id FROM reading r JOIN work w ON w.id = r.work_id
             WHERE r.deleted_at IS NULL AND w.deleted_at IS NULL
             ORDER BY r.year_read DESC, r.finished_on IS NOT NULL, r.finished_on,
                      r.position_in_year IS NULL, r.position_in_year, r.created_at, r.uuid",
        )
    }

    /// What is in the trash, most recently deleted first.
    pub fn trash(&self) -> Result<Vec<Entry>, Error> {
        entries(
            &self.conn,
            "SELECT r.id FROM reading r JOIN work w ON w.id = r.work_id
             WHERE r.deleted_at IS NOT NULL OR w.deleted_at IS NOT NULL
             ORDER BY coalesce(r.deleted_at, w.deleted_at) DESC, r.uuid",
        )
    }

    /// Works already on the list that may be the one about to be
    /// added: the same ISBN, or the same title and first author.
    pub fn possible_duplicates(&self, details: &WorkDetails) -> Result<Vec<Work>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id FROM work
             WHERE deleted_at IS NULL AND (isbn13 = ?1 OR title = ?2 COLLATE NOCASE)
             ORDER BY id",
        )?;
        let isbn = details.isbn13.as_ref().map(|isbn| isbn.as_str());
        let mut rows = stmt.query(params![isbn, details.title.as_str()])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let work = load_work(&self.conn, row.get(0)?)?;
            let same_isbn = details.isbn13.is_some() && work.details.isbn13 == details.isbn13;
            if same_isbn || work.details.first_author() == details.first_author() {
                found.push(work);
            }
        }
        Ok(found)
    }

    /// Everyone credited on any work, in sorting order.
    pub fn people(&self) -> Result<Vec<Person>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, uuid, family_name, given_names, suffix, literal_name
             FROM person ORDER BY sort_key, uuid",
        )?;
        let mut rows = stmt.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(Person {
                id: PersonId(row.get("id")?),
                uid: stored(row, "uuid")?,
                name: name(row)?,
            });
        }
        Ok(found)
    }

    /// Corrects a person's name on every work that credits them.
    ///
    /// If someone else on the list already has exactly the new name,
    /// the two are one person entered twice, and become one: every
    /// credit of the renamed person passes to the other. Says whether
    /// that happened.
    pub fn rename_person(&self, id: PersonId, name: &PersonName) -> Result<bool, Error> {
        let tx = self.conn.unchecked_transaction()?;
        let [family, given, suffix, literal] = name_columns(name);
        let same: Option<i64> = tx
            .query_row(
                "SELECT id FROM person
                 WHERE family_name IS ?1 AND given_names IS ?2 AND suffix IS ?3
                   AND literal_name IS ?4 AND id <> ?5
                 ORDER BY id LIMIT 1",
                params![family, given, suffix, literal, id.0],
                |row| row.get(0),
            )
            .optional()?;
        let exists: bool = tx.query_row(
            "SELECT count(*) > 0 FROM person WHERE id = ?1",
            [id.0],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(Error::NotFound("person"));
        }
        if let Some(other) = same {
            // A work that credits both in one role would credit the
            // one person twice; the renamed person's credit goes.
            tx.execute(
                "DELETE FROM work_contributor
                 WHERE person_id = ?1 AND EXISTS (
                     SELECT 1 FROM work_contributor kept
                     WHERE kept.work_id = work_contributor.work_id
                       AND kept.role = work_contributor.role AND kept.person_id = ?2)",
                params![id.0, other],
            )?;
            tx.execute(
                "UPDATE work_contributor SET person_id = ?2 WHERE person_id = ?1",
                params![id.0, other],
            )?;
            tx.execute("DELETE FROM person WHERE id = ?1", [id.0])?;
        } else {
            tx.execute(
                "UPDATE person SET family_name = ?1, given_names = ?2, suffix = ?3,
                                   literal_name = ?4, sort_key = ?5
                 WHERE id = ?6",
                params![family, given, suffix, literal, name.sort_key(), id.0],
            )?;
        }
        tx.commit()?;
        Ok(same.is_some())
    }

    /// How many works on the list, trash aside, credit each person.
    pub fn credits(&self) -> Result<BTreeMap<PersonId, usize>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT c.person_id, count(DISTINCT c.work_id)
             FROM work_contributor c JOIN work w ON w.id = c.work_id
             WHERE w.deleted_at IS NULL GROUP BY c.person_id",
        )?;
        let mut rows = stmt.query([])?;
        let mut counts = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let count: i64 = row.get(1)?;
            counts.insert(PersonId(row.get(0)?), usize::try_from(count).unwrap_or(0));
        }
        Ok(counts)
    }

    /// Every publisher's name as printed on the works of the list,
    /// trash aside, with the short form cited for it and how many
    /// works carry it. A name whose works disagree on the short form
    /// appears once for each.
    pub fn publishers(&self) -> Result<Vec<(Line, Option<Line>, usize)>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT publisher, publisher_short, count(*) AS works FROM work
             WHERE publisher IS NOT NULL AND deleted_at IS NULL
             GROUP BY publisher, publisher_short
             ORDER BY publisher COLLATE NOCASE, publisher_short",
        )?;
        let mut rows = stmt.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let count: i64 = row.get("works")?;
            found.push((
                stored(row, "publisher")?,
                stored_opt(row, "publisher_short")?,
                usize::try_from(count).unwrap_or(0),
            ));
        }
        Ok(found)
    }

    /// Sets the short form cited for a publisher, on every work that
    /// names it exactly so; nothing clears it. Says how many works.
    pub fn set_publisher_short(
        &self,
        publisher: &Line,
        short: Option<&Line>,
        now: Timestamp,
    ) -> Result<usize, Error> {
        Ok(self.conn.execute(
            "UPDATE work SET publisher_short = ?2, updated_at = ?3 WHERE publisher = ?1",
            params![publisher.as_str(), short.map(Line::as_str), now.to_string()],
        )?)
    }

    /// The owner's categories, in alphabetical order, used or not.
    pub fn categories(&self) -> Result<Vec<Category>, Error> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, uuid, name FROM category ORDER BY name COLLATE NOCASE")?;
        let mut rows = stmt.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            found.push(Category {
                id: CategoryId(row.get("id")?),
                uid: stored(row, "uuid")?,
                name: stored(row, "name")?,
            });
        }
        Ok(found)
    }

    /// Renames a category on every work filed under it.
    pub fn rename_category(&self, id: CategoryId, name: &Line) -> Result<(), Error> {
        let tx = self.conn.unchecked_transaction()?;
        let holder: Option<i64> = tx
            .query_row(
                "SELECT id FROM category WHERE name = ?1",
                [name.as_str()],
                |row| row.get(0),
            )
            .optional()?;
        // Changing only the capitals of a name finds the category
        // itself, which is fine.
        if holder.is_some_and(|other| other != id.0) {
            return Err(Error::NameTaken);
        }
        let changed = tx.execute(
            "UPDATE category SET name = ?1 WHERE id = ?2",
            params![name.as_str(), id.0],
        )?;
        if changed == 0 {
            return Err(Error::NotFound("category"));
        }
        tx.commit()?;
        Ok(())
    }

    /// Removes a category. The works filed under it stay, unfiled.
    pub fn remove_category(&self, id: CategoryId) -> Result<(), Error> {
        let changed = self
            .conn
            .execute("DELETE FROM category WHERE id = ?1", [id.0])?;
        if changed == 0 {
            Err(Error::NotFound("category"))
        } else {
            Ok(())
        }
    }

    /// Puts one reading in the trash. It leaves the list and every
    /// count but is kept until the trash is emptied.
    pub fn trash_reading(&self, id: ReadingId, now: Timestamp) -> Result<(), Error> {
        set_deleted(
            &self.conn,
            "UPDATE reading SET deleted_at = ?1 WHERE id = ?2",
            id.0,
            Some(now),
            "reading",
        )
    }

    /// Takes a reading back out of the trash, and its work with it if
    /// the work was there too.
    pub fn restore_reading(&self, id: ReadingId) -> Result<(), Error> {
        let tx = self.conn.unchecked_transaction()?;
        let work = load_reading(&tx, id.0)?.work;
        set_deleted(
            &tx,
            "UPDATE reading SET deleted_at = ?1 WHERE id = ?2",
            id.0,
            None,
            "reading",
        )?;
        set_deleted(
            &tx,
            "UPDATE work SET deleted_at = ?1 WHERE id = ?2",
            work.0,
            None,
            "work",
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Puts a work in the trash, and so every reading of it.
    pub fn trash_work(&self, id: WorkId, now: Timestamp) -> Result<(), Error> {
        set_deleted(
            &self.conn,
            "UPDATE work SET deleted_at = ?1 WHERE id = ?2",
            id.0,
            Some(now),
            "work",
        )
    }

    /// Takes a work back out of the trash. Readings of it that were
    /// deleted one by one stay there.
    pub fn restore_work(&self, id: WorkId) -> Result<(), Error> {
        set_deleted(
            &self.conn,
            "UPDATE work SET deleted_at = ?1 WHERE id = ?2",
            id.0,
            None,
            "work",
        )
    }

    /// Deletes for good everything in the trash, and returns how many
    /// readings that was. The original text of an imported entry is
    /// kept even when the reading it became is gone.
    pub fn empty_trash(&self) -> Result<usize, Error> {
        let tx = self.conn.unchecked_transaction()?;
        let gone = tx.execute(
            "DELETE FROM reading WHERE deleted_at IS NOT NULL
                OR work_id IN (SELECT id FROM work WHERE deleted_at IS NOT NULL)",
            [],
        )?;
        // A work with no reading left appears nowhere on the list.
        tx.execute(
            "DELETE FROM work WHERE deleted_at IS NOT NULL
                OR id NOT IN (SELECT work_id FROM reading)",
            [],
        )?;
        drop_unused_people(&tx)?;
        tx.commit()?;
        Ok(gone)
    }

    /// Writes everything an import of a document worked out: its
    /// works, their readings, and every paragraph of the document as
    /// it stood. All of it or, if anything is refused, none of it. A
    /// document already imported is refused.
    pub fn import_document(&self, plan: &crate::import::Plan, now: Timestamp) -> Result<(), Error> {
        let tx = self.conn.unchecked_transaction()?;
        let already: bool = tx.query_row(
            "SELECT count(*) > 0 FROM legacy_entry WHERE source_hash = ?1",
            [plan.source_hash.as_str()],
            |row| row.get(0),
        )?;
        if already {
            return Err(Error::AlreadyImported);
        }
        // The row each planned reading was given, by work and reading.
        let mut readings: Vec<Vec<i64>> = Vec::with_capacity(plan.works.len());
        for work in &plan.works {
            let id = insert_work(&tx, &work.details, now)?;
            let mut rows = Vec::with_capacity(work.readings.len());
            for reading in &work.readings {
                rows.push(insert_reading(&tx, id, reading, now)?);
            }
            readings.push(rows);
        }
        for (position, paragraph) in (0u32..).zip(&plan.paragraphs) {
            let reading = paragraph
                .reading
                .and_then(|(work, reading)| readings.get(work)?.get(reading).copied());
            let details = LegacyDetails {
                source_file: plan.source_file.clone(),
                source_hash: plan.source_hash.clone(),
                position,
                year_read: paragraph.year,
                original_text: paragraph.text.clone(),
                italic_runs: paragraph.italic_runs.clone(),
                status: paragraph.status,
                skip_reason: paragraph
                    .reason
                    .map(Line::new)
                    .transpose()
                    .map_err(|why| crate::Invalid::new("reason", why))?,
                reading: reading.map(ReadingId),
            };
            insert_legacy(&tx, &details)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Keeps one entry of the old document exactly as found.
    pub fn add_legacy_entry(&self, details: &LegacyDetails) -> Result<LegacyId, Error> {
        insert_legacy(&self.conn, details).map(LegacyId)
    }

    /// Every entry of the old document, in its order.
    pub fn legacy_entries(&self) -> Result<Vec<LegacyEntry>, Error> {
        let mut stmt = self.conn.prepare(
            "SELECT id, uuid, source_file, source_hash, position, year_read, original_text,
                    italic_runs, status, skip_reason, reading_id
             FROM legacy_entry ORDER BY source_hash, position",
        )?;
        let mut rows = stmt.query([])?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let runs: String = row.get("italic_runs")?;
            let reading: Option<i64> = row.get("reading_id")?;
            let position: i64 = row.get("position")?;
            let details = LegacyDetails {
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
                reading: reading.map(ReadingId),
            };
            found.push(LegacyEntry {
                id: LegacyId(row.get("id")?),
                uid: stored(row, "uuid")?,
                details,
            });
        }
        Ok(found)
    }
}
