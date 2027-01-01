use std::os::unix::fs::PermissionsExt;

use super::datafile::{DataFile, DataFileProblem, MAX_BYTES, VERSION};
use super::records_tests::{full_reading, full_work, year};
use super::tests::{now, temp_data};
use crate::model::tests::{author, line};
use crate::{
    Database, Error, LegacyDetails, LegacyStatus, ReadingDetails, Timestamp, Verbatim, WorkDetails,
};

/// A made-up reading list in the format's first version, holding every
/// kind of record and every field. It is kept for good: any later
/// version of the app must still read it.
const GOLDEN: &str = include_str!("testdata/data_v1.json");

fn golden() -> DataFile {
    DataFile::from_json(GOLDEN.as_bytes()).unwrap()
}

fn problem(text: &str) -> DataFileProblem {
    match DataFile::from_json(text.as_bytes()) {
        Err(Error::DataFile(problem)) => problem,
        Err(Error::Invalid(refused)) => panic!("refused as {refused}"),
        other => panic!("not refused as a data file: {other:?}"),
    }
}

/// A reading list built through the app's own functions, with a little
/// of everything: a reread, the trash, an unused category, entries of
/// an old document.
fn built() -> Database {
    let db = Database::open_in_memory().unwrap();
    let later = Timestamp::from_unix(1_798_700_000).unwrap();
    let (essay, first) = db.add_entry(&full_work(), &full_reading(), now()).unwrap();
    let again = db
        .add_reading(essay, &ReadingDetails::in_year(year(2015)), later)
        .unwrap();
    db.trash_reading(again, later).unwrap();
    let mut salt = WorkDetails::new(line("The Salt Road"));
    salt.contributors = vec![author("Okafor", "Ada"), author("Varga", "Ilse")];
    salt.categories = vec![line("Travel")];
    let (salt, _) = db
        .add_entry(&salt, &ReadingDetails::in_year(year(2014)), now())
        .unwrap();
    db.trash_work(salt, later).unwrap();
    db.add_entry(
        &WorkDetails::new(line("Untitled Pamphlet")),
        &ReadingDetails::in_year(year(2014)),
        now(),
    )
    .unwrap();
    let unused = db
        .categories()
        .unwrap()
        .into_iter()
        .find(|c| c.name.as_str() == "Winter")
        .unwrap();
    db.rename_category(unused.id, &line("Cold Months")).unwrap();
    for (position, reading) in [(0, Some(first)), (1, None)] {
        db.add_legacy_entry(&LegacyDetails {
            source_file: line("list.odt"),
            source_hash: line("abc123"),
            position,
            year_read: Some(year(2026)),
            original_text: Verbatim::new(" Varga, Ilse.\tWinter “Arithmetic”. ").unwrap(),
            italic_runs: vec![(14, 21), (22, 33)],
            status: LegacyStatus::NeedsReview,
            skip_reason: None,
            reading,
        })
        .unwrap();
    }
    db
}

/// The same list in the format's second version, which adds the
/// foreword and afterword roles. Released: never rewritten.
const GOLDEN_V2: &str = include_str!("testdata/data_v2.json");

#[test]
fn the_second_versions_file_reads_in_and_is_written_out_in_the_newest() {
    assert!(GOLDEN_V2.contains("\"foreword\"") && GOLDEN_V2.contains("\"afterword\""));
    let file = DataFile::from_json(GOLDEN_V2.as_bytes()).unwrap();
    assert_eq!(file.version, 2);
    let db = Database::open_in_memory().unwrap();
    db.import(&file).unwrap();
    db.check().unwrap();
    let again = db.export(file.exported_at).unwrap();
    let mut newest = file.clone();
    newest.version = VERSION;
    assert_eq!(again, newest);
}

/// The same list in the format's third version, which adds the author
/// of the book a piece is in.
const GOLDEN_V3: &str = include_str!("testdata/data_v3.json");

