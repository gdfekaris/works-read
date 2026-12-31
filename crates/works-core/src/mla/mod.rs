//! Citations, made from stored fields by fixed rules.
//!
//! Nothing here reads a file, the database, the clock, or the network:
//! a citation is a pure function of the record it describes, so the
//! same record always gives the same citation.

mod spans;

pub use spans::{Citation, Span};
