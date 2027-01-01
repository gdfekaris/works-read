use super::tests::now;
use crate::model::tests::{author, line, person};
use crate::{
    Attribute, AttributeSource, Contributor, Database, Date, Error, Format, LegacyDetails,
    LegacyStatus, PersonName, Prose, Rating, ReadingDetails, Role, Timestamp, Verbatim, Why,
    WorkDetails, WorkType, Year,
};

pub(crate) fn year(n: i64) -> Year {
    Year::new(n).unwrap()
}

pub(crate) fn day(text: &str) -> Date {
    text.parse().unwrap()
}

fn later(seconds: i64) -> Timestamp {
    Timestamp::from_unix(1_798_639_509 + seconds).unwrap()
}

/// A made-up work with every field filled in.
pub(crate) fn full_work() -> WorkDetails {
    WorkDetails {
        work_type: WorkType::Essay,
        title: line("Winter Arithmetic"),
        subtitle: Some(line("Notes Toward a Cold Season")),
        container_title: Some(line("The Northlight Reader")),
        container_number: Some(line("12.3")),
        location: Some(line("45-67")),
        publication_date: Some("2016-05-05".parse().unwrap()),
        accessed_on: Some(day("2016-05-06")),
        publisher: Some(line("Northlight Books, Inc.")),
        publisher_short: Some(line("Northlight")),
        publication_city: Some(line("Boston")),
        original_publication: Some("1987, 1990-91".parse().unwrap()),
        edition_statement: Some(line("2nd ed.")),
        volume: Some(line("2")),
        series: Some(line("Northern Voices")),
        format: Format::Ebook,
        medium: Some(line("Kindle file")),
        isbn13: Some("9780306406157".parse().unwrap()),
        language: Some(line("Hungarian")),
        page_count: Some(212),
        description: Some(Prose::new("Essays on a northern winter.").unwrap()),
        notes: Some(Prose::new("Borrowed.\nReturn by spring.").unwrap()),
        citation_override: Some(line(
            "Varga, Ilse. *Winter Arithmetic*. Boston: Northlight, 2016.",
        )),
        needs_review: true,
        contributors: vec![
            author("Varga", "Ilse"),
            Contributor {
                name: PersonName::Personal {
                    family: line("Hale"),
                    given: Some(line("Tom")),
                    suffix: Some(line("Jr.")),
                },
                role: Role::Translator,
            },
            Contributor {
                name: PersonName::Literal(line("Harbor Historical Society")),
                role: Role::Editor,
            },
        ],
        categories: vec![line("Essays"), line("Winter")],
        attributes: vec![
            Attribute {
                key: line("country"),
                value: line("Hungary"),
                source: AttributeSource::Catalog,
                confirmed: true,
            },
            Attribute {
                key: line("genre"),
                value: line("memoir"),
                source: AttributeSource::Model,
                confirmed: false,
            },
        ],
    }
}

pub(crate) fn full_reading() -> ReadingDetails {
    ReadingDetails {
        year_read: year(2026),
        finished_on: Some(day("2026-12-30")),
        position_in_year: Some(4),
        rating: Some(Rating::new(4).unwrap()),
        notes: Some(Prose::new("Slow start; worth it.").unwrap()),
    }
}

fn book(title: &str, family: &str, given: &str) -> WorkDetails {
    let mut work = WorkDetails::new(line(title));
    work.contributors = vec![author(family, given)];
    work
}

fn titles(db: &Database) -> Vec<String> {
    db.entries()
        .unwrap()
        .iter()
        .map(|e| e.work.details.title.to_string())
        .collect()
}

