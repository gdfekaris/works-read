use std::io::Read;

use super::{Arrangement, Listing, Options, arrange, docx, odt};
use crate::import::odt as reader;
use crate::mla::cases::Make;
use crate::model::tests::line;
use crate::storage::records_tests::year;
use crate::storage::tests::now;
use crate::{Database, ReadingDetails, WorkType};

/// A small made-up list: two years, a reread, a film, categories.
fn list() -> Database {
    let db = Database::open_in_memory().unwrap();
    let read = |y: i64, position: u32| ReadingDetails {
        position_in_year: Some(position),
        ..ReadingDetails::in_year(year(y))
    };
    let mut zebra = Make::book("Zebra Crossing").author("Okafor, Ada").done();
    zebra.categories = vec![line("Travel")];
    let mut salt = Make::book("The Salt Road").author("Okafor, Ada").done();
    salt.categories = vec![line("travel"), line("History")];
    let tide = Make::book("Low Tide").author("Reyes, Ben").done();
    let film = Make::of(WorkType::Film, "Mornings")
        .short("Harbor Pictures")
        .date("2010")
        .done();
    // Read in this order within 2020: Zebra, Low Tide, Salt Road.
    db.add_entry(&zebra, &read(2020, 0), now()).unwrap();
    db.add_entry(&tide, &read(2020, 1), now()).unwrap();
    let (salt_id, _) = db.add_entry(&salt, &read(2020, 2), now()).unwrap();
    db.add_entry(&film, &read(2019, 0), now()).unwrap();
    db.add_reading(salt_id, &read(2019, 1), now()).unwrap();
    db
}

fn arranged(options: &Options) -> Listing {
    arrange(&list().entries().unwrap(), options)
}

/// Each section as its heading and its citations, italics marked.
fn shown(listing: &Listing) -> Vec<(Option<String>, Vec<String>)> {
    listing
        .sections
        .iter()
        .map(|s| {
            (
                s.heading.clone(),
                s.entries.iter().map(|e| e.citation.marked()).collect(),
            )
        })
        .collect()
}

const ZEBRA: &str = "Okafor, Ada. *Zebra Crossing*. Boston: Harbor, 2019. Print.";
const SALT: &str = "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.";
const TIDE: &str = "Reyes, Ben. *Low Tide*. Boston: Harbor, 2019. Print.";
const FILM: &str = "*Mornings*. Harbor Pictures, 2010. Film.";

fn options(arrangement: Arrangement) -> Options {
    Options {
        arrangement,
        ..Options::default()
    }
}

#[test]
fn by_year_each_year_is_alphabetical_with_hyphens() {
    let listing = arranged(&Options::default());
    assert_eq!(
        shown(&listing),
        [
            (
                Some("2020".to_owned()),
                vec![
                    SALT.to_owned(),
                    "---. *Zebra Crossing*. Boston: Harbor, 2019. Print.".to_owned(),
                    TIDE.to_owned()
                ]
            ),
            // A work read again stands under each year it was read.
            (
                Some("2019".to_owned()),
                vec![FILM.to_owned(), SALT.to_owned()]
            ),
        ]
    );
    assert_eq!(listing.len(), 5);
    assert!(listing.counts);
}

#[test]
fn by_year_as_read_keeps_the_order_finished_and_prints_every_name() {
    let listing = arranged(&options(Arrangement::ByYearAsRead));
    assert_eq!(
        shown(&listing),
        [
            (
                Some("2020".to_owned()),
                vec![ZEBRA.to_owned(), TIDE.to_owned(), SALT.to_owned()]
            ),
            (
                Some("2019".to_owned()),
                vec![FILM.to_owned(), SALT.to_owned()]
            ),
        ]
    );
}

#[test]
fn one_list_has_each_work_once() {
    let listing = arranged(&options(Arrangement::OneList));
    assert_eq!(
        shown(&listing),
        [(
            None,
            vec![
                FILM.to_owned(),
                SALT.to_owned(),
                "---. *Zebra Crossing*. Boston: Harbor, 2019. Print.".to_owned(),
                TIDE.to_owned()
            ]
        )]
    );
    let plain = arranged(&Options {
        hyphens: false,
        ..options(Arrangement::OneList)
    });
    assert_eq!(shown(&plain)[0].1[2], ZEBRA);
}

