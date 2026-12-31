//! What the book catalog has answered before, so the same edition is
//! not asked for twice.

use rusqlite::{OptionalExtension, params};

use super::Database;
use crate::intake::draft::{CatalogRecord, Looked};
use crate::{Error, Isbn13, Timestamp};

fn key(isbn: &Isbn13) -> String {
    format!("isbn:{}", isbn.as_str())
}

impl Database {
    /// What the catalog said about this ISBN when it was last asked, or
    /// nothing if it should be asked now. "Not in the catalog" is kept
    /// only for the calendar month it was learned in, since the catalog
    /// grows; an edition found is kept.
    pub fn catalog_cached(&self, isbn: &Isbn13, now: Timestamp) -> Result<Option<Looked>, Error> {
        let row: Option<(String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT fetched_at, record FROM catalog_cache WHERE key = ?1",
                [key(isbn)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(match row {
            None => None,
            Some((_, Some(stored))) => CatalogRecord::from_stored(&stored).map(Looked::Found),
            Some((fetched_at, None)) => {
                let month = |moment: &str| moment.chars().take(7).collect::<String>();
                (month(&fetched_at) == month(&now.to_string())).then_some(Looked::NotFound)
            }
        })
    }

    /// Keeps the catalog's answer for this ISBN: an edition, or that it
    /// has none.
    pub fn cache_catalog(
        &self,
        isbn: &Isbn13,
        now: Timestamp,
        record: Option<&CatalogRecord>,
    ) -> Result<(), Error> {
        self.conn.execute(
            "INSERT INTO catalog_cache (key, fetched_at, record) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE
                 SET fetched_at = excluded.fetched_at, record = excluded.record",
            params![
                key(isbn),
                now.to_string(),
                record.map(CatalogRecord::to_stored)
            ],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Line;

    fn isbn() -> Isbn13 {
        "9780306406157".parse().unwrap()
    }

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn record() -> CatalogRecord {
        CatalogRecord {
            title: Some(Line::new("Low Tide").unwrap()),
            pages: Some(212),
            ..CatalogRecord::default()
        }
    }

    #[test]
    fn an_edition_found_is_kept_and_one_not_found_is_asked_for_again_next_month() {
        let db = Database::open_in_memory().unwrap();
        let now = at("2026-12-30T14:05:09Z");
        assert_eq!(db.catalog_cached(&isbn(), now).unwrap(), None);

        db.cache_catalog(&isbn(), now, None).unwrap();
        assert_eq!(
            db.catalog_cached(&isbn(), now).unwrap(),
            Some(Looked::NotFound)
        );
        let next_month = at("2027-01-01T00:00:00Z");
        assert_eq!(db.catalog_cached(&isbn(), next_month).unwrap(), None);

        db.cache_catalog(&isbn(), next_month, Some(&record()))
            .unwrap();
        let years_on = at("2031-06-01T00:00:00Z");
        assert_eq!(
            db.catalog_cached(&isbn(), years_on).unwrap(),
            Some(Looked::Found(record()))
        );
        // Another ISBN is another matter.
        let other: Isbn13 = "9781586380212".parse().unwrap();
        assert_eq!(db.catalog_cached(&other, now).unwrap(), None);
    }

    #[test]
    fn a_cached_record_the_app_did_not_write_is_asked_for_again() {
        let db = Database::open_in_memory().unwrap();
        let now = at("2026-12-30T14:05:09Z");
        db.cache_catalog(&isbn(), now, Some(&record())).unwrap();
        db.conn
            .execute(
                "UPDATE catalog_cache SET record = '{\"title\": \"a\\nb\", \"evil\": true}'",
                [],
            )
            .unwrap();
        assert_eq!(db.catalog_cached(&isbn(), now).unwrap(), None);
    }
}