fn count(db: &Database, sql: &str) -> i64 {
    db.conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn every_field_comes_back_as_it_went_in() {
    let db = Database::open_in_memory().unwrap();
    let (work_id, reading_id) = db.add_entry(&full_work(), &full_reading(), now()).unwrap();
    let work = db.work(work_id).unwrap();
    assert_eq!(work.details, full_work());
    assert_eq!(
        (work.created_at, work.updated_at, work.deleted_at),
        (now(), now(), None)
    );
    let reading = db.reading(reading_id).unwrap();
    assert_eq!(reading.details, full_reading());
    assert_eq!(reading.work, work_id);
    assert_ne!(reading.uid.to_string(), work.uid.to_string());
    db.check().unwrap();
}

#[test]
fn a_bare_title_is_enough() {
    let db = Database::open_in_memory().unwrap();
    let bare = WorkDetails::new(line("Untitled Pamphlet"));
    let (work_id, _) = db
        .add_entry(&bare, &ReadingDetails::in_year(year(2014)), now())
        .unwrap();
    assert_eq!(db.work(work_id).unwrap().details, bare);
    assert!(db.people().unwrap().is_empty());
}

#[test]
fn works_by_one_author_share_one_person() {
    let db = Database::open_in_memory().unwrap();
    let read = ReadingDetails::in_year(year(2020));
    db.add_entry(&book("The Salt Road", "Okafor", "Ada"), &read, now())
        .unwrap();
    db.add_entry(&book("Maps of Small Places", "Okafor", "Ada"), &read, now())
        .unwrap();
    db.add_entry(&book("Low Tide", "Reyes", "Ben"), &read, now())
        .unwrap();
    db.add_entry(&book("Annual Report", "Abbot", "Cy"), &read, now())
        .unwrap();
    let names: Vec<String> = db
        .people()
        .unwrap()
        .iter()
        .map(|p| p.name.sort_key())
        .collect();
    assert_eq!(names, ["abbot cy", "okafor ada", "reyes ben"]);
}

#[test]
fn updating_a_work_replaces_its_lists_and_drops_people_no_longer_credited() {
    let db = Database::open_in_memory().unwrap();
    let (id, _) = db.add_entry(&full_work(), &full_reading(), now()).unwrap();
    let mut changed = full_work();
    changed.title = line("Winter Arithmetic, Revised");
    changed.subtitle = None;
    changed.contributors = vec![author("Varga", "Ilse"), author("Lund", "Cy")];
    changed.categories = vec![line("Essays")];
    changed.attributes.clear();
    db.update_work(id, &changed, later(60)).unwrap();
    let work = db.work(id).unwrap();
    assert_eq!(work.details, changed);
    assert_eq!((work.created_at, work.updated_at), (now(), later(60)));
    let names: Vec<String> = db
        .people()
        .unwrap()
        .iter()
        .map(|p| p.name.sort_key())
        .collect();
    assert_eq!(names, ["lund cy", "varga ilse"]);
    // A category outlives the works filed under it; it is the owner's list.
    assert_eq!(db.categories().unwrap().len(), 2);
    db.check().unwrap();
}

#[test]
fn the_list_runs_newest_year_first_and_in_order_finished_within_a_year() {
    let db = Database::open_in_memory().unwrap();
    let dated = |d: &str| ReadingDetails::finished(day(d));
    let placed = |y: i64, position: u32| ReadingDetails {
        position_in_year: Some(position),
        ..ReadingDetails::in_year(year(y))
    };
    let w = |title: &str| WorkDetails::new(line(title));
    db.add_entry(&w("2026 December"), &dated("2026-12-01"), now())
        .unwrap();
    db.add_entry(&w("2025 Second"), &placed(2025, 1), now())
        .unwrap();
    db.add_entry(&w("2026 March"), &dated("2026-03-15"), now())
        .unwrap();
    db.add_entry(&w("2026 From the Old List B"), &placed(2026, 1), now())
        .unwrap();
    db.add_entry(&w("2025 First"), &placed(2025, 0), now())
        .unwrap();
    db.add_entry(&w("2026 From the Old List A"), &placed(2026, 0), now())
        .unwrap();
    db.add_entry(
        &w("2026 No Date or Place"),
        &ReadingDetails::in_year(year(2026)),
        now(),
    )
    .unwrap();
    db.add_entry(&w("2027 January"), &dated("2027-01-02"), now())
        .unwrap();
    assert_eq!(
        titles(&db),
        [
            "2027 January",
            "2026 From the Old List A",
            "2026 From the Old List B",
            "2026 No Date or Place",
            "2026 March",
            "2026 December",
            "2025 First",
            "2025 Second",
        ]
    );
}

#[test]
fn a_work_read_twice_is_two_entries_of_one_work() {
    let db = Database::open_in_memory().unwrap();
    let (work, first) = db
        .add_entry(
            &book("The Salt Road", "Okafor", "Ada"),
            &ReadingDetails::in_year(year(2015)),
            now(),
        )
        .unwrap();
    let second = db
        .add_reading(work, &ReadingDetails::finished(day("2026-06-01")), later(5))
        .unwrap();
    assert_ne!(first, second);
    let entries = db.entries().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].work, entries[1].work);
    assert_eq!(entries[0].reading.details.year_read, year(2026));
    assert_eq!(count(&db, "SELECT count(*) FROM work"), 1);
}

