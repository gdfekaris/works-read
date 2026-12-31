//! Bringing in the document the reading list was first kept in.

pub mod layout;
pub mod odt;
pub mod parse;
#[cfg(test)]
mod parse_tests;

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

    /// How many entries the reader takes, and for the rest the kinds
    /// of thing that stood in the way, most common first.
    #[test]
    #[ignore = "needs a private document"]
    fn reading_counts() {
        use super::parse;
        use std::collections::BTreeMap;
        let Some(document) = document() else { return };
        let (kinds, _) = layout::read(&document.paragraphs);
        let entries: Vec<(&odt::Paragraph, Option<&str>)> = document
            .paragraphs
            .iter()
            .zip(&kinds)
            .filter_map(|(p, k)| match k {
                layout::Kind::Entry { section, .. } => Some((p, section.as_deref())),
                _ => None,
            })
            .collect();
        let all: Vec<&odt::Paragraph> = entries.iter().map(|(p, _)| *p).collect();
        let known = parse::known_names(&all);
        let mut above = None;
        let mut reasons: BTreeMap<(String, &str), usize> = BTreeMap::new();
        let mut read = 0;
        let mut unread = String::new();
        for (paragraph, section) in &entries {
            match parse::read(paragraph, *section, above.as_ref(), &known) {
                Ok(done) => {
                    read += 1;
                    above = Some(done.opening);
                }
                Err(why) => {
                    *reasons
                        .entry((section.unwrap_or("").to_owned(), why))
                        .or_default() += 1;
                    // Written beside the document, which is private.
                    unread.push_str(&format!("{why}\n    {}\n", parse::marked(paragraph)));
                    above = parse::opening_alone(paragraph, above.as_ref(), &known);
                }
            }
        }
        println!("read {read} of {}", entries.len());
        if let Some(path) = std::env::var_os("WORKS_PRIVATE_DOCUMENT") {
            let path = std::path::Path::new(&path).with_file_name("unread.txt");
            std::fs::write(path, &unread).unwrap();
        }
        let mut reasons: Vec<_> = reasons.into_iter().collect();
        reasons.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        for ((section, why), n) in reasons {
            println!("{n:4}  {section}: {why}");
        }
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
