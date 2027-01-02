//! The reading list as a document to keep, print, or hand to someone:
//! citations under headings, in an order the owner chooses.
//!
//! [`arrange`] decides what goes where and is the same for every file
//! format. The writers, one per format, only set down what it gives
//! them.

pub mod docx;
pub mod odt;

use std::collections::BTreeMap;

use crate::mla::{Citation, Style, cite, works_cited};
use crate::model::{Entry, WorkDetails};
use crate::{WorkType, Year};

/// How a document is laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrangement {
    /// A section for each year, newest first, each in alphabetical
    /// order: the layout of a list kept by hand.
    ByYear,
    /// A section for each year, newest first, each in the order the
    /// works were finished.
    ByYearAsRead,
    /// One alphabetical list of every work: a plain list of works
    /// cited.
    OneList,
    /// A section for each kind of work, each alphabetical.
    ByType,
    /// A section for each of the owner's categories, each
    /// alphabetical. A work in two categories is in both sections.
    ByCategory,
}

impl Arrangement {
    /// The word for each arrangement on the command line.
    pub const NAMES: &[(&str, Self)] = &[
        ("by-year", Self::ByYear),
        ("by-year-as-read", Self::ByYearAsRead),
        ("one-list", Self::OneList),
        ("by-type", Self::ByType),
        ("by-category", Self::ByCategory),
    ];

    /// Whether entries are in alphabetical order, which is where three
    /// hyphens for a repeated author mean anything.
    pub fn is_alphabetical(self) -> bool {
        self != Self::ByYearAsRead
    }
}

/// What goes into a document and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub arrangement: Arrangement,
    /// The first and last year read to include; all years if none.
    pub years: Option<(Year, Year)>,
    /// The kinds of work to include; all kinds if empty.
    pub types: Vec<WorkType>,
    /// Whether each heading is followed by how many entries it has.
    pub counts: bool,
    /// Whether an entry by the same people as the one above it gives
    /// three hyphens for their names. Only in alphabetical order.
    pub hyphens: bool,
    /// Whether each citation is followed by the work's description,
    /// where it has one: an annotated list.
    pub descriptions: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            arrangement: Arrangement::ByYear,
            years: None,
            types: Vec::new(),
            counts: true,
            hyphens: true,
            descriptions: false,
        }
    }
}

/// One work in a document: its citation and, in an annotated list,
/// what the work is about. The annotation is plain text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub citation: Citation,
    pub annotation: Option<String>,
}

impl Listed {
    fn new(work: &WorkDetails, citation: Citation, descriptions: bool) -> Self {
        let annotation = (work.description.as_ref())
            .filter(|_| descriptions)
            // One paragraph, whatever line breaks the owner typed.
            .map(|text| {
                text.as_str()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|text| !text.is_empty());
        Self {
            citation,
            annotation,
        }
    }
}

/// One part of a document: a heading, if it has one, and the works
/// under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub heading: Option<String>,
    pub entries: Vec<Listed>,
}

/// A document, ready to be written in any format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    pub sections: Vec<Section>,
    /// Whether to print each section's count after its heading.
    pub counts: bool,
}