#[test]
fn a_reading_is_edited_in_place() {
    let db = Database::open_in_memory().unwrap();
    let (_, id) = db
        .add_entry(
            &book("Low Tide", "Reyes", "Ben"),
            &ReadingDetails::in_year(year(2019)),
            now(),
        )
        .unwrap();
    db.update_reading(id, &full_reading(), later(9)).unwrap();
    let reading = db.reading(id).unwrap();
    assert_eq!(reading.details, full_reading());
    assert_eq!((reading.created_at, reading.updated_at), (now(), later(9)));
}

#[test]
fn a_refused_entry_leaves_nothing_behind() {
    let db = Database::open_in_memory().unwrap();
    // A date outside the year read.
    let mut reading = ReadingDetails::finished(day("2026-12-30"));
    reading.year_read = year(2025);
    let refused = db.add_entry(&full_work(), &reading, now());
    assert!(matches!(refused, Err(Error::Invalid(r)) if r.why == Why::OutsideYearRead));
    // The same author credited twice.
    let mut work = book("Low Tide", "Reyes", "Ben");
    work.contributors.push(author("Reyes", "Ben"));
    let refused = db.add_entry(&work, &ReadingDetails::in_year(year(2020)), now());
    assert!(matches!(refused, Err(Error::Invalid(r)) if r.why == Why::Repeated));
    for table in super::backup::ROW_COUNTS {
        assert_eq!(count(&db, table), 0, "{table}");
    }
}

#[test]
fn what_is_not_there_is_reported_as_such() {
    let db = Database::open_in_memory().unwrap();
    let (work, reading) = db
        .add_entry(
            &book("Low Tide", "Reyes", "Ben"),
            &ReadingDetails::in_year(year(2020)),
            now(),
        )
        .unwrap();
    db.trash_work(work, now()).unwrap();
    db.empty_trash().unwrap();
    let details = ReadingDetails::in_year(year(2021));
    assert!(matches!(db.work(work), Err(Error::NotFound("work"))));
    assert!(matches!(
        db.reading(reading),
        Err(Error::NotFound("reading"))
    ));
    assert!(matches!(
        db.add_reading(work, &details, now()),
        Err(Error::NotFound("work"))
    ));
    assert!(matches!(
        db.update_work(work, &full_work(), now()),
        Err(Error::NotFound("work"))
    ));
    assert!(matches!(
        db.update_reading(reading, &details, now()),
        Err(Error::NotFound("reading"))
    ));
    assert!(matches!(
        db.trash_reading(reading, now()),
        Err(Error::NotFound("reading"))
    ));
    assert!(matches!(
        db.restore_reading(reading),
        Err(Error::NotFound("reading"))
    ));
    // The refused update made no people or categories.
    assert!(db.people().unwrap().is_empty());
    assert!(db.categories().unwrap().is_empty());
}

#[test]
fn a_deleted_reading_leaves_the_list_and_comes_back() {
    let db = Database::open_in_memory().unwrap();
    let read = ReadingDetails::in_year(year(2020));
    let (_, kept) = db
        .add_entry(&book("Low Tide", "Reyes", "Ben"), &read, now())
        .unwrap();
    let (_, gone) = db
        .add_entry(&book("The Salt Road", "Okafor", "Ada"), &read, now())
        .unwrap();
    db.trash_reading(gone, later(30)).unwrap();
    assert_eq!(titles(&db), ["Low Tide"]);
    let trash = db.trash().unwrap();
    assert_eq!(trash.len(), 1);
    assert_eq!(trash[0].reading.deleted_at, Some(later(30)));
    // Still stored, with its author.
    assert_eq!(db.people().unwrap().len(), 2);

    db.restore_reading(gone).unwrap();
    // Added in the same second with no date or place, the two may come
    // in either order.
    let mut back = titles(&db);
    back.sort();
    assert_eq!(back, ["Low Tide", "The Salt Road"]);
    assert!(db.trash().unwrap().is_empty());
    assert_eq!(db.reading(kept).unwrap().deleted_at, None);
}