#[test]
fn the_third_versions_file_reads_in_and_is_written_out_in_the_newest() {
    assert!(GOLDEN_V3.contains("\"book_author\"") && !GOLDEN_V3.contains("\"description\""));
    let file = DataFile::from_json(GOLDEN_V3.as_bytes()).unwrap();
    assert_eq!(file.version, 3);
    assert!(file.works.iter().all(|work| work.description.is_none()));
    let db = Database::open_in_memory().unwrap();
    db.import(&file).unwrap();
    db.check().unwrap();
    let again = db.export(file.exported_at).unwrap();
    let mut newest = file.clone();
    newest.version = VERSION;
    assert_eq!(again, newest);
    // Written out, it is the newest reference file but for the
    // description that only that one has.
    assert_eq!(
        again.to_json().unwrap(),
        GOLDEN_V4.replace(
            "\"description\": \"Essays on a northern winter.\"",
            "\"description\": null"
        )
    );
}

/// The same list in the format's fourth version, which adds a
/// description to each work.
const GOLDEN_V4: &str = include_str!("testdata/data_v4.json");

#[test]
fn the_fourth_versions_file_reads_in_and_writes_out_unchanged() {
    assert!(GOLDEN_V4.contains("\"description\": \"Essays on a northern winter.\""));
    let file = DataFile::from_json(GOLDEN_V4.as_bytes()).unwrap();
    assert_eq!(file.version, 4);
    let db = Database::open_in_memory().unwrap();
    db.import(&file).unwrap();
    db.check().unwrap();
    let again = db.export(file.exported_at).unwrap();
    assert_eq!(again, file);
    let text = again.to_json().unwrap();
    if std::env::var_os("WORKS_WRITE_GOLDEN_V4").is_some() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/storage/testdata/data_v4.json"
        );
        std::fs::write(path, &text).unwrap();
    }
    assert_eq!(text, GOLDEN_V4);
}

#[test]
fn the_first_versions_file_reads_in_and_writes_out_unchanged() {
    let file = golden();
    let db = Database::open_in_memory().unwrap();
    let imported = db.import(&file).unwrap();
    assert_eq!(
        (
            imported.works,
            imported.readings,
            imported.people,
            imported.categories,
            imported.legacy_entries
        ),
        (2, 3, 3, 2, 2)
    );
    db.check().unwrap();
    // It is written out again as the same list in the newest format.
    let again = db.export(file.exported_at).unwrap();
    let mut newest = file.clone();
    newest.version = VERSION;
    assert_eq!(again, newest);

    // And the app sees in it what the file says.
    let entries = db.entries().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].work.details.title.as_str(), "Winter Arithmetic");
    assert_eq!(entries[0].work.details.contributors.len(), 3);
    assert_eq!(db.trash().unwrap().len(), 2);
    assert_eq!(
        db.legacy_entries().unwrap()[0].details.reading,
        Some(db.trash().unwrap()[1].reading.id)
    );
}

#[test]
fn export_then_import_gives_back_the_same_list() {
    let first = built();
    let exported = first.export(now()).unwrap();
    let text = exported.to_json().unwrap();

    let second = Database::open_in_memory().unwrap();
    second
        .import(&DataFile::from_json(text.as_bytes()).unwrap())
        .unwrap();
    second.check().unwrap();
    let again = second.export(now()).unwrap();
    assert_eq!(again, exported);
    assert_eq!(again.to_json().unwrap(), text);

    // Seen through the app's own functions too, the lists match in
    // everything but the row numbers.
    let lines = |db: &Database| -> Vec<_> {
        db.entries()
            .unwrap()
            .into_iter()
            .chain(db.trash().unwrap())
            .map(|e| {
                let (r, w) = (e.reading, e.work);
                (
                    r.uid,
                    r.details,
                    r.created_at,
                    r.updated_at,
                    r.deleted_at,
                    w.uid,
                    w.details,
                    w.created_at,
                    w.updated_at,
                    w.deleted_at,
                )
            })
            .collect()
    };
    assert_eq!(lines(&first), lines(&second));
    assert_eq!(lines(&first).len(), 4);
    let named = |db: &Database| -> Vec<_> {
        db.people()
            .unwrap()
            .into_iter()
            .map(|p| (p.uid, p.name))
            .collect()
    };
    assert_eq!(named(&first), named(&second));
    let filed = |db: &Database| -> Vec<_> {
        db.categories()
            .unwrap()
            .into_iter()
            .map(|c| (c.uid, c.name))
            .collect()
    };
    assert_eq!(filed(&first), filed(&second));
    assert_eq!(filed(&first).len(), 3);
    let old = |db: &Database| -> Vec<_> {
        db.legacy_entries()
            .unwrap()
            .into_iter()
            .map(|e| {
                (
                    e.uid,
                    e.details.original_text,
                    e.details.italic_runs,
                    e.details.reading.is_some(),
                )
            })
            .collect()
    };
    assert_eq!(old(&first), old(&second));
}

