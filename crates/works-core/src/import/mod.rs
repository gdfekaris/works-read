//! Bringing in the document the reading list was first kept in.
//!
//! Three steps, each its own module: [`odt`] reads the paragraphs and
//! their italics out of the file; [`layout`] finds the years, the
//! sections, and the entries; [`parse`] reads each entry into fields,
//! strictly, or leaves it unread.
//!
//! This module puts them together into a [`Plan`]: everything the
//! import would write, worked out in memory before anything is
//! written. Every paragraph of the document is in the plan and is one
//! of three things. It was *parsed*, and its fields make a work and a
//! reading. It *needs review*: the reader would not vouch for it, so
//! it is kept word for word as a citation typed by hand, and marked
//! for the owner. Or it was *skipped*, being a heading, a label, or a
//! count, and says which. Nothing is left over, and nothing is lost.

pub mod layout;
pub mod odt;
pub mod parse;
#[cfg(test)]
mod parse_tests;
#[cfg(test)]
mod plan_tests;

use std::collections::BTreeMap;

use crate::mla::{Style, cite};
use crate::model::{ReadingDetails, Verbatim, WorkDetails};
use crate::{Error, LegacyStatus, Line, WorkType, Year};

/// A work the import would add, with each time it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedWork {
    pub details: WorkDetails,
    pub readings: Vec<ReadingDetails>,
}

/// One paragraph of the document, as the import would keep it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedParagraph {
    pub text: Verbatim,
    pub italic_runs: Vec<(u32, u32)>,
    /// The year it stands under, if it stands under one.
    pub year: Option<Year>,
    pub status: LegacyStatus,
    /// Why it was skipped, or why it needs review.
    pub reason: Option<&'static str>,
    /// For an entry, the citation as the owner wrote it: italics
    /// between asterisks, and three hyphens written out as the names
    /// they stand for.
    pub written: Option<String>,
    /// The work and the reading of it that the paragraph became: an
    /// index into the plan's works, and into that work's readings.
    pub reading: Option<(usize, usize)>,
}

/// What the import found, in numbers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Paragraphs that hold anything, which is how many are kept.
    pub paragraphs: usize,
    /// Empty paragraphs, which are not kept.
    pub empty: usize,
    /// Descriptions the app's own export put under citations, which
    /// are not kept either.
    pub descriptions: usize,
    pub parsed: usize,
    pub needs_review: usize,
    pub skipped: usize,
    pub works: usize,
    pub readings: usize,
    /// Entries that were another reading of a work already found.
    pub rereads: usize,
    /// Works that share a title and a first name with another, and so
    /// may be the same work entered twice.
    pub possible_duplicates: usize,
    /// Parsed entries whose citation, made afresh from their fields,
    /// reads exactly as the document has it.
    pub unchanged: usize,
    /// Why entries need review, most common first.
    pub reasons: Vec<(&'static str, usize)>,
    /// Sections whose count in the document differs from what was
    /// found: year, section, stated, found.
    pub miscounts: Vec<(Year, String, u32, u32)>,
}

impl Report {
    /// Whether every paragraph is accounted for.
    pub fn balances(&self) -> bool {
        self.paragraphs == self.parsed + self.needs_review + self.skipped
            && self.readings == self.parsed + self.needs_review
    }

    /// The report in words, for the owner.
    pub fn summary(&self) -> String {
        let mut lines = vec![
            format!(
                "Paragraphs in the document: {} (and {} empty ones, not kept)",
                self.paragraphs, self.empty
            ),
            format!("  parsed:       {:4}", self.parsed),
            format!("  needs review: {:4}", self.needs_review),
            format!(
                "  skipped:      {:4}  (headings, labels, counts)",
                self.skipped
            ),
            if self.balances() {
                "  Every paragraph is accounted for.".to_owned()
            } else {
                "  THE COUNTS DO NOT BALANCE.".to_owned()
            },
            format!(
                "Works: {}. Readings: {}, of which {} are of a work already read.",
                self.works, self.readings, self.rereads
            ),
            format!(
                "Of the parsed entries, {} read exactly as before when cited afresh and {} differ.",
                self.unchanged,
                self.parsed - self.unchanged
            ),
        ];
        if let Some(note) = descriptions_left_out(self.descriptions) {
            lines.insert(1, format!("  {note}"));
        }
        if self.possible_duplicates > 0 {
            lines.push(format!(
                "{} works share a title and first name with another and may be duplicates.",
                self.possible_duplicates
            ));
        }
        for (year, section, stated, found) in &self.miscounts {
            lines.push(format!(
                "{year} {section}: the document says {stated}, and {found} were found."
            ));
        }
        if !self.reasons.is_empty() {
            lines.push("Why entries need review:".to_owned());
            for (why, count) in &self.reasons {
                lines.push(format!("  {count:4}  {why}"));
            }
        }
        lines.join("\n")
    }
}

