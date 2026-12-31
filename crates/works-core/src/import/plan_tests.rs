use super::odt::tests::odt;
use super::{Plan, odt, plan};
use crate::mla::{Style, cite};
use crate::storage::tests::now;
use crate::{Database, Error, LegacyStatus};

/// A made-up reading list as an OpenDocument file. Each line is a
/// paragraph; asterisks mark italics.
fn document(lines: &[&str]) -> odt::Document {
    let mut body = String::new();
    for line in lines {
        body.push_str("<text:p>");
        for (n, part) in line.split('*').enumerate() {
            let text = part.replace('&', "&amp;").replace('<', "&lt;");
            if n % 2 == 1 {
                body.push_str(&format!(
                    "<text:span text:style-name=\"T2\">{text}</text:span>"
                ));
            } else {
                body.push_str(&text);
            }
        }
        body.push_str("</text:p>");
    }
    odt::read(&odt(&body)).unwrap()
}

const LIST: &[&str] = &[
    "My Reading",
    "total: 7",
    "2020",
    "Books",
    "(6)",
    "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.",
    "---. *Zebra Crossing*. 1999. Boston: Harbor, 2019. Print.",
    "---, and Ben Reyes (illustrator). *Maps*. Boston: Harbor, 2019. Print.",
    "Reyes, Ben. *Low Tide*. Narrated by Di Abbot, Harbor Audio, 2019. Audiobook.",
    "Varga, Ilse. *Winter Arithmetic*. Trans. Tom Hale. Boston: Harbor, 2019. Print. Signed.",
    "Films (1)",
    "*Low Tide*. Screenplay by the Reyes brothers. 1991. Harbor Pictures. DVD.",
    "2019",
    "Books",
    "(2)",
    "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.",
    "---. A title with no italics at all. Print.",
];

fn planned() -> Plan {
    plan(&document(LIST), "list.odt").unwrap()
}

#[test]
fn every_paragraph_is_parsed_kept_for_review_or_skipped() {
    let plan = planned();
    let report = &plan.report;
    assert!(report.balances(), "{}", report.summary());
    assert_eq!(report.paragraphs, LIST.len());
    assert_eq!(plan.paragraphs.len(), LIST.len());
    // Five headings and labels and counts under 2020, three under
    // 2019, and two lines above the first year.
    assert_eq!(
        (report.parsed, report.needs_review, report.skipped),
        (5, 3, 9)
    );
    assert_eq!(report.readings, 8);
    // The same book read in two years is one work.
    assert_eq!((report.works, report.rereads), (7, 1));
    // Four parsed entries read as before; the audiobook is cited the
    // handbook's way and so differs.
    assert_eq!(report.unchanged, 4);
    // The owner's count of the first section is one too many.
    assert_eq!(report.miscounts.len(), 1);
    assert_eq!((report.miscounts[0].2, report.miscounts[0].3), (6, 5));
    for paragraph in &plan.paragraphs {
        match paragraph.status {
            LegacyStatus::Skipped => {
                assert!(paragraph.reason.is_some() && paragraph.reading.is_none());
            }
            LegacyStatus::NeedsReview => {
                assert!(paragraph.reason.is_some() && paragraph.reading.is_some());
            }
            LegacyStatus::Parsed => {
                assert!(paragraph.reason.is_none() && paragraph.reading.is_some());
            }
        }
    }
    let summary = report.summary();
    assert!(
        summary.contains("Every paragraph is accounted for."),
        "{summary}"
    );
    assert!(
        summary.contains("the document says 6, and 5 were found"),
        "{summary}"
    );
}

#[test]
fn an_entry_the_reader_would_not_vouch_for_is_kept_as_written() {
    let plan = planned();
    let kept: Vec<String> = plan
        .works
        .iter()
        .filter(|work| work.details.needs_review)
        .map(|work| cite(&work.details, Style::Mla7).marked())
        .collect();
    assert_eq!(
        kept,
        [
            // Three hyphens are written out, since on its own the
            // entry would not say whose it is.
            "Okafor, Ada, and Ben Reyes (illustrator). *Maps*. Boston: Harbor, 2019. Print.",
            "*Low Tide*. Screenplay by the Reyes brothers. 1991. Harbor Pictures. DVD.",
            "Okafor, Ada. A title with no italics at all. Print.",
        ]
    );
    let titles: Vec<&str> = plan
        .works
        .iter()
        .filter(|work| work.details.needs_review)
        .map(|work| work.details.title.as_str())
        .collect();
    assert_eq!(titles[..2], ["Maps", "Low Tide"]);
    assert!(titles[2].starts_with("Okafor, Ada. A title"));
    let whys: Vec<&str> = plan.report.reasons.iter().map(|(why, _)| *why).collect();
    assert_eq!(whys.len(), 3);
}

