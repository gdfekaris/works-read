//! Bringing in the document the reading list was first kept in.

pub mod layout;
pub mod odt;

/// Checks run by hand on a real document, which is never part of the
/// repository. Each does nothing unless `WORKS_PRIVATE_DOCUMENT` names
/// the file, and prints counts only.
#[cfg(test)]
mod private_checks {
    use super::{layout, odt};

    fn document() -> Option<odt::Document> {
        let path = std::env::var_os("WORKS_PRIVATE_DOCUMENT")?;
        Some(odt::read_file(std::path::Path::new(&path)).unwrap())
    }

    #[test]
    #[ignore = "needs a private document"]
    fn layout_counts() {
        let Some(document) = document() else { return };
        let (kinds, sections) = layout::read(&document.paragraphs);
        let entries = kinds
            .iter()
            .filter(|k| matches!(k, layout::Kind::Entry { .. }))
            .count();
        println!(
            "paragraphs {} (empty {}), entries {entries}",
            kinds.len(),
            document.empty_paragraphs
        );
        for section in &sections {
            let agrees = section.stated.is_none_or(|stated| stated == section.found);
            println!(
                "{} {:?}: stated {:?}, found {}{}",
                section.year,
                section.name,
                section.stated,
                section.found,
                if agrees { "" } else { "  <-- differs" }
            );
        }
    }
}