/// What to say of descriptions that were left out of a document as it
/// was read, or nothing if there were none.
pub fn descriptions_left_out(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 description under a citation was left out: it is not an entry.".to_owned()),
        many => Some(format!(
            "{many} descriptions under citations were left out: they are not entries."
        )),
    }
}

/// Everything an import would write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// The document's file name, without its folder.
    pub source_file: Line,
    /// The SHA-256 of the document.
    pub source_hash: Line,
    pub works: Vec<PlannedWork>,
    pub paragraphs: Vec<PlannedParagraph>,
    pub report: Report,
}

/// An entry that opens with three hyphens, with the names they stand
/// for written out. `above` is the opening of the entry above, as it
/// was written. With only a full stop after them the hyphens stand
/// for all of it; with marks or more names after them, for its first
/// name.
fn hyphens_filled(entry: &str, above: Option<&str>) -> String {
    let (Some(rest), Some(above)) = (entry.strip_prefix("---"), above) else {
        return entry.to_owned();
    };
    if rest.starts_with('.') {
        return format!("{above}{rest}");
    }
    let mut parts = above.split(", ");
    let unmarked = |part: &str| part.split(" (").next().unwrap_or(part).to_owned();
    let first = match (parts.next(), parts.next()) {
        (Some(family), Some(given)) if !family.contains('(') => {
            format!("{family}, {}", unmarked(given))
        }
        (Some(only), _) => unmarked(only),
        _ => return entry.to_owned(),
    };
    format!("{first}{rest}")
}

/// A work for an entry the reader would not vouch for: its citation
/// is the entry itself, as the owner wrote it, and it is marked for
/// review. The title is the italic stretch, or failing that whatever
/// stands between quotation marks, whichever comes first, or failing
/// both the first words.
fn kept_as_written(entry: &str, section: Option<&str>, untitled: &Line) -> WorkDetails {
    let between = |open: char, close: char| -> Option<&str> {
        let start = entry.find(open)? + open.len_utf8();
        let end = start + entry[start..].find(close)?;
        Some(entry[start..end].trim().trim_end_matches('.'))
    };
    // Whichever comes first is the work's own title: in italics for a
    // book, in quotation marks for something inside one.
    let quoted_first = match (entry.find('“'), entry.find('*')) {
        (Some(quote), Some(italic)) => quote < italic,
        (Some(_), None) => true,
        _ => false,
    };
    let (first, second) = if quoted_first {
        (between('“', '”'), between('*', '*'))
    } else {
        (between('*', '*'), between('“', '”'))
    };
    let title = first
        .or(second)
        .and_then(|found| Line::new(found).ok())
        .or_else(|| {
            let opening: String = entry.chars().take(120).collect();
            Line::new(&opening).ok()
        });
    let mut work = WorkDetails::new(title.unwrap_or_else(|| untitled.clone()));
    let section = section.unwrap_or("").to_lowercase();
    work.work_type = if section.contains("book") {
        WorkType::Book
    } else if section.contains("movie") || section.contains("film") {
        WorkType::Film
    } else {
        WorkType::Other
    };
    work.needs_review = true;
    // An entry too long or too odd to keep as a citation is still kept
    // whole in the record of the document itself.
    work.citation_override = Line::new(entry).ok();
    work
}

