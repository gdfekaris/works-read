//! Citations, made from stored fields by fixed rules.
//!
//! Nothing here reads a file, the database, the clock, or the network:
//! a citation is a pure function of the record it describes, so the
//! same record always gives the same citation.

#[cfg(test)]
pub(crate) mod cases;
mod dates;
mod list;
mod mla7;
mod names;
mod publisher;
mod spans;

pub use list::{alphabetical, letters, title_key, works_cited};
pub use spans::{Citation, Span, clipboard_html, clipboard_text};

use crate::model::WorkDetails;

/// A set of citation rules. There is one today; another edition of
/// the handbook would be a second, working from the same records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// MLA Handbook for Writers of Research Papers, seventh edition.
    Mla7,
}

/// The citation for a work. If the owner has typed one by hand for
/// this work, that is the citation, with its asterisks read as
/// italics; otherwise it is made from the work's fields by the rules
/// of `style`.
pub fn cite(work: &WorkDetails, style: Style) -> Citation {
    if let Some(typed) = &work.citation_override {
        return Citation::from_marked(typed.as_str());
    }
    match style {
        Style::Mla7 => mla7::cite(work, false),
    }
}

/// A publisher's name as a citation prints it when the owner has
/// recorded no short form: shortened as far as a rule can.
pub fn publisher_by_rule(printed: &str) -> String {
    publisher::shorten(printed)
}
