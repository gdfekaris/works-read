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
}