/// Works out everything an import of `document` would write.
/// `file_name` is the document's name, without its folder.
pub fn plan(document: &odt::Document, file_name: &str) -> Result<Plan, Error> {
    let source_file = Line::new(file_name).map_err(|why| crate::Invalid::new("file name", why))?;
    let source_hash =
        Line::new(&document.hash).map_err(|why| crate::Invalid::new("document hash", why))?;
    let (kinds, sections) = layout::read(&document.paragraphs);
    let entries: Vec<&odt::Paragraph> = document
        .paragraphs
        .iter()
        .zip(&kinds)
        .filter(|(_, kind)| matches!(kind, layout::Kind::Entry { .. }))
        .map(|(paragraph, _)| paragraph)
        .collect();
    let known = parse::known_names(&entries);
    // The title of an entry from which no title can be taken.
    let untitled = Line::new("Untitled").map_err(|why| crate::Invalid::new("title", why))?;

    let mut works: Vec<PlannedWork> = Vec::new();
    let mut paragraphs = Vec::with_capacity(document.paragraphs.len());
    let mut report = Report {
        paragraphs: document.paragraphs.len(),
        empty: document.empty_paragraphs,
        descriptions: document.description_paragraphs,
        ..Report::default()
    };
    let mut reasons: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut positions: BTreeMap<Year, u32> = BTreeMap::new();
    // The opening of the entry above, as read and as written, for an
    // entry that opens with three hyphens.
    let mut above: Option<parse::Opening> = None;
    let mut above_written: Option<String> = None;

    for (paragraph, kind) in document.paragraphs.iter().zip(&kinds) {
        let mut planned = PlannedParagraph {
            text: paragraph.text.clone(),
            italic_runs: paragraph.italic_runs.clone(),
            year: None,
            status: LegacyStatus::Skipped,
            reason: kind.skip_reason(),
            written: None,
            reading: None,
        };
        let layout::Kind::Entry { year, section } = kind else {
            if let layout::Kind::YearHeading(_) = kind {
                // Three hyphens do not reach back across a year.
                above = None;
                above_written = None;
            }
            report.skipped += 1;
            paragraphs.push(planned);
            continue;
        };
        planned.year = Some(*year);
        let position = positions.entry(*year).or_default();
        let reading = ReadingDetails {
            position_in_year: Some(*position),
            ..ReadingDetails::in_year(*year)
        };
        *position += 1;

        let written = hyphens_filled(&parse::marked(paragraph), above_written.as_deref());
        let details = match parse::read(paragraph, section.as_deref(), above.as_ref(), &known) {
            Ok(read) => {
                planned.status = LegacyStatus::Parsed;
                report.parsed += 1;
                if cite(&read.work, Style::Mla7).marked() == written {
                    report.unchanged += 1;
                }
                above = Some(read.opening);
                read.work
            }
            Err(why) => {
                planned.status = LegacyStatus::NeedsReview;
                planned.reason = Some(why);
                report.needs_review += 1;
                *reasons.entry(why).or_default() += 1;
                above = parse::opening_alone(paragraph, above.as_ref(), &known);
                kept_as_written(&written, section.as_deref(), &untitled)
            }
        };
        // The names this entry opens with, as written, for an entry
        // below that opens with three hyphens. They end where the title
        // begins; with no italics and no quotation marks to show where
        // that is, they cannot be told, and hyphens below stay hyphens.
        above_written = (written.contains(['*', '“']) && !written.starts_with('*'))
            .then(|| {
                let names = written.split('*').next().unwrap_or("");
                let names = names.split(" “").next().unwrap_or(names).trim();
                names.strip_suffix('.').unwrap_or(names).to_owned()
            })
            .filter(|names| !names.is_empty());

        planned.written = Some(written);
        // The same work read again is one work with another reading.
        let index = match works.iter().position(|work| work.details == details) {
            Some(index) => {
                report.rereads += 1;
                index
            }
            None => {
                works.push(PlannedWork {
                    details,
                    readings: Vec::new(),
                });
                works.len() - 1
            }
        };
        works[index].readings.push(reading);
        planned.reading = Some((index, works[index].readings.len() - 1));
        paragraphs.push(planned);
    }

    report.works = works.len();
    report.readings = works.iter().map(|work| work.readings.len()).sum();
    let mut titled: BTreeMap<(String, String), usize> = BTreeMap::new();
    for work in &works {
        let first = work
            .details
            .contributors
            .first()
            .map(|c| c.name.sort_key())
            .unwrap_or_default();
        let mut title = work.details.title.as_str().to_lowercase();
        if let Some(subtitle) = &work.details.subtitle {
            title.push_str(": ");
            title.push_str(&subtitle.as_str().to_lowercase());
        }
        *titled.entry((title, first)).or_default() += 1;
    }
    report.possible_duplicates = titled.values().filter(|n| **n > 1).sum();
    let mut reasons: Vec<(&'static str, usize)> = reasons.into_iter().collect();
    reasons.sort_by_key(|(why, count)| (std::cmp::Reverse(*count), *why));
    report.reasons = reasons;
    report.miscounts = sections
        .iter()
        .filter_map(|section| {
            let stated = section.stated?;
            (stated != section.found).then(|| {
                let name = section.name.clone().unwrap_or_default();
                (section.year, name, stated, section.found)
            })
        })
        .collect();

    Ok(Plan {
        source_file,
        source_hash,
        works,
        paragraphs,
        report,
    })
}

/// How two reading list documents differ, year by year.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    /// Entries that stand under the same year in both, word for word
    /// and italic for italic.
    pub same: usize,
    /// Entries of the first document with no match in the second,
    /// each with its year.
    pub only_in_first: Vec<(Year, String)>,
    /// Entries of the second with no match in the first.
    pub only_in_second: Vec<(Year, String)>,
}