#[test]
fn readings_keep_the_documents_order_within_each_year() {
    let plan = planned();
    let mut placed: Vec<(u16, u32, String)> = Vec::new();
    for work in &plan.works {
        for reading in &work.readings {
            placed.push((
                reading.year_read.get(),
                reading.position_in_year.unwrap(),
                work.details.title.to_string(),
            ));
        }
    }
    placed.sort();
    let in_2020: Vec<&str> = placed
        .iter()
        .filter(|(year, _, _)| *year == 2020)
        .map(|(_, _, title)| title.as_str())
        .collect();
    assert_eq!(
        in_2020,
        [
            "The Salt Road",
            "Zebra Crossing",
            "Maps",
            "Low Tide",
            "Winter Arithmetic",
            "Low Tide"
        ]
    );
    assert_eq!(
        placed.iter().filter(|(year, _, _)| *year == 2019).count(),
        2
    );
}

#[test]
fn the_plan_is_written_whole_and_reads_back() {
    let plan = planned();
    let db = Database::open_in_memory().unwrap();
    db.import_document(&plan, now()).unwrap();
    db.check().unwrap();

    let entries = db.entries().unwrap();
    assert_eq!(entries.len(), 8);
    assert_eq!(entries[0].reading.details.year_read.get(), 2020);
    let cited: Vec<String> = entries
        .iter()
        .take(4)
        .map(|e| cite(&e.work.details, Style::Mla7).marked())
        .collect();
    assert_eq!(
        cited,
        [
            "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.",
            "Okafor, Ada. *Zebra Crossing*. 1999. Boston: Harbor, 2019. Print.",
            "Okafor, Ada, and Ben Reyes (illustrator). *Maps*. Boston: Harbor, 2019. Print.",
            "Reyes, Ben. *Low Tide*. Narr. Di Abbot. Harbor Audio, 2019. Digital file.",
        ]
    );
    // The book read twice is one work.
    assert_eq!(entries[0].work.id, entries[6].work.id);

    // Every paragraph is kept exactly, in order, with its italics.
    let kept = db.legacy_entries().unwrap();
    assert_eq!(kept.len(), LIST.len());
    for (entry, line) in kept.iter().zip(LIST) {
        assert_eq!(entry.details.original_text.as_str(), line.replace('*', ""));
        assert_eq!(entry.details.source_file.as_str(), "list.odt");
        assert_eq!(entry.details.source_hash.as_str().len(), 64);
    }
    assert_eq!(kept[5].details.italic_runs, [(13, 26)]);
    assert_eq!(kept[5].details.status, LegacyStatus::Parsed);
    assert!(kept[5].details.reading.is_some());
    assert_eq!(kept[2].details.status, LegacyStatus::Skipped);
    assert_eq!(
        kept[2].details.skip_reason.as_ref().unwrap().as_str(),
        "a year heading"
    );
    assert_eq!(kept[2].details.reading, None);
    assert_eq!(kept[7].details.status, LegacyStatus::NeedsReview);
    assert!(kept[7].details.skip_reason.is_some());
    let linked = kept.iter().filter(|e| e.details.reading.is_some()).count();
    assert_eq!(linked, 8);
}

#[test]
fn a_document_is_imported_once() {
    let plan = planned();
    let db = Database::open_in_memory().unwrap();
    db.import_document(&plan, now()).unwrap();
    assert!(matches!(
        db.import_document(&plan, now()),
        Err(Error::AlreadyImported)
    ));
    assert_eq!(db.entries().unwrap().len(), 8);
    // The same list in another file is another document.
    let mut other: Vec<&str> = LIST.to_vec();
    other.push("Lund, Cy. *Voices*. Boston: Harbor, 2019. Print.");
    let other = super::plan(&document(&other), "list-2.odt").unwrap();
    db.import_document(&other, now()).unwrap();
    assert_eq!(db.entries().unwrap().len(), 17);
}

#[test]
fn a_refused_import_changes_nothing() {
    let mut plan = planned();
    // A reading dated outside its year, which the storage refuses.
    let last = plan.works.len() - 1;
    plan.works[last].readings[0].finished_on = Some("1999-01-01".parse().unwrap());
    let db = Database::open_in_memory().unwrap();
    assert!(db.import_document(&plan, now()).is_err());
    assert!(db.entries().unwrap().is_empty());
    assert!(db.legacy_entries().unwrap().is_empty());
    assert!(db.people().unwrap().is_empty());
}

#[test]
fn three_hyphens_do_not_reach_back_across_a_year() {
    let plan = plan(
        &document(&[
            "2020",
            "Okafor, Ada. *Alpha*. Boston: Harbor, 2019. Print.",
            "2019",
            "---. *Bravo*. Boston: Harbor, 2019. Print.",
        ]),
        "list.odt",
    )
    .unwrap();
    assert_eq!((plan.report.parsed, plan.report.needs_review), (1, 1));
    assert_eq!(
        plan.works[1]
            .details
            .citation_override
            .as_ref()
            .unwrap()
            .as_str(),
        "---. *Bravo*. Boston: Harbor, 2019. Print."
    );
}

