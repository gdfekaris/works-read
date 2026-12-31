//! The book catalog, Open Library, asked for one edition by its ISBN.
//! Nothing but the ISBN is sent, and the answer is kept only as the few
//! lines of text the core's record holds.

use std::sync::atomic::AtomicBool;

use serde_json::Value;
use works_core::intake::Catalog;
use works_core::intake::draft::{CatalogRecord, MAX_CATALOG_AUTHORS};
use works_core::{Isbn13, Line};

use crate::http::{Host, Method, NetError, Request, Transport};

/// Text from the catalog as a line, or nothing if it is missing, empty,
/// or not text the reading list would hold. One bad field does not
/// spoil the rest: the catalog is a suggestion, and its data is uneven.
fn line(value: &Value) -> Option<Line> {
    Line::optional(value.as_str()?).ok().flatten()
}

/// The first usable `name` in a list of `{"name": ...}`.
fn first_name(list: &Value) -> Option<Line> {
    list.as_array()?.iter().find_map(|item| line(&item["name"]))
}

/// Reads the catalog's answer for `isbn`: `{"ISBN:<n>": {...}}`, or an
/// empty object when it has no such edition.
pub(crate) fn record(body: &[u8], isbn: &Isbn13) -> Result<Option<CatalogRecord>, NetError> {
    let answer: Value = serde_json::from_slice(body)
        .map_err(|_| NetError::BadResponse("it is not JSON".to_owned()))?;
    let Some(editions) = answer.as_object() else {
        return Err(NetError::BadResponse("it is not a record".to_owned()));
    };
    let Some(edition) = editions.get(&format!("ISBN:{}", isbn.as_str())) else {
        return Ok(None);
    };
    let authors = edition["authors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|author| line(&author["name"]))
        .take(MAX_CATALOG_AUTHORS)
        .collect();
    Ok(Some(CatalogRecord {
        title: line(&edition["title"]),
        subtitle: line(&edition["subtitle"]),
        authors,
        publisher: first_name(&edition["publishers"]),
        city: first_name(&edition["publish_places"]),
        published: line(&edition["publish_date"]),
        pages: edition["number_of_pages"]
            .as_u64()
            .and_then(|pages| u32::try_from(pages).ok())
            .filter(|pages| (1..=100_000).contains(pages)),
    }))
}

/// Open Library, over the app's one HTTPS client.
pub struct OpenLibrary<'a, T: Transport> {
    transport: &'a T,
}

impl<'a, T: Transport> OpenLibrary<'a, T> {
    pub fn new(transport: &'a T) -> Self {
        Self { transport }
    }
}