#[test]
fn a_deleted_work_takes_its_readings_and_refuses_new_ones() {
    let db = Database::open_in_memory().unwrap();
    let (work, first) = db
        .add_entry(
            &book("The Salt Road", "Okafor", "Ada"),
            &ReadingDetails::in_year(year(2015)),
            now(),
        )
        .unwrap();
    db.add_reading(work, &ReadingDetails::in_year(year(2020)), now())
        .unwrap();
    db.trash_work(work, later(1)).unwrap();
    assert!(titles(&db).is_empty());
    assert_eq!(db.trash().unwrap().len(), 2);
    let again = db.add_reading(work, &ReadingDetails::in_year(year(2026)), now());
    assert!(matches!(again, Err(Error::InTrash)));
    // A work in the trash is not offered as a duplicate.
    assert!(
        db.possible_duplicates(&book("The Salt Road", "Okafor", "Ada"))
            .unwrap()
            .is_empty()
    );

    // Asking for one reading back brings its work, and so the other.
    db.restore_reading(first).unwrap();
    assert_eq!(titles(&db).len(), 2);
    db.trash_work(work, later(2)).unwrap();
    db.restore_work(work).unwrap();
    assert_eq!(titles(&db).len(), 2);
}

#[test]
fn emptying_the_trash_deletes_for_good_and_keeps_the_rest() {
    let db = Database::open_in_memory().unwrap();
    let read = ReadingDetails::in_year(year(2020));
    let (reread, first) = db
        .add_entry(&book("The Salt Road", "Okafor", "Ada"), &read, now())
        .unwrap();
    db.add_reading(reread, &ReadingDetails::in_year(year(2024)), now())
        .unwrap();
    let (_, only) = db
        .add_entry(&book("Low Tide", "Reyes", "Ben"), &read, now())
        .unwrap();
    let (whole, _) = db.add_entry(&full_work(), &full_reading(), now()).unwrap();
    db.add_entry(&book("Kept", "Abbot", "Cy"), &read, now())
        .unwrap();
    let original = LegacyDetails {
        source_file: line("list.odt"),
        source_hash: line("abc123"),
        position: 0,
        year_read: Some(year(2020)),
        original_text: Verbatim::new("Reyes, Ben. Low Tide. Print.").unwrap(),
        italic_runs: vec![(12, 20)],
        status: LegacyStatus::Parsed,
        skip_reason: None,
        reading: Some(only),
    };
    db.add_legacy_entry(&original).unwrap();

    db.trash_reading(first, now()).unwrap();
    db.trash_reading(only, now()).unwrap();
    db.trash_work(whole, now()).unwrap();
    assert_eq!(db.empty_trash().unwrap(), 3);

    assert_eq!(titles(&db), ["The Salt Road", "Kept"]);
    assert!(db.trash().unwrap().is_empty());
    // The work read twice keeps its other reading; the two whose only
    // readings went are gone, with the people only they credited.
    assert_eq!(count(&db, "SELECT count(*) FROM work"), 2);
    assert_eq!(count(&db, "SELECT count(*) FROM reading"), 2);
    let names: Vec<String> = db
        .people()
        .unwrap()
        .iter()
        .map(|p| p.name.sort_key())
        .collect();
    assert_eq!(names, ["abbot cy", "okafor ada"]);
    assert_eq!(count(&db, "SELECT count(*) FROM work_attribute"), 0);
    assert_eq!(count(&db, "SELECT count(*) FROM work_category"), 0);
    // The old document's wording outlives the reading made from it.
    let legacy = db.legacy_entries().unwrap();
    assert_eq!(legacy.len(), 1);
    assert_eq!(
        legacy[0].details,
        LegacyDetails {
            reading: None,
            ..original
        }
    );
    assert_eq!(db.empty_trash().unwrap(), 0);
    db.check().unwrap();
}

#[test]
fn a_work_already_on_the_list_is_noticed() {
    let db = Database::open_in_memory().unwrap();
    let read = ReadingDetails::in_year(year(2020));
    let mut salt = book("The Salt Road", "Okafor", "Ada");
    salt.isbn13 = Some("9780306406157".parse().unwrap());
    let (salt_id, _) = db.add_entry(&salt, &read, now()).unwrap();
    db.add_entry(&book("Low Tide", "Reyes", "Ben"), &read, now())
        .unwrap();
    let found = |work: &WorkDetails| -> Vec<_> {
        db.possible_duplicates(work)
            .unwrap()
            .iter()
            .map(|w| w.id)
            .collect()
    };
    // The same ISBN under another title.
    let mut reissue = book("Salt Road", "Okafor", "A.");
    reissue.isbn13 = salt.isbn13.clone();
    assert_eq!(found(&reissue), [salt_id]);
    // The same title and first author, whatever the capitals.
    assert_eq!(found(&book("the salt road", "Okafor", "Ada")), [salt_id]);
    // The same title by someone else, and a new title, are not.
    assert!(found(&book("The Salt Road", "Lund", "Cy")).is_empty());
    assert!(found(&book("High Tide", "Reyes", "Ben")).is_empty());
}

