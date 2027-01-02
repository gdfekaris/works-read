//! Everything works-read knows about a reading list: the records, how
//! they are stored, and how they are cited. Nothing here depends on the
//! user interface or the network.

#![forbid(unsafe_code)]

pub mod appearance;
pub mod date;
pub mod describe;
pub mod error;
pub mod export;
pub mod ident;
pub mod import;
pub mod intake;
pub mod isbn;
pub mod kinds;
pub mod library;
pub mod log;
pub mod mla;
pub mod model;
pub mod paths;
pub mod spend;
pub mod storage;
pub mod text;

pub use appearance::Appearance;
pub use date::{Date, FirstPublished, PartialDate, Timestamp, Year};
pub use error::Error;
pub use ident::Uid;
pub use isbn::Isbn13;
pub use kinds::{AttributeSource, Format, LegacyStatus, Rating, Role, WorkType};
pub use model::{
    Attribute, Category, CategoryId, Contributor, Entry, LegacyDetails, LegacyEntry, LegacyId,
    Person, PersonId, PersonName, Reading, ReadingDetails, ReadingId, Verbatim, Work, WorkDetails,
    WorkId,
};
pub use spend::{DEFAULT_MODEL, MODELS, Micros, Price, Task, Usage};
pub use storage::{
    BackupOutcome, DataFile, DataFileProblem, Database, Imported, MonthSpending, Reserved,
};
pub use text::{Invalid, Line, Prose, Why};

/// The app's version, as shown to the owner.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_three_numbers() {
        let parts: Vec<&str> = VERSION.split('.').collect();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.parse::<u32>().is_ok()));
    }

    #[test]
    fn the_bundled_engine_supports_strict_tables() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE t (n INTEGER NOT NULL) STRICT")
            .unwrap();
        assert!(conn.execute("INSERT INTO t (n) VALUES ('x')", []).is_err());
    }
}
