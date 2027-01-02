use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

fn args(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<OsString> + 'a {
    move |name| {
        pairs
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| OsString::from(v))
    }
}

/// A folder of the test's own.
fn temp_dir(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "works-cli-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Noon on the `n`th day of 2026, counting from 0.
fn day(n: i64) -> Timestamp {
    Timestamp::from_unix(1_767_268_800 + n * 86_400).unwrap()
}

/// Runs one command line against the data folder `data`.
fn cli(data: &Path, when: Timestamp, words: &[&str]) -> Result<String, String> {
    let request = parse(args(words))?;
    run(request.command, data, Limits::NONE, when)
}

#[test]
fn reads_a_command_and_a_folder_in_either_order() {
    let expected = Request {
        data_dir: Some(PathBuf::from("/d")),
        command: Command::Where,
    };
    assert_eq!(parse(args(&["--data-dir", "/d", "where"])), Ok(expected));
    assert!(parse(args(&["where", "--data-dir", "/d"])).is_ok());
    assert_eq!(
        parse(args(&["export", "out.json"])).unwrap().command,
        Command::Export(PathBuf::from("out.json"))
    );
}

#[test]
fn refuses_what_it_does_not_understand() {
    for words in [
        &[][..],
        &["--data-dir"],
        &["delete-everything"],
        &["version", "where"],
        &["export"],
        &["import"],
        &["list", "extra"],
        &["list", "--title", "T"],
        &["list", "--new"],
        &["backup", "--markdown"],
        &["add", "--title", "T", "--year-read", "2026", "--markdown"],
        &[
            "add",
            "--title",
            "T",
            "--year-read",
            "2026",
            "--type",
            "scroll",
        ],
        &[
            "add",
            "--title",
            "T",
            "--year-read",
            "2026",
            "--date",
            "May 2016",
        ],
        &[
            "add",
            "--title",
            "T",
            "--year-read",
            "2026",
            "--accessed",
            "2016-05",
        ],
        &["add", "--title"],
        &["add", "--title", "T"],
        &["add", "--finished", "2026-12-30"],
        &[
            "add",
            "--title",
            "T",
            "--year-read",
            "2026",
            "--colour",
            "red",
        ],
        &[
            "add",
            "--title",
            "T",
            "--year-read",
            "2026",
            "--reread",
            "--new",
        ],
    ] {
        assert!(parse(args(words)).is_err(), "{words:?}");
    }
}

#[test]
fn a_mistyped_value_is_named_with_its_option() {
    let refused = |words: &[&str]| parse(args(words)).unwrap_err();
    let base = ["add", "--title", "T", "--year-read", "2026"];
    let with = |extra: &[&str]| refused(&[&base[..], extra].concat());
    assert!(
        with(&["--isbn", "9780306406158"]).starts_with("--isbn: The ISBN has a wrong check digit")
    );
    assert!(with(&["--rating", "6"]).starts_with("--rating: The rating must be from 1 to 5"));
    assert!(with(&["--rating", "five"]).starts_with("--rating: not a number"));
    assert!(with(&["--format", "scroll"]).starts_with("--format:"));
    assert!(with(&["--year", "0"]).starts_with("--year:"));
    assert!(with(&["--author", "Okafor,"]).starts_with("--author: The given name is empty"));
    assert!(with(&["--author", "A, B", "--author", "A, B"]).contains("names the same thing twice"));
    assert!(with(&["--finished", "2025-12-30"]).contains("not in the year the work was read"));
    assert!(
        with(&["--finished", "30/12/2026"])
            .starts_with("--finished: The date finished must be written as")
    );
    assert!(
        refused(&["add", "--title", " ", "--year-read", "2026"])
            .starts_with("--title: The title is empty")
    );
}

#[test]
fn an_added_book_is_read_as_typed() {
    let request = parse(args(&[
        "add",
        "--title",
        "The Salt Road",
        "--subtitle",
        "A Novel",
        "--author",
        "Okafor, Ada",
        "--author",
        "Harbor Historical Society",
        "--publisher",
        "Harbor",
        "--city",
        "Boston",
        "--year",
        "2019",
        "--isbn",
        "0-306-40615-2",
        "--format",
        "ebook",
        "--rating",
        "4",
        "--notes",
        "Good.",
        "--finished",
        "2026-12-30",
    ]))
    .unwrap();
    let Command::Add(new) = request.command else {
        panic!("not an add");
    };
    assert_eq!(new.work.title.as_str(), "The Salt Road");
    assert_eq!(new.work.isbn13.as_ref().unwrap().as_str(), "9780306406157");
    assert_eq!(new.work.format, Format::Ebook);
    assert_eq!(new.work.contributors.len(), 2);
    assert!(
        matches!(&new.work.contributors[0].name, PersonName::Personal { family, given: Some(given), .. }
        if family.as_str() == "Okafor" && given.as_str() == "Ada")
    );
    assert!(matches!(
        &new.work.contributors[1].name,
        PersonName::Literal(_)
    ));
    assert_eq!(new.reading.year_read.get(), 2026);
    assert_eq!(new.reading.rating.unwrap().get(), 4);
    assert_eq!(new.if_listed, IfListed::Ask);
}

#[test]
fn the_author_of_the_book_a_piece_is_in_can_be_given() {
    let request = parse(args(&[
        "add",
        "--type",
        "essay",
        "--title",
        "On Fog",
        "--author",
        "Okafor, Ada",
        "--book-author",
        "Reyes, Ben",
        "--description",
        "An essay on a harbor town in fog.",
        "--year-read",
        "2026",
    ]))
    .unwrap();
    let Command::Add(new) = request.command else {
        panic!("not an add");
    };
    let roles: Vec<Role> = new.work.contributors.iter().map(|c| c.role).collect();
    assert_eq!(roles, [Role::Author, Role::BookAuthor]);
    assert_eq!(
        new.work.description.unwrap().as_str(),
        "An essay on a harbor town in fog."
    );
}

#[test]
fn the_folder_comes_from_the_first_choice_that_is_set() {
    let all = [
        ("WORKS_READ_DATA_DIR", "/env"),
        ("XDG_DATA_HOME", "/xdg"),
        ("HOME", "/home/reader"),
    ];
    let dir = |chosen: Option<&str>, from: usize| {
        data_dir(chosen.map(PathBuf::from), env(&all[from..])).unwrap()
    };
    assert_eq!(dir(Some("/flag"), 0), PathBuf::from("/flag"));
    assert_eq!(dir(None, 0), PathBuf::from("/env"));
    assert_eq!(dir(None, 1), PathBuf::from("/xdg/works-read"));
    assert_eq!(
        dir(None, 2),
        PathBuf::from("/home/reader/.local/share/works-read")
    );
}

#[test]
fn empty_and_relative_settings_are_passed_over() {
    let vars = [
        ("WORKS_READ_DATA_DIR", ""),
        ("XDG_DATA_HOME", "relative"),
        ("HOME", "/h"),
    ];
    assert_eq!(
        data_dir(None, env(&vars)).unwrap(),
        PathBuf::from("/h/.local/share/works-read")
    );
    assert!(data_dir(None, env(&[])).is_err());
}

#[test]
fn a_book_is_added_and_listed_as_a_citation() {
    let data = temp_dir("add-list");
    assert_eq!(
        cli(&data, day(0), &["list"]).unwrap(),
        "The reading list is empty."
    );
    let said = cli(&data, day(0), &["init"]).unwrap();
    assert!(said.ends_with("works-read.sqlite."), "{said}");

    let said = cli(
        &data,
        day(0),
        &[
            "add",
            "--title",
            "The Salt Road",
            "--author",
            "Okafor, Ada",
            "--author",
            "Reyes, Ben",
            "--city",
            "Boston",
            "--publisher",
            "Harbor Books, Inc.",
            "--year",
            "2019",
            "--finished",
            "2026-03-01",
        ],
    )
    .unwrap();
    assert_eq!(said, "Added \"The Salt Road\", read in 2026.");
    cli(
        &data,
        day(0),
        &[
            "add",
            "--title",
            "Annual Report",
            "--subtitle",
            "2014",
            "--author",
            "Harbor Historical Society",
            "--year-read",
            "2015",
        ],
    )
    .unwrap();
    cli(
        &data,
        day(0),
        &["add", "--title", "Low Tide", "--year-read", "2026"],
    )
    .unwrap();

    assert_eq!(
        cli(&data, day(0), &["list"]).unwrap(),
        "2026 (2)\n  Low Tide. N.p.: n.p., n.d. Print.\n  \
         Okafor, Ada, and Ben Reyes. The Salt Road. Boston: Harbor, 2019. Print.\n\
         2015 (1)\n  Harbor Historical Society. Annual Report: 2014. N.p.: n.p., n.d. Print."
    );
    let marked = cli(&data, day(0), &["list", "--markdown"]).unwrap();
    assert!(
        marked.contains("Okafor, Ada, and Ben Reyes. *The Salt Road*. Boston:"),
        "{marked}"
    );
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn every_part_of_a_citation_can_be_typed() {
    let data = temp_dir("add-all");
    let add = |words: &[&str]| {
        let all = [&["add", "--year-read", "2026"][..], words].concat();
        cli(&data, day(0), &all).unwrap();
    };
    add(&[
        "--title",
        "Winter Arithmetic",
        "--author",
        "Varga, Ilse",
        "--translator",
        "Hale, Tom",
        "--editor",
        "Lund, Cy",
        "--first-published",
        "1987",
        "--edition",
        "2nd",
        "--volume",
        "2",
        "--city",
        "Boston",
        "--publisher",
        "Northlight Books",
        "--short-publisher",
        "Northlight",
        "--year",
        "2016",
        "--series",
        "Northern Voices 4",
        "--format",
        "ebook",
        "--medium",
        "Kindle file",
    ]);
    add(&[
        "--type",
        "essay",
        "--title",
        "On Fog",
        "--author",
        "Okafor, Ada",
        "--in",
        "Voices of the Coast",
        "--editor",
        "Lund, Cy",
        "--city",
        "Boston",
        "--short-publisher",
        "Harbor",
        "--year",
        "2019",
        "--pages",
        "45-67",
    ]);
    add(&[
        "--type",
        "article",
        "--title",
        "The Last Keeper",
        "--author",
        "Okafor, Ada",
        "--in",
        "Harbor Monthly",
        "--date",
        "2014-09",
        "--pages",
        "20-24",
        "--accessed",
        "2015-05-06",
    ]);
    add(&[
        "--type",
        "film",
        "--title",
        "Low Tide",
        "--director",
        "Reyes, Ben",
        "--performer",
        "Okafor, Ada",
        "--short-publisher",
        "Harbor Pictures",
        "--year",
        "2010",
        "--medium",
        "DVD",
    ]);
    add(&["--title", "By Hand", "--cite-as", "Anon. *By Hand*. Typed."]);
    let listed = cli(&data, day(0), &["list", "--markdown"]).unwrap();
    for citation in [
        "Varga, Ilse. *Winter Arithmetic*. 1987. Trans. Tom Hale. Ed. Cy Lund. 2nd ed. Vol. 2. \
         Boston: Northlight, 2016. Kindle file. Northern Voices 4.",
        "Okafor, Ada. \"On Fog.\" *Voices of the Coast*. Ed. Cy Lund. Boston: Harbor, 2019. 45-67. Print.",
        "Okafor, Ada. \"The Last Keeper.\" *Harbor Monthly* Sept. 2014: 20-24. Web. 6 May 2015.",
        "*Low Tide*. Dir. Ben Reyes. Perf. Ada Okafor. Harbor Pictures, 2010. DVD.",
        "Anon. *By Hand*. Typed.",
    ] {
        assert!(
            listed.contains(&format!("  {citation}\n")) || listed.ends_with(citation),
            "{citation}\n{listed}"
        );
    }
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn a_book_already_listed_needs_a_decision() {
    let data = temp_dir("again");
    let book = ["add", "--title", "The Salt Road", "--author", "Okafor, Ada"];
    let with = |extra: &[&str]| cli(&data, day(0), &[&book[..], extra].concat());
    with(&["--year-read", "2015"]).unwrap();

    let asked = with(&["--year-read", "2026"]).unwrap_err();
    assert!(asked.contains("already on the list"), "{asked}");
    assert_eq!(
        with(&["--year-read", "2026", "--reread"]).unwrap(),
        "Added a reading of \"The Salt Road\" in 2026."
    );
    with(&["--year-read", "2020", "--new"]).unwrap();
    let listed = cli(&data, day(0), &["list"]).unwrap();
    assert_eq!(listed.matches("The Salt Road").count(), 3);

    let none = cli(
        &data,
        day(0),
        &[
            "add",
            "--title",
            "Unheard Of",
            "--year-read",
            "2026",
            "--reread",
        ],
    );
    assert!(none.unwrap_err().contains("no such work"));
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn a_list_moves_to_another_folder_through_a_data_file() {
    let (from, to, out) = (
        temp_dir("export-from"),
        temp_dir("export-to"),
        temp_dir("export-out"),
    );
    cli(
        &from,
        day(0),
        &[
            "add",
            "--title",
            "The Salt Road",
            "--author",
            "Okafor, Ada",
            "--finished",
            "2026-03-01",
            "--rating",
            "5",
        ],
    )
    .unwrap();
    cli(
        &from,
        day(0),
        &["add", "--title", "Low Tide", "--year-read", "2014"],
    )
    .unwrap();
    let file = out.join("list.json");
    let file = file.to_str().unwrap();

    let said = cli(&from, day(0), &["export", file]).unwrap();
    assert!(
        said.starts_with("Wrote 2 works and 2 readings to "),
        "{said}"
    );
    // A second export does not replace the first.
    assert!(cli(&from, day(0), &["export", file]).is_err());

    let said = cli(&to, day(0), &["import", file]).unwrap();
    assert!(
        said.starts_with("Read 2 works and 2 readings from "),
        "{said}"
    );
    assert_eq!(
        cli(&to, day(0), &["list"]).unwrap(),
        cli(&from, day(0), &["list"]).unwrap()
    );
    // Into a list that holds something, nothing is read.
    let refused = cli(&to, day(0), &["import", file]).unwrap_err();
    assert!(refused.contains("empty reading list"), "{refused}");
    let refused = cli(&to, day(0), &["import", "/no/such/file.json"]).unwrap_err();
    assert!(
        refused.contains("could not read the data file"),
        "{refused}"
    );
    for dir in [from, to, out] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn each_days_first_command_backs_up_the_list_as_it_was() {
    let data = temp_dir("backup");
    let backups = data.join("backups");
    assert_eq!(
        cli(&data, day(0), &["backup"]).unwrap(),
        "The reading list is empty."
    );
    cli(
        &data,
        day(0),
        &["add", "--title", "First", "--year-read", "2026"],
    )
    .unwrap();
    // Nothing to keep before the first book was added.
    assert!(!backups.join("daily-2026-01-01.sqlite").exists());

    cli(
        &data,
        day(1),
        &["add", "--title", "Second", "--year-read", "2026"],
    )
    .unwrap();
    assert!(backups.join("daily-2026-01-02.sqlite").exists());
    assert_eq!(
        cli(&data, day(1), &["backup"]).unwrap(),
        "Today's backup was already made."
    );

    let said = cli(&data, day(2), &["backup"]).unwrap();
    assert!(said.ends_with("daily-2026-01-03.sqlite."), "{said}");
    assert_eq!(
        cli(&data, day(3), &["backup"]).unwrap(),
        "Nothing has changed since the last backup."
    );
    std::fs::remove_dir_all(data).unwrap();
}

#[test]
fn the_limits_are_described_as_they_are() {
    let data = Path::new("/data");
    let full = Limits {
        files: Some(Enforced::Fully),
        sockets: true,
    };
    assert_eq!(
        run(Command::Limits, data, full, day(0)).unwrap(),
        "Files can be changed only in:\n  /data\nTCP connections: refused\nSockets of every kind: refused"
    );
    let none = run(Command::Limits, data, Limits::NONE, day(0)).unwrap();
    assert!(
        none.contains("NOT limited") && none.contains("NOT refused"),
        "{none}"
    );
}

#[test]
fn an_export_may_also_write_where_its_file_goes() {
    let folders = writable(
        &Command::Export(PathBuf::from("/out/there/list.json")),
        Path::new("/data"),
    );
    assert_eq!(
        folders,
        [PathBuf::from("/data"), PathBuf::from("/out/there")]
    );
    // An import only reads its file.
    let folders = writable(
        &Command::Import(PathBuf::from("/in/list.json")),
        Path::new("/data"),
    );
    assert_eq!(folders, [PathBuf::from("/data")]);
}

/// A made-up reading list as an OpenDocument file at `path`. Each
/// line is a paragraph; asterisks mark italics.
fn write_document(path: &Path, lines: &[&str]) {
    use std::io::Write;
    let mut body = String::new();
    for line in lines {
        body.push_str("<text:p>");
        for (n, part) in line.split('*').enumerate() {
            if n % 2 == 1 {
                body.push_str(&format!(
                    "<text:span text:style-name=\"I\">{part}</text:span>"
                ));
            } else {
                body.push_str(part);
            }
        }
        body.push_str("</text:p>");
    }
    let content = format!(
        "<?xml version=\"1.0\"?><office:document-content \
         xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
         xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
         xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
         xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\">\
         <office:automatic-styles><style:style style:name=\"I\" style:family=\"text\">\
         <style:text-properties fo:font-style=\"italic\"/></style:style></office:automatic-styles>\
         <office:body><office:text>{body}</office:text></office:body></office:document-content>"
    );
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    zip.start_file("mimetype", options).unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.text")
        .unwrap();
    zip.start_file("content.xml", options).unwrap();
    zip.write_all(content.as_bytes()).unwrap();
    zip.finish().unwrap();
}

const OLD_LIST: &[&str] = &[
    "2020",
    "Books",
    "(3)",
    "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.",
    "---. *Zebra Crossing*. Boston: Harbor, 2019. Print.",
    "Reyes, Ben. *Low Tide*. Narrated by Di Abbot, Harbor Audio, 2019. Audiobook.",
    "2019",
    "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.",
    "Varga, Ilse. A title with no italics. Print.",
];

#[test]
fn a_document_is_checked_without_changing_anything() {
    let (data, out) = (temp_dir("check-data"), temp_dir("check-out"));
    let document = out.join("list.odt");
    write_document(&document, OLD_LIST);
    let document = document.to_str().unwrap();

    let said = cli(&data, day(0), &["check-document", document]).unwrap();
    assert!(said.starts_with("Paragraphs in the document: 9 "), "{said}");
    assert!(said.contains("parsed:          4"), "{said}");
    assert!(said.contains("needs review:    1"), "{said}");
    assert!(said.contains("skipped:         4"), "{said}");
    assert!(said.contains("Every paragraph is accounted for."), "{said}");
    assert!(
        said.contains("Works: 4. Readings: 5, of which 1 are of a work already read."),
        "{said}"
    );
    assert!(said.contains("no italic title"), "{said}");
    // Nothing was made in the data folder.
    assert_eq!(std::fs::read_dir(&data).unwrap().count(), 0);

    let page = out.join("review.html");
    let said = cli(
        &data,
        day(0),
        &[
            "check-document",
            document,
            "--review",
            page.to_str().unwrap(),
        ],
    )
    .unwrap();
    assert!(said.contains("Wrote the review page to "), "{said}");
    let written = std::fs::read_to_string(&page).unwrap();
    assert!(written.contains("Needs review (1)") && written.contains("Cited differently now (1)"));
    // The page is never written over.
    assert!(
        cli(
            &data,
            day(0),
            &[
                "check-document",
                document,
                "--review",
                page.to_str().unwrap()
            ]
        )
        .is_err()
    );
    assert!(
        cli(
            &data,
            day(0),
            &["check-document", document, "--colour", "red"]
        )
        .is_err()
    );
    assert!(
        cli(&data, day(0), &["check-document", "/no/such/list.odt"])
            .unwrap_err()
            .contains("could not read the document")
    );
    for dir in [data, out] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_document_is_imported_and_reported_on() {
    let (data, out) = (temp_dir("import-data"), temp_dir("import-out"));
    assert_eq!(
        cli(&data, day(0), &["report"]).unwrap(),
        "No document has been imported into this reading list."
    );
    let document = out.join("list.odt");
    write_document(&document, OLD_LIST);
    let document = document.to_str().unwrap();

    let said = cli(&data, day(0), &["import-document", document]).unwrap();
    assert!(
        said.contains("Every paragraph is accounted for.") && said.contains("Imported into "),
        "{said}"
    );
    assert_eq!(
        cli(&data, day(0), &["list", "--markdown"]).unwrap(),
        "2020 (3)\n  Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.\n  \
         Okafor, Ada. *Zebra Crossing*. Boston: Harbor, 2019. Print.\n  \
         Reyes, Ben. *Low Tide*. Narr. Di Abbot. Harbor Audio, 2019. Digital file.\n\
         2019 (2)\n  Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.\n  \
         Varga, Ilse. A title with no italics. Print."
    );
    let report = cli(&data, day(0), &["report"]).unwrap();
    assert!(
        report.starts_with("Paragraphs kept from the imported document: 9"),
        "{report}"
    );
    assert!(
        report.contains("Every paragraph is accounted for."),
        "{report}"
    );
    assert!(
        report.ends_with("Readings still on the list from it: 5."),
        "{report}"
    );

    let again = cli(&data, day(0), &["import-document", document]).unwrap_err();
    assert!(again.contains("already been imported"), "{again}");
    let not_one = out.join("notes.txt");
    std::fs::write(&not_one, "Just a text file.").unwrap();
    let refused = cli(
        &data,
        day(0),
        &["import-document", not_one.to_str().unwrap()],
    )
    .unwrap_err();
    assert!(refused.contains("not an OpenDocument file"), "{refused}");
    for dir in [data, out] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_review_page_may_be_written_where_it_is_asked_for() {
    let command = Command::CheckDocument {
        file: PathBuf::from("/in/list.odt"),
        review: Some(PathBuf::from("/out/review.html")),
    };
    assert_eq!(
        writable(&command, Path::new("/data")),
        [PathBuf::from("/data"), PathBuf::from("/out")]
    );
}

#[test]
fn the_list_is_written_as_a_document_and_compared_with_the_one_it_came_from() {
    let (data, out) = (temp_dir("document-data"), temp_dir("document-out"));
    let original = out.join("list.odt");
    write_document(&original, OLD_LIST);
    let original = original.to_str().unwrap();
    cli(&data, day(0), &["import-document", original]).unwrap();

    let written = out.join("exported.odt");
    let written = written.to_str().unwrap();
    let said = cli(&data, day(0), &["export-document", written, "--no-counts"]).unwrap();
    assert!(said.starts_with("Wrote 5 citations to "), "{said}");
    // Nothing already there is replaced, and only the two formats are written.
    assert!(cli(&data, day(0), &["export-document", written]).is_err());
    let odd = out.join("list.pdf");
    assert!(
        cli(&data, day(0), &["export-document", odd.to_str().unwrap()])
            .unwrap_err()
            .contains(".odt or .docx")
    );
    assert!(
        cli(
            &data,
            day(0),
            &["export-document", written, "--arrangement", "sideways"]
        )
        .unwrap_err()
        .contains("no arrangement is called sideways")
    );

    // Against the document it came from: everything but the audiobook,
    // which is now cited the handbook's way.
    let said = cli(&data, day(0), &["compare-documents", original, written]).unwrap();
    assert_eq!(
        said,
        "4 entries are the same in both. 1 are only in the first, 1 only in the second.\n\
         Only in the first:\n  2020  Reyes, Ben. *Low Tide*. Narrated by Di Abbot, Harbor Audio, 2019. Audiobook.\n\
         Only in the second:\n  2020  Reyes, Ben. *Low Tide*. Narr. Di Abbot. Harbor Audio, 2019. Digital file."
    );

    let word = out.join("exported.docx");
    let said = cli(
        &data,
        day(0),
        &[
            "export-document",
            word.to_str().unwrap(),
            "--arrangement",
            "one-list",
            "--no-hyphens",
        ],
    )
    .unwrap();
    // One list has each work once: the book read twice is one of four.
    assert!(said.starts_with("Wrote 4 citations to "), "{said}");
    assert_eq!(&std::fs::read(&word).unwrap()[..2], b"PK");
    for dir in [data, out] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn corrections_are_checked_first_and_made_only_when_asked() {
    let (data, out) = (temp_dir("revise-data"), temp_dir("revise-out"));
    let written = "Okafor, Ada. *The Salt Road*. Boston: Harbor. 2019. Print.";
    cli(
        &data,
        day(0),
        &[
            "add",
            "--title",
            "The Salt Road",
            "--cite-as",
            written,
            "--year-read",
            "2020",
        ],
    )
    .unwrap();
    let exported = out.join("list.json");
    cli(&data, day(0), &["export", exported.to_str().unwrap()]).unwrap();
    let work = DataFile::read_from(&exported).unwrap().works[0].uuid;

    let corrections = out.join("corrections.json");
    let write = |was: &str| {
        let text = format!(
            "{{\"format\": \"works-read corrections\", \"version\": 2, \"corrections\": [\
             {{\"work\": \"{work}\", \"was\": \"{was}\", \
             \"people\": [{{\"role\": \"author\", \"name\": \"Okafor, Ada\"}}], \
             \"publisher\": \"Harbor\", \"city\": \"Boston\", \
             \"published\": \"2019\", \"cite_as\": \"\"}}]}}"
        );
        std::fs::write(&corrections, text).unwrap();
    };
    let file = corrections.to_str().unwrap();
    let as_written = "2020 (1)\n  Okafor, Ada. The Salt Road. Boston: Harbor. 2019. Print.";

    // A file made from another state of the list changes nothing,
    // asked to or not.
    write("Okafor, Ada. The Salt Road. Print.");
    let refused = cli(&data, day(0), &["revise", file, "--apply"]).unwrap_err();
    assert!(refused.contains("Correction 1 expects"), "{refused}");
    assert!(refused.ends_with("Nothing was changed."), "{refused}");
    assert_eq!(cli(&data, day(0), &["list"]).unwrap(), as_written);

    // Checked, with a page to read, and still nothing changed.
    write("Okafor, Ada. The Salt Road. Boston: Harbor. 2019. Print.");
    let page = out.join("corrections.html");
    let said = cli(
        &data,
        day(0),
        &["revise", file, "--review", page.to_str().unwrap()],
    )
    .unwrap();
    assert!(said.starts_with("1 corrections read."), "{said}");
    assert!(said.contains("Correction 1 empties: Cite as"), "{said}");
    assert!(
        said.ends_with("Pass --apply to make the corrections."),
        "{said}"
    );
    let page = std::fs::read_to_string(&page).unwrap();
    assert!(page.contains("Boston: Harbor, 2019. Print."), "{page}");
    assert_eq!(cli(&data, day(0), &["list"]).unwrap(), as_written);

    let said = cli(&data, day(0), &["revise", file, "--apply"]).unwrap();
    assert!(said.ends_with("Corrected 1 works."), "{said}");
    assert_eq!(
        cli(&data, day(0), &["list"]).unwrap(),
        "2020 (1)\n  Okafor, Ada. The Salt Road. Boston: Harbor, 2019. Print."
    );
}

#[test]
fn a_corrections_command_is_read_with_its_options() {
    assert_eq!(
        parse(args(&["revise", "c.json", "--apply", "--review", "p.html"]))
            .unwrap()
            .command,
        Command::Revise {
            file: PathBuf::from("c.json"),
            review: Some(PathBuf::from("p.html")),
            apply: true,
        }
    );
    assert!(parse(args(&["revise"])).is_err());
    assert!(parse(args(&["revise", "c.json", "--markdown"])).is_err());
    assert!(parse(args(&["list", "--apply"])).is_err());
    let command = parse(args(&["revise", "/in/c.json", "--review", "/out/p.html"]))
        .unwrap()
        .command;
    assert_eq!(
        writable(&command, Path::new("/data")),
        [PathBuf::from("/data"), PathBuf::from("/out")]
    );
}

#[test]
fn a_document_can_carry_each_works_description() {
    use std::io::Read;
    let (data, out) = (temp_dir("annotated-data"), temp_dir("annotated-out"));
    cli(
        &data,
        day(0),
        &[
            "add",
            "--title",
            "Low Tide",
            "--author",
            "Okafor, Ada",
            "--description",
            "A memoir of a year on a tidal flat.",
            "--year-read",
            "2026",
        ],
    )
    .unwrap();
    let content = |name: &str, flags: &[&str]| {
        let file = out.join(name);
        let mut words = vec!["export-document", file.to_str().unwrap()];
        words.extend(flags);
        let said = cli(&data, day(0), &words).unwrap();
        // The count is of citations, with or without descriptions.
        assert!(said.starts_with("Wrote 1 citations to "), "{said}");
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&file).unwrap()).unwrap();
        let mut text = String::new();
        archive
            .by_name("content.xml")
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    };
    assert!(!content("plain.odt", &[]).contains("tidal flat"));
    let annotated = content("annotated.odt", &["--descriptions"]);
    assert!(annotated.contains(">A memoir of a year on a tidal flat.</text:p>"));

    // Given back to the app, the description is not taken for an entry.
    let (plain, annotated) = (out.join("plain.odt"), out.join("annotated.odt"));
    let (plain, annotated) = (plain.to_str().unwrap(), annotated.to_str().unwrap());
    let left_out = "1 description under a citation was left out: it is not an entry.";
    let said = cli(&data, day(0), &["check-document", annotated]).unwrap();
    assert!(said.contains(left_out), "{said}");
    assert!(said.contains("Works: 1."), "{said}");
    let said = cli(&data, day(0), &["compare-documents", plain, annotated]).unwrap();
    assert!(
        said.starts_with("1 entries are the same in both. 0 are only"),
        "{said}"
    );
    assert!(said.ends_with(left_out), "{said}");
    for dir in [data, out] {
        std::fs::remove_dir_all(dir).unwrap();
    }
}