#[test]
fn by_type_and_by_category() {
    let listing = arranged(&options(Arrangement::ByType));
    let headings: Vec<_> = listing
        .sections
        .iter()
        .map(|s| s.heading.clone().unwrap())
        .collect();
    assert_eq!(headings, ["Books", "Films"]);
    assert_eq!(listing.sections[0].entries.len(), 3);

    let listing = arranged(&options(Arrangement::ByCategory));
    assert_eq!(
        shown(&listing),
        [
            (Some("History".to_owned()), vec![SALT.to_owned()]),
            // Filed under "Travel" and "travel": one category.
            (
                Some("Travel".to_owned()),
                vec![
                    SALT.to_owned(),
                    "---. *Zebra Crossing*. Boston: Harbor, 2019. Print.".to_owned()
                ]
            ),
            (
                Some("Uncategorized".to_owned()),
                vec![FILM.to_owned(), TIDE.to_owned()]
            ),
        ]
    );
}

#[test]
fn years_and_kinds_can_be_left_out() {
    let only_2019 = arranged(&Options {
        years: Some((year(2019), year(2019))),
        ..Options::default()
    });
    assert_eq!(shown(&only_2019).len(), 1);
    assert_eq!(only_2019.len(), 2);
    let films = arranged(&Options {
        types: vec![WorkType::Film],
        ..options(Arrangement::OneList)
    });
    assert_eq!(shown(&films), [(None, vec![FILM.to_owned()])]);
    let nothing = arranged(&Options {
        years: Some((year(1990), year(1991))),
        ..Options::default()
    });
    assert!(nothing.is_empty());
    // An empty list still makes a file that opens.
    let read = reader::read(&odt::write(&nothing).unwrap()).unwrap();
    assert!(read.paragraphs.is_empty());
}

#[test]
fn the_names_of_the_arrangements_are_all_different() {
    let mut names: Vec<&str> = Arrangement::NAMES.iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), 5);
    assert!(!Arrangement::ByYearAsRead.is_alphabetical());
}

/// Each paragraph of a written OpenDocument file, italics marked.
fn read_back(bytes: &[u8]) -> Vec<String> {
    let document = reader::read(bytes).unwrap();
    document
        .paragraphs
        .iter()
        .map(|p| {
            let chars: Vec<char> = p.text.as_str().chars().collect();
            let mut out = String::new();
            for (i, c) in chars.iter().enumerate() {
                let i = u32::try_from(i).unwrap();
                if p.italic_runs.iter().any(|(s, e)| *s == i || *e == i) {
                    out.push('*');
                }
                out.push(*c);
            }
            let end = u32::try_from(chars.len()).unwrap();
            if p.italic_runs.iter().any(|(_, e)| *e == end) {
                out.push('*');
            }
            out
        })
        .collect()
}

#[test]
fn the_opendocument_file_reads_back_as_what_was_written() {
    let listing = arranged(&Options::default());
    let bytes = odt::write(&listing).unwrap();
    assert_eq!(
        read_back(&bytes),
        [
            "2020 (3)",
            SALT,
            "---. *Zebra Crossing*. Boston: Harbor, 2019. Print.",
            TIDE,
            "2019 (2)",
            FILM,
            SALT,
        ]
    );
    let plain = arranged(&Options {
        counts: false,
        ..Options::default()
    });
    assert_eq!(read_back(&odt::write(&plain).unwrap())[0], "2020");
    // The same list always gives the same bytes.
    assert_eq!(odt::write(&listing).unwrap(), bytes);
}