impl Listing {
    /// How many citations the document holds.
    pub fn len(&self) -> usize {
        self.sections.iter().map(|s| s.entries.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The heading for a kind of work.
pub fn type_heading(kind: WorkType) -> &'static str {
    match kind {
        WorkType::Book => "Books",
        WorkType::Article => "Articles",
        WorkType::Essay => "Essays",
        WorkType::Story => "Stories",
        WorkType::Poem => "Poems",
        WorkType::Film => "Films",
        WorkType::Performance => "Performances",
        WorkType::Television => "Television",
        WorkType::Recording => "Recordings",
        WorkType::Web => "Web Pages",
        WorkType::Other => "Other",
    }
}

/// A section of works in alphabetical order.
fn alphabetical_section(
    heading: Option<String>,
    works: &[&WorkDetails],
    options: &Options,
) -> Section {
    let hyphens = options.hyphens && options.arrangement.is_alphabetical();
    Section {
        heading,
        entries: works_cited(works, Style::Mla7, hyphens)
            .into_iter()
            .map(|(work, citation)| Listed::new(work, citation, options.descriptions))
            .collect(),
    }
}

/// Lays out `entries`, which are the readings on the list in the
/// app's own order, as a document.
///
/// Arranged by year, each reading stands under the year it was
/// finished, so a work read twice appears twice. In the other
/// arrangements the document lists works, and each appears once.
pub fn arrange(entries: &[Entry], options: &Options) -> Listing {
    let wanted: Vec<&Entry> = entries
        .iter()
        .filter(|entry| {
            let year = entry.reading.details.year_read;
            options
                .years
                .is_none_or(|(from, to)| from <= year && year <= to)
                && (options.types.is_empty()
                    || options.types.contains(&entry.work.details.work_type))
        })
        .collect();
    // Each work once, for the arrangements that list works.
    let mut seen = Vec::new();
    let works: Vec<&Entry> = wanted
        .iter()
        .filter(|entry| {
            let new = !seen.contains(&entry.work.id);
            seen.push(entry.work.id);
            new
        })
        .copied()
        .collect();

    let sections = match options.arrangement {
        Arrangement::ByYear | Arrangement::ByYearAsRead => {
            let mut years: BTreeMap<Year, Vec<&WorkDetails>> = BTreeMap::new();
            for entry in &wanted {
                years
                    .entry(entry.reading.details.year_read)
                    .or_default()
                    .push(&entry.work.details);
            }
            years
                .into_iter()
                .rev()
                .map(|(year, works)| {
                    if options.arrangement == Arrangement::ByYear {
                        alphabetical_section(Some(year.to_string()), &works, options)
                    } else {
                        Section {
                            heading: Some(year.to_string()),
                            entries: works
                                .iter()
                                .map(|work| {
                                    let citation = cite(work, Style::Mla7);
                                    Listed::new(work, citation, options.descriptions)
                                })
                                .collect(),
                        }
                    }
                })
                .collect()
        }
        Arrangement::OneList => {
            let all: Vec<&WorkDetails> = works.iter().map(|e| &e.work.details).collect();
            vec![alphabetical_section(None, &all, options)]
        }
        Arrangement::ByType => WorkType::ALL
            .iter()
            .filter_map(|kind| {
                let of_kind: Vec<&WorkDetails> = works
                    .iter()
                    .map(|e| &e.work.details)
                    .filter(|work| work.work_type == *kind)
                    .collect();
                (!of_kind.is_empty()).then(|| {
                    alphabetical_section(Some(type_heading(*kind).to_owned()), &of_kind, options)
                })
            })
            .collect(),
        Arrangement::ByCategory => {
            let mut filed: BTreeMap<(String, String), Vec<&WorkDetails>> = BTreeMap::new();
            let mut unfiled: Vec<&WorkDetails> = Vec::new();
            for entry in &works {
                let work = &entry.work.details;
                if work.categories.is_empty() {
                    unfiled.push(work);
                }
                for category in &work.categories {
                    // In alphabetical order whatever the capitals.
                    let key = (category.as_str().to_lowercase(), category.to_string());
                    filed.entry(key).or_default().push(work);
                }
            }
            let mut sections: Vec<Section> = filed
                .into_iter()
                .map(|((_, name), works)| alphabetical_section(Some(name), &works, options))
                .collect();
            if !unfiled.is_empty() {
                let heading = Some("Uncategorized".to_owned());
                sections.push(alphabetical_section(heading, &unfiled, options));
            }
            sections
        }
    };
    Listing {
        sections,
        counts: options.counts,
    }
}

/// Text as it may stand in an XML file: the five characters with a
/// meaning written as entities, and the few characters XML does not
/// allow at all left out.
pub(crate) fn xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' => out.push(' '),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

/// A heading with its count, if counts are wanted: "2020 (12)".
pub(crate) fn heading_text(section: &Section, counts: bool) -> Option<String> {
    let heading = section.heading.as_ref()?;
    Some(if counts {
        format!("{heading} ({})", section.entries.len())
    } else {
        heading.clone()
    })
}

#[cfg(test)]
mod tests;
