//! Everything works-read knows about a reading list: the records, how
//! they are stored, and how they are cited. Nothing here depends on the
//! user interface or the network.

#![forbid(unsafe_code)]

pub mod error;
pub mod log;
pub mod paths;

pub use error::Error;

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