impl<T: Transport> Catalog for OpenLibrary<'_, T> {
    fn by_isbn(&self, isbn: &Isbn13, cancel: &AtomicBool) -> Result<Option<CatalogRecord>, String> {
        // An ISBN is thirteen digits, so the path holds nothing else.
        let path = format!(
            "/api/books?bibkeys=ISBN:{}&format=json&jscmd=data",
            isbn.as_str()
        );
        let response = crate::retry::send(
            self.transport,
            || Request {
                host: Host::Catalog,
                method: Method::Get,
                path: path.clone(),
                headers: Vec::new(),
                body: None,
            },
            cancel,
        )
        .map_err(|e| e.to_string())?;
        if response.status != 200 {
            return Err(format!(
                "the catalog answered with error {}",
                response.status
            ));
        }
        record(&response.body, isbn).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{Fake, response};

    fn isbn() -> Isbn13 {
        "9780306406157".parse().unwrap()
    }

    /// An answer in Open Library's shape, for a made-up book.
    const ANSWER: &str = r#"{"ISBN:9780306406157": {
        "url": "http://openlibrary.org/books/OL1M/Low_tide",
        "key": "/books/OL1M",
        "title": "Low tide", "subtitle": "a year on the harbor",
        "authors": [{"url": "http://openlibrary.org/authors/OL1A", "name": "Ada Okafor"},
                    {"name": "Ben Reyes"}],
        "number_of_pages": 212, "pagination": "xii, 212 p. :",
        "identifiers": {"isbn_10": ["0306406152"]},
        "publishers": [{"name": "Northlight Press"}, {"name": "Harbor"}],
        "publish_places": [{"name": "Lakeland"}],
        "publish_date": "March 2019",
        "subjects": [{"name": "Harbors", "url": "https://openlibrary.org/subjects/harbors"}],
        "cover": {"small": "https://covers.openlibrary.org/b/id/1-S.jpg"}
    }}"#;

    #[test]
    fn an_edition_is_read_into_the_few_lines_the_app_keeps() {
        let record = record(ANSWER.as_bytes(), &isbn()).unwrap().unwrap();
        assert_eq!(record.title.unwrap().as_str(), "Low tide");
        assert_eq!(record.subtitle.unwrap().as_str(), "a year on the harbor");
        let authors: Vec<&str> = record.authors.iter().map(Line::as_str).collect();
        assert_eq!(authors, ["Ada Okafor", "Ben Reyes"]);
        assert_eq!(record.publisher.unwrap().as_str(), "Northlight Press");
        assert_eq!(record.city.unwrap().as_str(), "Lakeland");
        assert_eq!(record.published.unwrap().as_str(), "March 2019");
        assert_eq!(record.pages, Some(212));
    }

    #[test]
    fn only_the_isbn_is_sent_and_no_key() {
        let fake = Fake::answering(vec![response(200, ANSWER)]);
        let found = OpenLibrary::new(&fake).by_isbn(&isbn(), &AtomicBool::new(false));
        assert!(found.unwrap().is_some());
        let sent = fake.sent.borrow();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].host, Host::Catalog);
        assert_eq!(sent[0].method, Method::Get);
        assert_eq!(
            sent[0].path,
            "/api/books?bibkeys=ISBN:9780306406157&format=json&jscmd=data"
        );
        assert!(sent[0].headers.is_empty());
        assert!(sent[0].body.is_none());
    }

    #[test]
    fn no_such_edition_is_nothing_not_an_error() {
        assert_eq!(record(b"{}", &isbn()).unwrap(), None);
        // An answer about some other book is not this one.
        let other = ANSWER.replace("9780306406157", "9781586380212");
        assert_eq!(record(other.as_bytes(), &isbn()).unwrap(), None);
    }

    #[test]
    fn uneven_data_is_taken_field_by_field() {
        let long = "x".repeat(Line::MAX_CHARS + 1);
        let many: Vec<String> = (0..50)
            .map(|n| format!(r#"{{"name": "Author {n}"}}"#))
            .collect();
        let odd = format!(
            r#"{{"ISBN:9780306406157": {{
                "title": "{long}", "subtitle": 7,
                "authors": [{{"name": "Ada\nOkafor"}}, {{"name": ""}}, "Ben", {{"name": "Di Abbot"}}],
                "publishers": "Northlight", "publish_places": [{{}}, {{"name": "Lakeland"}}],
                "publish_date": "<b>2019</b>", "number_of_pages": -4
            }}}}"#
        );
        let record_odd = record(odd.as_bytes(), &isbn()).unwrap().unwrap();
        assert_eq!(record_odd.title, None);
        assert_eq!(record_odd.subtitle, None);
        assert_eq!(record_odd.authors.len(), 1);
        assert_eq!(record_odd.authors[0].as_str(), "Di Abbot");
        assert_eq!(record_odd.publisher, None);
        assert_eq!(record_odd.city.unwrap().as_str(), "Lakeland");
        // Markup is only text, and the year is still found in it.
        assert_eq!(
            record_odd.published.as_ref().unwrap().as_str(),
            "<b>2019</b>"
        );
        assert_eq!(record_odd.pages, None);

        let crowded = format!(
            r#"{{"ISBN:9780306406157": {{"authors": [{}], "number_of_pages": 99999999999}}}}"#,
            many.join(",")
        );
        let record_crowded = record(crowded.as_bytes(), &isbn()).unwrap().unwrap();
        assert_eq!(record_crowded.authors.len(), MAX_CATALOG_AUTHORS);
        assert_eq!(record_crowded.pages, None);
        // An edition with nothing usable is found, and empty.
        let bare = record(br#"{"ISBN:9780306406157": []}"#, &isbn())
            .unwrap()
            .unwrap();
        assert!(bare.is_empty());
    }

    #[test]
    fn failures_are_said_in_words_and_nothing_is_guessed() {
        for body in ["", "not json", "[]", "null", "7"] {
            assert!(record(body.as_bytes(), &isbn()).is_err(), "{body}");
        }
        let cancel = AtomicBool::new(false);
        let fake = Fake::answering(vec![response(404, "gone")]);
        assert_eq!(
            OpenLibrary::new(&fake).by_isbn(&isbn(), &cancel),
            Err("the catalog answered with error 404".to_owned())
        );
        // A redirect is refused by the transport, never followed.
        let fake = Fake::answering(vec![Err(NetError::Refused)]);
        assert!(OpenLibrary::new(&fake).by_isbn(&isbn(), &cancel).is_err());
        let fake = Fake::answering(vec![Err(NetError::Unreachable); 10]);
        assert_eq!(
            OpenLibrary::new(&fake).by_isbn(&isbn(), &cancel),
            Err("the service could not be reached".to_owned())
        );
        let fake = Fake::answering(vec![response(200, ANSWER)]);
        let stopped = OpenLibrary::new(&fake).by_isbn(&isbn(), &AtomicBool::new(true));
        assert_eq!(stopped, Err("cancelled".to_owned()));
        assert!(fake.sent.borrow().is_empty());
    }
}
