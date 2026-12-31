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
         Okafor, Ada, and Ben Reyes. The Salt Road. Boston: Harbor Books, 2019. Print.\n\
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