/// Compares the entries of two documents. An entry matches one in the
/// other document that stands under the same year and reads the same,
/// with three hyphens written out as the names they stand for, since
/// what they stand for depends on the entry above. Order within a
/// year, headings, and counts are not compared.
pub fn compare(first: &Plan, second: &Plan) -> Comparison {
    let entries = |plan: &Plan| -> BTreeMap<(Year, String), usize> {
        let mut found = BTreeMap::new();
        for paragraph in &plan.paragraphs {
            if let (Some(year), Some(written)) = (paragraph.year, &paragraph.written) {
                *found.entry((year, written.clone())).or_default() += 1;
            }
        }
        found
    };
    let (a, b) = (entries(first), entries(second));
    let mut comparison = Comparison::default();
    for (entry, count) in &a {
        let other = b.get(entry).copied().unwrap_or(0);
        comparison.same += (*count).min(other);
        for _ in other..*count {
            comparison.only_in_first.push(entry.clone());
        }
    }
    for (entry, count) in &b {
        let other = a.get(entry).copied().unwrap_or(0);
        for _ in other..*count {
            comparison.only_in_second.push(entry.clone());
        }
    }
    // Newest year first, as the documents are laid out.
    comparison
        .only_in_first
        .sort_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)));
    comparison
        .only_in_second
        .sort_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)));
    comparison
}

/// A page for the owner to read before an import is final: what the
/// import found, every entry that needs review with the reason, and
/// every parsed entry whose citation the app now writes differently,
/// the old wording above the new.
///
/// The page holds the owner's own entries, so whoever writes it to
/// disk keeps it as private as the document it came from.
pub fn review_page(plan: &Plan) -> String {
    use crate::mla::Citation;
    let text = |plain: &str| {
        let mut citation = Citation::new();
        citation.push(plain);
        citation.html()
    };
    let cited = |marked: &str| Citation::from_marked(marked).html();
    let mut review = String::new();
    let mut changed = String::new();
    let (mut reviews, mut changes) = (0, 0);
    for paragraph in &plan.paragraphs {
        let (Some(written), Some((work, _))) = (&paragraph.written, paragraph.reading) else {
            continue;
        };
        let year = paragraph.year.map(|y| y.to_string()).unwrap_or_default();
        match paragraph.status {
            LegacyStatus::NeedsReview => {
                reviews += 1;
                review.push_str(&format!(
                    "<div class=\"e\"><div class=\"why\">{year}: {}</div><p>{}</p></div>\n",
                    text(paragraph.reason.unwrap_or("")),
                    cited(written)
                ));
            }
            LegacyStatus::Parsed => {
                let Some(work) = plan.works.get(work) else {
                    continue;
                };
                let now = cite(&work.details, Style::Mla7);
                if &now.marked() != written {
                    changes += 1;
                    changed.push_str(&format!(
                        "<div class=\"e\"><div class=\"why\">{year}</div>\
                         <p class=\"was\">{}</p><p>{}</p></div>\n",
                        cited(written),
                        now.html()
                    ));
                }
            }
            LegacyStatus::Skipped => {}
        }
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n\
         <title>works-read: import review</title>\n<style>\n\
         body {{ font: 16px/1.45 Georgia, serif; max-width: 52em; margin: 2em auto; padding: 0 1em; }}\n\
         h1 {{ font-size: 1.4em; }} h2 {{ font-size: 1.15em; margin-top: 2em; }}\n\
         pre {{ font: 13px/1.4 monospace; background: #f4f4f4; padding: 1em; white-space: pre-wrap; }}\n\
         .e {{ margin: 1em 0; }}\n\
         .why {{ font: 12px/1.4 sans-serif; color: #666; }}\n\
         p {{ margin: 0.15em 0; padding-left: 2em; text-indent: -2em; }}\n\
         .was {{ color: #777; }}\n\
         </style></head><body>\n<h1>Import review: {}</h1>\n<pre>{}</pre>\n\
         <h2>Needs review ({reviews})</h2>\n\
         <p style=\"padding:0;text-indent:0\">Kept exactly as written and shown that way until corrected. \
         Each says what stood in the way of reading it.</p>\n{review}\
         <h2>Cited differently now ({changes})</h2>\n\
         <p style=\"padding:0;text-indent:0\">Read in full. In grey, the entry as written; below it, \
         the citation the app makes from what was read.</p>\n{changed}\
         </body></html>\n",
        text(plan.source_file.as_str()),
        text(&plan.report.summary()),
    )
}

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