#[test]
fn an_empty_or_unlaid_out_document_gives_an_empty_plan() {
    let plan = plan(
        &document(&["Just a note.", "And another line."]),
        "notes.odt",
    )
    .unwrap();
    assert_eq!((plan.works.len(), plan.report.skipped), (0, 2));
    assert!(plan.report.balances());
    let db = Database::open_in_memory().unwrap();
    db.import_document(&plan, now()).unwrap();
    assert_eq!(db.legacy_entries().unwrap().len(), 2);
}

#[test]
fn the_review_page_shows_what_needs_review_and_what_changed() {
    let page = super::review_page(&planned());
    assert!(page.contains("<h2>Needs review (3)</h2>"), "{page}");
    assert!(page.contains("<h2>Cited differently now (1)</h2>"));
    assert!(page.contains("Every paragraph is accounted for."));
    // The audiobook, as written and as cited now.
    assert!(page.contains(
        "<p class=\"was\">Reyes, Ben. <i>Low Tide</i>. Narrated by Di Abbot, Harbor Audio, 2019. Audiobook.</p>"
    ));
    assert!(page.contains(
        "<p>Reyes, Ben. <i>Low Tide</i>. Narr. Di Abbot. Harbor Audio, 2019. Digital file.</p>"
    ));
    // An entry that reads the same now is not listed.
    assert!(!page.contains("Zebra Crossing"));
    // An entry's own text cannot become markup on the page.
    let hostile = plan(
        &document(&[
            "2020",
            "Okafor, Ada. *<script>alert(1)</script>* & more <b>bold</b>.",
        ]),
        "<list>.odt",
    )
    .unwrap();
    let page = super::review_page(&hostile);
    assert!(!page.contains("<script>") && !page.contains("<b>"));
    assert!(page.contains("&lt;script&gt;") && page.contains("&lt;list&gt;.odt"));
}

#[test]
fn two_documents_are_compared_year_by_year() {
    let first = plan(
        &document(&[
            "2020",
            "Books (3)",
            "Okafor, Ada. *Alpha*. Boston: Harbor, 2019. Print.",
            "---. *Bravo*. Boston: Harbor, 2019. Print.",
            "Reyes, Ben. *Charlie*. Boston: Harbor, 2019. Print.",
            "2019",
            "Okafor, Ada. *Alpha*. Boston: Harbor, 2019. Print.",
        ]),
        "first.odt",
    )
    .unwrap();
    // The same list in another order, with other headings, the hyphens
    // written out, one entry reworded, and one moved to another year.
    let second = plan(
        &document(&[
            "2020 (2)",
            "Reyes, Ben. *Charlie*. Boston: Harbor, 2019. Digital file.",
            "Okafor, Ada. *Bravo*. Boston: Harbor, 2019. Print.",
            "2019 (2)",
            "Okafor, Ada. *Alpha*. Boston: Harbor, 2019. Print.",
            "Okafor, Ada. *Alpha*. Boston: Harbor, 2019. Print.",
        ]),
        "second.odt",
    )
    .unwrap();
    let found = super::compare(&first, &second);
    assert_eq!(found.same, 2);
    let years = |list: &[(crate::Year, String)]| -> Vec<(u16, String)> {
        list.iter()
            .map(|(y, text)| (y.get(), text.clone()))
            .collect()
    };
    assert_eq!(
        years(&found.only_in_first),
        [
            (
                2020,
                "Okafor, Ada. *Alpha*. Boston: Harbor, 2019. Print.".to_owned()
            ),
            (
                2020,
                "Reyes, Ben. *Charlie*. Boston: Harbor, 2019. Print.".to_owned()
            ),
        ]
    );
    assert_eq!(
        years(&found.only_in_second),
        [
            (
                2020,
                "Reyes, Ben. *Charlie*. Boston: Harbor, 2019. Digital file.".to_owned()
            ),
            (
                2019,
                "Okafor, Ada. *Alpha*. Boston: Harbor, 2019. Print.".to_owned()
            ),
        ]
    );
    // A document compared with itself differs nowhere.
    let itself = super::compare(&first, &first);
    assert_eq!(itself.same, 4);
    assert!(itself.only_in_first.is_empty() && itself.only_in_second.is_empty());
}

#[test]
fn hyphens_below_an_entry_with_no_title_marked_stay_hyphens() {
    // With no italics, where the names end cannot be told, so the
    // entry below is kept with its hyphens and nothing is invented.
    let plan = plan(
        &document(&[
            "2020",
            "Okafor, Ada. A title with no italics. Boston: Harbor, 2019. Print.",
            "---. *Bravo*. Boston: Harbor, 2019. Print.",
        ]),
        "list.odt",
    )
    .unwrap();
    let written: Vec<&str> = plan
        .paragraphs
        .iter()
        .filter_map(|p| p.written.as_deref())
        .collect();
    assert_eq!(written[1], "---. *Bravo*. Boston: Harbor, 2019. Print.");
    assert_eq!(plan.report.needs_review, 2);
}