#[test]
fn an_empty_list_exports_and_imports() {
    let empty = Database::open_in_memory().unwrap().export(now()).unwrap();
    let text = empty.to_json().unwrap();
    let db = Database::open_in_memory().unwrap();
    let imported = db
        .import(&DataFile::from_json(text.as_bytes()).unwrap())
        .unwrap();
    assert_eq!(imported.works + imported.readings + imported.people, 0);
    assert_eq!(db.export(now()).unwrap(), empty);
}

#[test]
fn every_column_of_the_schema_is_accounted_for() {
    // Each table's columns, and whether the data file carries them. A
    // column added to the schema fails this test until it is either
    // exported or listed here as deliberately left out.
    const CARRIED: &[(&str, &[&str])] = &[
        (
            "person",
            &[
                "uuid",
                "family_name",
                "given_names",
                "suffix",
                "literal_name",
            ],
        ),
        ("category", &["uuid", "name"]),
        (
            "work",
            &[
                "uuid",
                "work_type",
                "title",
                "subtitle",
                "container_title",
                "container_number",
                "location",
                "publication_date",
                "accessed_on",
                "publisher",
                "publisher_short",
                "publication_city",
                "original_publication",
                "edition_statement",
                "volume",
                "series",
                "format",
                "medium",
                "isbn13",
                "language",
                "page_count",
                "description",
                "notes",
                "citation_override",
                "needs_review",
                "created_at",
                "updated_at",
                "deleted_at",
            ],
        ),
        (
            "work_contributor",
            &["work_id", "position", "person_id", "role"],
        ),
        ("work_category", &["work_id", "category_id"]),
        (
            "work_attribute",
            &["work_id", "key", "value", "source", "confirmed"],
        ),
        (
            "reading",
            &[
                "uuid",
                "work_id",
                "year_read",
                "finished_on",
                "position_in_year",
                "rating",
                "notes",
                "created_at",
                "updated_at",
                "deleted_at",
            ],
        ),
        (
            "legacy_entry",
            &[
                "uuid",
                "source_file",
                "source_hash",
                "position",
                "year_read",
                "original_text",
                "italic_runs",
                "status",
                "skip_reason",
                "reading_id",
            ],
        ),
    ];
    // Row numbers differ between databases; the sort key is worked out
    // from the name.
    const LEFT_OUT: &[&str] = &["id", "sort_key"];
    // Not part of the list: what was spent on the model, what the
    // catalog answered, and this computer's settings.
    const TABLES_LEFT_OUT: &[&str] = &["model_usage", "catalog_cache", "setting"];

    let db = Database::open_in_memory().unwrap();
    let mut stmt = db
        .conn
        .prepare(
            "SELECT m.name, p.name FROM sqlite_schema m, pragma_table_info(m.name) p
             WHERE m.type = 'table' ORDER BY m.name, p.cid",
        )
        .unwrap();
    let columns: Vec<(String, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    for table in TABLES_LEFT_OUT {
        assert!(columns.iter().any(|(t, _)| t == table), "{table}");
    }
    let columns: Vec<(String, String)> = columns
        .into_iter()
        .filter(|(t, _)| !TABLES_LEFT_OUT.contains(&t.as_str()))
        .collect();
    assert!(columns.len() > 60);
    for (table, column) in &columns {
        let carried = CARRIED
            .iter()
            .any(|(t, cs)| t == table && cs.contains(&column.as_str()));
        assert!(
            carried || LEFT_OUT.contains(&column.as_str()),
            "{table}.{column} is neither exported nor listed as left out"
        );
    }
    let listed: usize = CARRIED.iter().map(|(_, cs)| cs.len()).sum();
    let left_out = columns
        .iter()
        .filter(|(_, c)| LEFT_OUT.contains(&c.as_str()))
        .count();
    assert_eq!(listed + left_out, columns.len());
    // Every carried column appears, by name or as the reference it
    // stands for, in the golden file, with a value that is not null in
    // at least one record.
    for name in CARRIED.iter().flat_map(|(_, cs)| cs.iter()) {
        let key = match *name {
            "work_id" => "work",
            "person_id" => "person",
            "category_id" => "categories",
            "reading_id" => "reading",
            "position" => continue,
            other => other,
        };
        let filled = GOLDEN_V4
            .lines()
            .any(|l| l.trim_start().starts_with(&format!("\"{key}\": ")) && !l.contains(": null"));
        assert!(filled, "{name} is never filled in the golden file");
    }
}

#[test]
fn a_list_that_already_holds_something_takes_no_file() {
    let db = Database::open_in_memory().unwrap();
    db.add_entry(
        &WorkDetails::new(line("Already Here")),
        &ReadingDetails::in_year(year(2020)),
        now(),
    )
    .unwrap();
    assert!(matches!(
        db.import(&golden()),
        Err(Error::DataFile(DataFileProblem::NotEmpty))
    ));
    assert_eq!(db.entries().unwrap().len(), 1);
    // Emptied of entries but not of categories is still not empty.
    let db = Database::open_in_memory().unwrap();
    let mut filed = WorkDetails::new(line("Filed"));
    filed.categories = vec![line("History")];
    let (work, _) = db
        .add_entry(&filed, &ReadingDetails::in_year(year(2020)), now())
        .unwrap();
    db.trash_work(work, now()).unwrap();
    db.empty_trash().unwrap();
    assert!(db.entries().unwrap().is_empty());
    assert!(matches!(
        db.import(&golden()),
        Err(Error::DataFile(DataFileProblem::NotEmpty))
    ));
}

#[test]
fn files_that_are_not_ours_are_told_apart() {
    assert_eq!(problem("[1, 2, 3]"), DataFileProblem::NotOurs);
    assert_eq!(
        problem("{\"name\": \"something else\"}"),
        DataFileProblem::NotOurs
    );
    assert_eq!(
        problem(&GOLDEN.replace("works-read data", "other data")),
        DataFileProblem::NotOurs
    );
    assert_eq!(
        problem(&GOLDEN.replace("\"version\": 1", "\"version\": 0")),
        DataFileProblem::NotOurs
    );
    assert_eq!(
        problem(&GOLDEN.replace("\"version\": 1", "\"version\": 5")),
        DataFileProblem::Newer { found: 5 }
    );
    assert!(matches!(problem(""), DataFileProblem::Unreadable { .. }));
    assert!(matches!(
        problem("not json at all"),
        DataFileProblem::Unreadable { .. }
    ));
    assert!(matches!(
        problem("PK\u{3}\u{4}"),
        DataFileProblem::Unreadable { .. }
    ));
}

/// The golden file with one stretch of text replaced, which must be
/// there to replace. The file is first put on one line, so that a
/// stretch may run across several fields.
fn altered(from: &str, to: &str) -> String {
    let one_line = GOLDEN.lines().map(str::trim).collect::<Vec<_>>().join(" ");
    assert!(one_line.contains(from), "{from}");
    one_line.replacen(from, to, 1)
}

#[test]
fn a_value_the_app_would_not_accept_is_refused() {
    for (from, to) in [
        ("\"title\": \"The Salt Road\"", "\"title\": \"\""),
        (
            "\"title\": \"The Salt Road\"",
            "\"title\": \" The Salt Road\"",
        ),
        (
            "\"title\": \"The Salt Road\"",
            "\"title\": \"The Salt\\nRoad\"",
        ),
        (
            "\"title\": \"The Salt Road\"",
            "\"title\": \"The \\u202eSalt Road\"",
        ),
        ("\"title\": \"The Salt Road\"", "\"title\": 7"),
        ("\"title\": \"The Salt Road\"", "\"title\": null"),
        ("\"title\": \"The Salt Road\",", ""),
        ("\"work_type\": \"book\"", "\"work_type\": \"scroll\""),
        ("\"format\": \"ebook\"", "\"format\": \"EBOOK\""),
        ("\"role\": \"translator\"", "\"role\": \"ghostwriter\""),
        ("\"source\": \"model\"", "\"source\": \"rumour\""),
        ("\"status\": \"skipped\"", "\"status\": \"lost\""),
        (
            "\"isbn13\": \"9780306406157\"",
            "\"isbn13\": \"9780306406158\"",
        ),
        (
            "\"isbn13\": \"9780306406157\"",
            "\"isbn13\": \"978-0-306-40615-7\"",
        ),
        (
            "\"publication_date\": \"2016-05-05\"",
            "\"publication_date\": \"5 May 2016\"",
        ),
        (
            "\"publication_date\": \"2016-05-05\"",
            "\"publication_date\": \"2016-13\"",
        ),
        (
            "\"publication_date\": \"2016-05-05\"",
            "\"publication_date\": 2016",
        ),
        (
            "\"accessed_on\": \"2016-05-06\"",
            "\"accessed_on\": \"2016-05\"",
        ),
        (
            "\"original_publication\": \"1987, 1990-91\"",
            "\"original_publication\": \"987\"",
        ),
        (
            "\"original_publication\": \"1987, 1990-91\"",
            "\"original_publication\": \"c. 1987\"",
        ),
        (
            "\"original_publication\": \"1987, 1990-91\"",
            "\"original_publication\": 1987",
        ),
        (
            "\"original_publication\": \"1987, 1990-91\"",
            "\"original_publication\": \"1987-\"",
        ),
        ("\"page_count\": 212", "\"page_count\": -1"),
        ("\"page_count\": 212", "\"page_count\": 99999999999"),
        ("\"rating\": 4", "\"rating\": 6"),
        ("\"rating\": 4", "\"rating\": 0"),
        (
            "\"finished_on\": \"2026-12-30\"",
            "\"finished_on\": \"2026-02-30\"",
        ),
        (
            "\"finished_on\": \"2026-12-30\"",
            "\"finished_on\": \"30 December 2026\"",
        ),
        (
            "\"exported_at\": \"2026-12-30T14:05:09Z\"",
            "\"exported_at\": \"yesterday\"",
        ),
        (
            "\"deleted_at\": \"2026-11-11T11:11:11Z\"",
            "\"deleted_at\": \"2026-11-11\"",
        ),
        ("\"needs_review\": true", "\"needs_review\": \"yes\""),
        (
            "\"uuid\": \"30000000-0000-4000-8000-000000000002\"",
            "\"uuid\": \"3\"",
        ),
        (
            "\"uuid\": \"30000000-0000-4000-8000-000000000002\"",
            "\"uuid\": \"30000000-0000-4000-8000-00000000000A\"",
        ),
        ("\"italic_runs\": [", "\"italic_runs\": [[1, 2, 3], "),
        ("\"italic_runs\": [", "\"italic_runs\": [[-1, 2], "),
        ("\"version\": 1,", "\"version\": 1, \"surprise\": true,"),
        (
            "\"suffix\": \"Jr.\"",
            "\"suffix\": \"Jr.\", \"title\": \"Dr.\"",
        ),
        ("\"people\": [", "\"people\": {}, \"persons\": ["),
    ] {
        let text = altered(from, to);
        assert!(
            matches!(problem(&text), DataFileProblem::Unreadable { line, .. } if line > 0),
            "{from} -> {to}"
        );
    }
    // Text longer than the app stores.
    let long = "x".repeat(1001);
    let text = altered(
        "\"title\": \"The Salt Road\"",
        &format!("\"title\": \"{long}\""),
    );
    assert!(matches!(problem(&text), DataFileProblem::Unreadable { .. }));
}

#[test]
fn a_refusal_does_not_repeat_what_the_file_said() {
    let text = altered("\"rating\": 4", "\"rating\": \"my private remark\"");
    let message = DataFile::from_json(text.as_bytes())
        .unwrap_err()
        .to_string();
    assert!(!message.contains("private"), "{message}");
    assert!(message.contains("line "), "{message}");
}

#[test]
fn records_that_contradict_each_other_are_refused() {
    let refused = |from: &str, to: &str| match DataFile::from_json(altered(from, to).as_bytes()) {
        Err(Error::DataFile(DataFileProblem::Inconsistent(how))) => how,
        Err(Error::Invalid(invalid)) => invalid.field,
        other => panic!("{from} -> {to}: {other:?}"),
    };
    let person_1 = "10000000-0000-4000-8000-000000000001";
    let person_2 = "10000000-0000-4000-8000-000000000002";
    let work_1 = "30000000-0000-4000-8000-000000000001";
    let quoted = |s: &str| format!("\"{s}\"");

    // An identity used twice, in one list or across two.
    let how = refused(
        &format!("\"uuid\": \"{person_2}\""),
        &format!("\"uuid\": \"{person_1}\""),
    );
    assert!(how.contains("share one identity"));
    let how = refused(
        "\"uuid\": \"20000000-0000-4000-8000-000000000002\"",
        &format!("\"uuid\": \"{work_1}\""),
    );
    assert!(how.contains("share one identity"));
    // References that lead nowhere.
    let how = refused(
        &format!("\"person\": \"{person_2}\""),
        "\"person\": \"10000000-0000-4000-8000-000000000009\"",
    );
    assert!(how.contains("credits a person"));
    let how = refused(
        "\"categories\": [ \"20000000-0000-4000-8000-000000000001\" ]",
        "\"categories\": [\"20000000-0000-4000-8000-000000000009\"]",
    );
    assert!(how.contains("category that is not"));
    let how = refused(
        "\"work\": \"30000000-0000-4000-8000-000000000002\"",
        "\"work\": \"30000000-0000-4000-8000-000000000009\"",
    );
    assert!(how.contains("work that is not"));
    let how = refused(
        "\"reading\": \"40000000-0000-4000-8000-000000000002\"",
        "\"reading\": \"40000000-0000-4000-8000-000000000009\"",
    );
    assert!(how.contains("reading that is not"));
    // A reference to a record of the wrong kind leads nowhere either.
    let how = refused(
        "\"work\": \"30000000-0000-4000-8000-000000000002\"",
        &format!("\"work\": {}", quoted(person_1)),
    );
    assert!(how.contains("work that is not"));
    // The same thing said twice.
    let how = refused(
        &format!("{{ \"person\": \"{person_2}\", \"role\": \"translator\" }}"),
        &format!("{{\"person\": \"{person_1}\", \"role\": \"author\"}}"),
    );
    assert!(how.contains("twice in one role"));
    let how = refused(
        "\"categories\": [ \"20000000-0000-4000-8000-000000000001\" ]",
        "\"categories\": [\"20000000-0000-4000-8000-000000000001\", \"20000000-0000-4000-8000-000000000001\"]",
    );
    assert!(how.contains("filed twice"));
    let how = refused(
        "\"key\": \"genre\", \"value\": \"memoir\"",
        "\"key\": \"country\", \"value\": \"Hungary\"",
    );
    assert!(how.contains("one fact twice"));
    let how = refused("\"name\": \"Unused So Far\"", "\"name\": \"ESSAYS\"");
    assert!(how.contains("share one name"));
    let how = refused("\"position\": 1,", "\"position\": 0,");
    assert!(how.contains("share one place"));
    // A person with no name, with both kinds, or half of each.
    let how = refused(
        "\"family_name\": \"Varga\", \"given_names\": \"Ilse\"",
        "\"family_name\": null, \"given_names\": \"Ilse\"",
    );
    assert!(how.contains("neither a family name"));
    let how = refused(
        "\"literal_name\": \"Harbor Historical Society\"",
        "\"literal_name\": null",
    );
    assert!(how.contains("neither a family name"));
    let how = refused(
        "\"suffix\": \"Jr.\", \"literal_name\": null",
        "\"suffix\": \"Jr.\", \"literal_name\": \"Tom Hale Jr.\"",
    );
    assert!(how.contains("neither a family name"));
    // Values right in themselves and wrong together.
    assert_eq!(
        refused(
            "\"finished_on\": \"2026-12-30\"",
            "\"finished_on\": \"2025-12-30\""
        ),
        "date finished"
    );
    assert_eq!(
        refused(
            "\"italic_runs\": [ [ 13, 30 ] ]",
            "\"italic_runs\": [[13, 3000]]"
        ),
        "italic text"
    );
    assert!(refused("\"page_count\": 212", "\"page_count\": 0").contains("no pages"));
}

#[test]
fn a_file_cut_short_anywhere_is_refused_and_changes_nothing() {
    let db = Database::open_in_memory().unwrap();
    for end in (0..GOLDEN.len()).step_by(23) {
        // Cut at a byte, which may fall inside a character.
        let cut = &GOLDEN.as_bytes()[..end];
        assert!(DataFile::from_json(cut).is_err(), "cut at {end}");
    }
    assert_eq!(db.export(now()).unwrap().works.len(), 0);
}

#[test]
fn a_file_built_to_exhaust_the_app_is_refused() {
    // Nested far deeper than any data file.
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    assert!(DataFile::from_json(deep.as_bytes()).is_err());
    let deep = altered(
        "\"italic_runs\": []",
        &format!("\"italic_runs\": {}", "[".repeat(10_000)),
    );
    assert!(DataFile::from_json(deep.as_bytes()).is_err());
    // The same key many times over.
    let repeated = altered("\"people\": [", &"\"people\": [], ".repeat(1000));
    assert!(DataFile::from_json(repeated.as_bytes()).is_err());
    // A number too large for any field.
    let huge = altered(
        "\"page_count\": 212",
        &format!("\"page_count\": 1{}", "0".repeat(400)),
    );
    assert!(DataFile::from_json(huge.as_bytes()).is_err());
}

#[test]
fn a_refused_import_leaves_the_list_empty() {
    // Built in memory, so the checks on text never ran: the import
    // itself must refuse it, and before writing anything.
    let mut file = golden();
    file.readings[2].work = file.people[0].uuid;
    let db = Database::open_in_memory().unwrap();
    assert!(db.import(&file).is_err());
    for count in super::backup::ROW_COUNTS {
        let rows: i64 = db.conn.query_row(count, [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 0, "{count}");
    }
    db.import(&golden()).unwrap();
}

#[test]
fn the_file_on_disk_is_the_owners_alone_and_never_replaces_another() {
    let dir = temp_data("datafile-disk");
    let path = dir.path().join("list.json");
    let newest = DataFile::from_json(GOLDEN_V4.as_bytes()).unwrap();
    newest.write_to(&path).unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), GOLDEN_V4);
    assert_eq!(DataFile::read_from(&path).unwrap(), newest);
    assert!(matches!(golden().write_to(&path), Err(Error::File { .. })));
    assert!(matches!(
        DataFile::read_from(&dir.path().join("absent.json")),
        Err(Error::File { .. })
    ));
    std::fs::remove_dir_all(dir.path()).unwrap();
}

#[test]
fn an_enormous_file_is_refused_without_being_read_whole() {
    let dir = temp_data("datafile-huge");
    let path = dir.path().join("huge.json");
    // A file that claims a great size while holding nothing on disk.
    std::fs::File::create(&path)
        .unwrap()
        .set_len(MAX_BYTES * 4)
        .unwrap();
    assert!(matches!(
        DataFile::read_from(&path),
        Err(Error::DataFile(DataFileProblem::TooLarge))
    ));
    std::fs::remove_dir_all(dir.path()).unwrap();
}