#[test]
fn the_opendocument_file_is_laid_out_as_the_format_asks() {
    let bytes = odt::write(&arranged(&Options::default())).unwrap();
    // The type comes first, by name and uncompressed, so that it can
    // be read straight from the start of the file.
    assert_eq!(&bytes[30..38], b"mimetype");
    assert_eq!(&bytes[38..77], b"application/vnd.oasis.opendocument.text");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(archive.len(), 4);
    let mut styles = String::new();
    archive
        .by_name("styles.xml")
        .unwrap()
        .read_to_string(&mut styles)
        .unwrap();
    // A hanging indent: every line set in, and the first drawn back.
    assert!(styles.contains(r#"fo:margin-left="0.5in" fo:text-indent="-0.5in""#));
    assert!(styles.contains(r#"fo:font-style="italic""#));
    roxmltree::Document::parse(&styles).unwrap();
    let mut manifest = String::new();
    archive
        .by_name("META-INF/manifest.xml")
        .unwrap()
        .read_to_string(&mut manifest)
        .unwrap();
    assert!(manifest.contains("content.xml") && manifest.contains("styles.xml"));
}

/// A list of one work whose every field is trouble for XML.
fn hostile() -> Listing {
    let db = Database::open_in_memory().unwrap();
    let work = Make::book("</text:span><text:p>Break & \"Enter\"</w:t>")
        .author("O'Kafor <Ada>, A&B")
        .short("Harbor ]]> & Sons")
        .done();
    db.add_entry(&work, &ReadingDetails::in_year(year(2020)), now())
        .unwrap();
    arrange(&db.entries().unwrap(), &Options::default())
}

#[test]
fn text_from_the_list_is_never_markup_in_either_file() {
    let listing = hostile();
    let expected = "O'Kafor <Ada>, A&B. *</text:span><text:p>Break & \"Enter\"</w:t>*. Boston: Harbor ]]> & Sons, 2019. Print.";
    // Read back, the words are exactly the words, in one paragraph.
    assert_eq!(
        read_back(&odt::write(&listing).unwrap()),
        ["2020 (1)", expected]
    );

    let paragraphs = word_paragraphs(&docx::write(&listing).unwrap());
    assert_eq!(paragraphs.len(), 2);
    assert_eq!(paragraphs[1].1, expected);
}

/// Each paragraph of a written Word file: whether it has a hanging
/// indent, and its text with italics marked.
fn word_paragraphs(bytes: &[u8]) -> Vec<(bool, String)> {
    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut text = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    let xml = roxmltree::Document::parse(&text).unwrap();
    xml.descendants()
        .filter(|n| n.has_tag_name((W, "p")))
        .map(|p| {
            let hanging = p
                .descendants()
                .any(|n| n.has_tag_name((W, "ind")) && n.attribute((W, "hanging")) == Some("720"));
            let mut out = String::new();
            for run in p.children().filter(|n| n.has_tag_name((W, "r"))) {
                let italic = run.descendants().any(|n| n.has_tag_name((W, "i")));
                let words: String = run
                    .descendants()
                    .filter(|n| n.has_tag_name((W, "t")))
                    .filter_map(|n| n.text())
                    .collect();
                if italic {
                    out.push_str(&format!("*{words}*"));
                } else {
                    out.push_str(&words);
                }
            }
            (hanging, out)
        })
        .collect()
}

#[test]
fn the_word_file_holds_the_same_list_with_italics_and_hanging_indents() {
    let listing = arranged(&Options::default());
    let bytes = docx::write(&listing).unwrap();
    assert_eq!(
        word_paragraphs(&bytes),
        [
            (false, "2020 (3)".to_owned()),
            (true, SALT.to_owned()),
            (
                true,
                "---. *Zebra Crossing*. Boston: Harbor, 2019. Print.".to_owned()
            ),
            (true, TIDE.to_owned()),
            (false, "2019 (2)".to_owned()),
            (true, FILM.to_owned()),
            (true, SALT.to_owned()),
        ]
    );
    assert_eq!(docx::write(&listing).unwrap(), bytes);
    // The parts a Word file must have, each well-formed.
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    for name in ["[Content_Types].xml", "_rels/.rels", "word/document.xml"] {
        let mut text = String::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        roxmltree::Document::parse(&text).unwrap();
    }
    // Spaces at the edge of a run are kept.
    let mut document = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut document)
        .unwrap();
    assert!(document.contains("xml:space=\"preserve\">Okafor, Ada. </w:t>"));
}

#[test]
fn a_written_list_can_be_read_in_again_as_a_reading_list() {
    // The exported document has the layout the importer reads: years,
    // then entries. So a list survives being written and read back.
    let db = list();
    let listing = arrange(
        &db.entries().unwrap(),
        &Options {
            counts: false,
            ..Options::default()
        },
    );
    let document = reader::read(&odt::write(&listing).unwrap()).unwrap();
    let plan = crate::import::plan(&document, "exported.odt").unwrap();
    assert!(plan.report.balances());
    assert_eq!(
        (
            plan.report.parsed,
            plan.report.needs_review,
            plan.report.skipped
        ),
        (5, 0, 2)
    );
    // Every entry reads exactly as it was written.
    assert_eq!(plan.report.unchanged, 5);
    assert!(
        plan.works
            .iter()
            .any(|w| w.details.work_type == WorkType::Film)
    );
    assert_eq!(plan.report.rereads, 1);
}

/// Two works by one author, the first with a description that is
/// trouble for XML and typed over two lines, the second with none.
fn described() -> Vec<crate::Entry> {
    let db = Database::open_in_memory().unwrap();
    let mut salt = Make::book("The Salt Road").author("Okafor, Ada").done();
    salt.description =
        Some(crate::Prose::new("A year on the <salt> road & back.\nTold by season.").unwrap());
    let zebra = Make::book("Zebra Crossing").author("Okafor, Ada").done();
    // Read in this order, so that every arrangement has Salt first.
    for (position, work) in [&salt, &zebra].into_iter().enumerate() {
        let reading = ReadingDetails {
            position_in_year: Some(position as u32),
            ..ReadingDetails::in_year(year(2020))
        };
        db.add_entry(work, &reading, now()).unwrap();
    }
    db.entries().unwrap()
}

const ANNOTATION: &str = "A year on the <salt> road & back. Told by season.";

#[test]
fn descriptions_follow_their_citations_only_when_asked_for() {
    let entries = described();
    let plain = arrange(&entries, &Options::default());
    assert!(
        plain.sections[0]
            .entries
            .iter()
            .all(|e| e.annotation.is_none())
    );

    for arrangement in Arrangement::NAMES.iter().map(|(_, a)| *a) {
        let listing = arrange(
            &entries,
            &Options {
                arrangement,
                descriptions: true,
                ..Options::default()
            },
        );
        let found: Vec<Option<&str>> = (listing.sections.iter())
            .flat_map(|s| &s.entries)
            .map(|e| e.annotation.as_deref())
            .collect();
        // One paragraph for the work that has a description, nothing
        // for the one that has none, and the count is still of works.
        assert_eq!(found, [Some(ANNOTATION), None], "{arrangement:?}");
        assert_eq!(listing.len(), 2);
    }
}

#[test]
fn an_annotation_is_a_paragraph_of_its_own_set_in_under_the_citation() {
    let listing = arrange(
        &described(),
        &Options {
            descriptions: true,
            ..Options::default()
        },
    );
    // The three hyphens still stand for the author above, across the
    // annotation between the two citations.
    let zebra = "---. *Zebra Crossing*. Boston: Harbor, 2019. Print.";
    let bytes = odt::write(&listing).unwrap();
    // Read back in, the annotation is known for what it is and left
    // out, so an annotated list imports and compares as a plain one.
    assert_eq!(read_back(&bytes), ["2020 (2)", SALT, zebra]);
    let annotated = reader::read(&bytes).unwrap();
    assert_eq!(annotated.description_paragraphs, 1);
    let plain = arrange(&described(), &Options::default());
    let plain = reader::read(&odt::write(&plain).unwrap()).unwrap();
    assert_eq!(plain.description_paragraphs, 0);
    let (annotated, plain) = (
        crate::import::plan(&annotated, "annotated.odt").unwrap(),
        crate::import::plan(&plain, "plain.odt").unwrap(),
    );
    assert_eq!(annotated.report.descriptions, 1);
    assert!(annotated.report.summary().contains("1 description under"));
    assert!(!plain.report.summary().contains("description"));
    assert_eq!(annotated.works, plain.works);
    let compared = crate::import::compare(&annotated, &plain);
    assert_eq!(compared.same, 2);
    assert!(compared.only_in_first.is_empty() && compared.only_in_second.is_empty());
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut content = String::new();
    archive
        .by_name("content.xml")
        .unwrap()
        .read_to_string(&mut content)
        .unwrap();
    assert_eq!(
        content
            .matches("text:style-name=\"Works_20_Read_20_Description\"")
            .count(),
        1
    );

    let paragraphs = word_paragraphs(&docx::write(&listing).unwrap());
    assert_eq!(
        paragraphs,
        [
            (false, "2020 (2)".to_owned()),
            (true, SALT.to_owned()),
            // Set in, but with no line drawn back.
            (false, ANNOTATION.to_owned()),
            (true, zebra.to_owned()),
        ]
    );
}