#[test]
fn a_persons_name_is_corrected_everywhere_at_once() {
    let db = Database::open_in_memory().unwrap();
    let read = ReadingDetails::in_year(year(2020));
    let (a, _) = db
        .add_entry(&book("The Salt Road", "Okafor", "Ada"), &read, now())
        .unwrap();
    let (b, _) = db
        .add_entry(&book("Maps of Small Places", "Okafor", "Ada"), &read, now())
        .unwrap();
    let ada = db.people().unwrap().remove(0);
    let merged = db
        .rename_person(ada.id, &person("Okafor", "Ada N."))
        .unwrap();
    assert!(!merged);
    for id in [a, b] {
        assert_eq!(
            db.work(id).unwrap().details.first_author(),
            Some(&person("Okafor", "Ada N."))
        );
    }
    let renamed = db.people().unwrap().remove(0);
    assert_eq!(renamed.uid, ada.uid);
    assert_eq!(renamed.name.sort_key(), "okafor ada n.");
}

#[test]
fn categories_are_shared_renamed_and_removed() {
    let db = Database::open_in_memory().unwrap();
    let read = ReadingDetails::in_year(year(2020));
    let mut first = book("The Salt Road", "Okafor", "Ada");
    first.categories = vec![line("History"), line("Travel")];
    let mut second = book("Low Tide", "Reyes", "Ben");
    // Other capitals: the same category, in the spelling it already has.
    second.categories = vec![line("history")];
    let (a, _) = db.add_entry(&first, &read, now()).unwrap();
    let (b, _) = db.add_entry(&second, &read, now()).unwrap();
    let categories = db.categories().unwrap();
    let names: Vec<&str> = categories.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["History", "Travel"]);
    assert_eq!(db.work(b).unwrap().details.categories, [line("History")]);

    let (history, travel) = (categories[0].id, categories[1].id);
    assert!(matches!(
        db.rename_category(travel, &line("HISTORY")),
        Err(Error::NameTaken)
    ));
    db.rename_category(history, &line("history")).unwrap();
    db.rename_category(history, &line("The Past")).unwrap();
    assert_eq!(
        db.work(a).unwrap().details.categories,
        [line("The Past"), line("Travel")]
    );
    assert_eq!(db.work(b).unwrap().details.categories, [line("The Past")]);

    db.remove_category(travel).unwrap();
    assert_eq!(db.work(a).unwrap().details.categories, [line("The Past")]);
    assert!(matches!(
        db.remove_category(travel),
        Err(Error::NotFound("category"))
    ));
    assert!(matches!(
        db.rename_category(travel, &line("X")),
        Err(Error::NotFound("category"))
    ));
}

#[test]
fn an_old_entry_is_kept_exactly_as_found() {
    let db = Database::open_in_memory().unwrap();
    let odd =
        "  ---. \tWinter “Arithmetic”.\u{a0}Trans. Tom Hale.  Boston:Northlight,2016. Print. ";
    let entry = LegacyDetails {
        source_file: line("list.odt"),
        source_hash: line("abc123"),
        position: 7,
        year_read: None,
        original_text: Verbatim::new(odd).unwrap(),
        italic_runs: vec![(8, 28)],
        status: LegacyStatus::Skipped,
        skip_reason: Some(line("not an entry")),
        reading: None,
    };
    db.add_legacy_entry(&entry).unwrap();
    let stored = db.legacy_entries().unwrap();
    assert_eq!(stored[0].details, entry);
    assert_eq!(stored[0].details.original_text.as_str(), odd);
    // The same place in the same document cannot be imported twice.
    assert!(db.add_legacy_entry(&entry).is_err());
    let mut bad = entry.clone();
    bad.position = 8;
    bad.italic_runs = vec![(8, 900)];
    assert!(matches!(db.add_legacy_entry(&bad), Err(Error::Invalid(_))));
}

#[test]
fn a_value_the_app_never_wrote_is_reported_not_trusted() {
    let db = Database::open_in_memory().unwrap();
    let (work, _) = db
        .add_entry(
            &book("Low Tide", "Reyes", "Ben"),
            &ReadingDetails::in_year(year(2020)),
            now(),
        )
        .unwrap();
    db.conn
        .execute("UPDATE work SET title = 'Low' || char(10) || 'Tide'", [])
        .unwrap();
    assert!(matches!(
        db.work(work),
        Err(Error::BadStoredValue { column: "title" })
    ));
    assert!(matches!(
        db.entries(),
        Err(Error::BadStoredValue { column: "title" })
    ));
}

#[test]
fn renaming_a_person_to_anothers_name_makes_them_one() {
    let db = Database::open_in_memory().unwrap();
    let read = ReadingDetails::in_year(year(2020));
    // The same translator, read once family name first and once not.
    let mut first = book("Alpha", "Varga", "Ilse");
    first.contributors.push(Contributor {
        name: person("Le Guin", "Una K."),
        role: Role::Translator,
    });
    let mut second = book("Bravo", "Le Guin", "Una K.");
    second.contributors.push(Contributor {
        name: person("Guin", "Una K. Le"),
        role: Role::Translator,
    });
    // On this one both spellings stand in the same role.
    let mut third = book("Charlie", "Guin", "Una K. Le");
    third.contributors.push(author("Le Guin", "Una K."));
    let (a, _) = db.add_entry(&first, &read, now()).unwrap();
    let (b, _) = db.add_entry(&second, &read, now()).unwrap();
    let (c, _) = db.add_entry(&third, &read, now()).unwrap();
    assert_eq!(db.people().unwrap().len(), 3);
    let wrong = db
        .people()
        .unwrap()
        .into_iter()
        .find(|p| p.name == person("Guin", "Una K. Le"))
        .unwrap();
    let counts = db.credits().unwrap();
    assert_eq!(counts[&wrong.id], 2);

    assert!(
        db.rename_person(wrong.id, &person("Le Guin", "Una K."))
            .unwrap()
    );
    let names: Vec<String> = db
        .people()
        .unwrap()
        .iter()
        .map(|p| p.name.sort_key())
        .collect();
    assert_eq!(names, ["le guin una k.", "varga ilse"]);
    let right = person("Le Guin", "Una K.");
    assert_eq!(db.work(a).unwrap().details.contributors[1].name, right);
    let both = db.work(b).unwrap().details.contributors;
    assert_eq!(
        (both[0].name.clone(), both[1].name.clone()),
        (right.clone(), right.clone())
    );
    // Credited once, not twice, where both spellings were authors.
    let once = db.work(c).unwrap().details.contributors;
    assert_eq!(once.len(), 1);
    assert_eq!(once[0].name, right);
    let counts = db.credits().unwrap();
    assert_eq!(counts.values().copied().max(), Some(3));
    db.check().unwrap();
    assert!(matches!(
        db.rename_person(wrong.id, &right),
        Err(Error::NotFound("person"))
    ));
}

#[test]
fn a_publishers_short_form_is_set_once_for_all_its_works() {
    let db = Database::open_in_memory().unwrap();
    let read = ReadingDetails::in_year(year(2020));
    let with = |title: &str, publisher: &str| {
        let mut work = book(title, "Okafor", "Ada");
        work.publisher = Some(line(publisher));
        work
    };
    db.add_entry(&with("Alpha", "Harbor House"), &read, now())
        .unwrap();
    db.add_entry(&with("Bravo", "Harbor House"), &read, now())
        .unwrap();
    let (other, _) = db
        .add_entry(&with("Charlie", "Northlight Books"), &read, now())
        .unwrap();
    db.add_entry(&book("Delta", "Okafor", "Ada"), &read, now())
        .unwrap();
    assert_eq!(
        db.publishers().unwrap(),
        [
            (line("Harbor House"), None, 2),
            (line("Northlight Books"), None, 1)
        ]
    );
    assert_eq!(
        db.set_publisher_short(&line("Harbor House"), Some(&line("Harbor")), now())
            .unwrap(),
        2
    );
    assert_eq!(
        db.publishers().unwrap()[0],
        (line("Harbor House"), Some(line("Harbor")), 2)
    );
    assert_eq!(db.work(other).unwrap().details.publisher_short, None);
    // Cleared again, and a name no work has changes nothing.
    assert_eq!(
        db.set_publisher_short(&line("Harbor House"), None, now())
            .unwrap(),
        2
    );
    assert_eq!(
        db.set_publisher_short(&line("No Such House"), Some(&line("X")), now())
            .unwrap(),
        0
    );
    assert_eq!(db.publishers().unwrap()[0].1, None);
}
