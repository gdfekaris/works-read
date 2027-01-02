//! A command-line front end to the reading list, for checking and moving
//! the data without the app.

#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::SystemTime;

use works_core::export::{self, Arrangement, Options};
use works_core::library::revise::{self, Corrections};
use works_core::mla::{Style, cite};
use works_core::paths::DataDir;
use works_core::{
    BackupOutcome, Contributor, DataFile, Database, Date, Entry, FirstPublished, Format, Invalid,
    Isbn13, LegacyStatus, Line, PartialDate, PersonName, Prose, Rating, ReadingDetails, Role,
    Timestamp, Work, WorkDetails, Year,
};
use works_sandbox::Enforced;

const USAGE: &str = "\
Usage: works-read-cli [--data-dir <folder>] <command>

Commands:
  version          Print the version
  where            Print the data folder that would be used
  limits           Print the limits this program has put on itself
  init             Make the reading list, if it is not there yet
  add <options>    Add a book and one reading of it
  list             Print the reading list as citations, newest year
                   first; with --markdown, italics are marked
  export <file>    Write the whole list to a data file
  import <file>    Read a data file into an empty list
  backup           Make today's backup now, if one is due
  check-document <file.odt> [--review <page.html>]
                   Read a reading list kept as a document and say what
                   an import would find, changing nothing. With
                   --review, also write a page showing every entry
                   that needs review or would be cited differently
  import-document <file.odt>
                   Import that document: every paragraph is kept, and
                   each entry becomes a work and a reading
  report           Say what became of an imported document
  export-document <file.odt|file.docx> [--arrangement <name>]
                   [--no-hyphens] [--no-counts] [--descriptions]
                   Write the list as a document of citations. The
                   arrangements are by-year (the default), by-year-
                   as-read, one-list, by-type, and by-category
  compare-documents <first.odt> <second.odt>
                   Say which entries of two such documents differ
  revise <corrections.json> [--review <page.html>] [--apply]
                   Check a file of corrections to works on the list
                   and say what it would do, changing nothing. What a
                   correction does not mention stays as it is. With
                   --review, also write a page showing each entry as
                   it is and as it would become. With --apply, make
                   the corrections: all of them, or none

Options for add:
  --title <text>           Required
  --finished <YYYY-MM-DD>  The day it was finished, or
  --year-read <year>       only the year
  --rating <1-5>
  --notes <text>
  --reread                 It is already on the list: add a reading
  --new                    It only looks like one already on the list

  --type <kind>            book (the default), article, essay, story,
                           poem, film, performance, television,
                           recording, web, other
  --format <print|ebook|audiobook>
  --subtitle <text>
  --author <name>          \"Family, Given\", or a single name as it
                           stands; repeat for more. The same goes for
  --editor, --translator, --illustrator, --introduction, --foreword, --afterword, --narrator,
  --director, --performer, and for a comic --writer, --artist,
  --penciller, --inker, --colorist, --letterer; and for a piece in
  someone else's book, --book-author
  --publisher <text>       As printed, and
  --short-publisher <text> as a citation shortens it
  --city <text>
  --year <year>            Year of publication, or
  --date <date>            YYYY-MM or YYYY-MM-DD where a citation
                           gives more than the year
  --first-published <years> For a book published again: 1813, or
                           1964-66
  --edition <text>         \"2nd\", \"Revised\"
  --volume <text>
  --series <text>
  --in <title>             The journal, anthology, or site it is in
  --number <text>          A journal's volume and issue: \"12.3\"
  --pages <text>           Or the venue of a performance
  --accessed <YYYY-MM-DD>  The day a web page was read
  --medium <text>          When not the usual one: \"Kindle file\", \"DVD\"
  --isbn <digits>
  --description <text>     What the work is and is about, in a sentence
                           or two
  --cite-as <text>         A citation typed by hand, *asterisks* for
                           italics, used in place of the made one

The data folder is, in order: --data-dir, $WORKS_READ_DATA_DIR,
$XDG_DATA_HOME/works-read, ~/.local/share/works-read.";

/// What to do when the book looks like one already on the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IfListed {
    Ask,
    AddReading,
    AddAnyway,
}

/// A book and a reading of it, as typed.
#[derive(Debug, PartialEq, Eq)]
struct NewEntry {
    work: WorkDetails,
    reading: ReadingDetails,
    if_listed: IfListed,
}

/// What the owner asked for.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Version,
    Where,
    Limits,
    Init,
    Add(Box<NewEntry>),
    List {
        markdown: bool,
    },
    Export(PathBuf),
    Import(PathBuf),
    CheckDocument {
        file: PathBuf,
        review: Option<PathBuf>,
    },
    ImportDocument(PathBuf),
    Report,
    ExportDocument {
        file: PathBuf,
        options: Options,
    },
    CompareDocuments(PathBuf, PathBuf),
    Revise {
        file: PathBuf,
        review: Option<PathBuf>,
        apply: bool,
    },
    Backup,
}

/// The command line, read.
#[derive(Debug, PartialEq, Eq)]
struct Request {
    data_dir: Option<PathBuf>,
    command: Command,
}

/// A value the owner typed for `option`, refused.
fn refused(option: &str, invalid: Invalid) -> String {
    format!("{option}: {invalid}")
}

/// A name as typed: "Family, Given" for a person, anything without a
/// comma for an organisation or a single name.
fn person(option: &str, typed: &str) -> Result<PersonName, String> {
    let check = |field: &'static str, text: &str| {
        Line::new(text).map_err(|why| refused(option, Invalid::new(field, why)))
    };
    Ok(match typed.split_once(',') {
        Some((family, given)) => PersonName::Personal {
            family: check("family name", family)?,
            given: Some(check("given name", given)?),
            suffix: None,
        },
        None => PersonName::Literal(check("name", typed)?),
    })
}

fn parse_add(options: &[(String, String)], flags: &[String]) -> Result<NewEntry, String> {
    let mut title = None;
    let mut work_options = Vec::new();
    let (mut finished, mut year_read, mut rating, mut notes) = (None, None, None, None);
    for (option, value) in options {
        let line = |field: &'static str| {
            Line::new(value).map_err(|why| refused(option, Invalid::new(field, why)))
        };
        match option.as_str() {
            "--title" => title = Some(line("title")?),
            "--finished" => {
                let day: Date = value
                    .parse()
                    .map_err(|why| refused(option, Invalid::new("date finished", why)))?;
                finished = Some(day);
            }
            "--year-read" => {
                let year = value
                    .parse()
                    .map_err(|_| format!("{option}: not a year"))
                    .and_then(|n| {
                        Year::new(n).map_err(|why| refused(option, Invalid::new("year read", why)))
                    })?;
                year_read = Some(year);
            }
            "--rating" => {
                let stars = value
                    .parse()
                    .map_err(|_| format!("{option}: not a number"))
                    .and_then(|n| {
                        Rating::new(n).map_err(|why| refused(option, Invalid::new("rating", why)))
                    })?;
                rating = Some(stars);
            }
            "--notes" => {
                let text =
                    Prose::new(value).map_err(|why| refused(option, Invalid::new("notes", why)))?;
                notes = Some(text);
            }
            _ => work_options.push((option.as_str(), value.as_str())),
        }
    }

    let mut work = WorkDetails::new(title.ok_or("add needs --title")?);
    for (option, value) in work_options {
        let line = |field: &'static str| {
            Line::new(value).map_err(|why| refused(option, Invalid::new(field, why)))
        };
        match option {
            "--author" | "--editor" | "--translator" | "--illustrator" | "--introduction"
            | "--foreword" | "--afterword" | "--narrator" | "--director" | "--performer"
            | "--writer" | "--artist" | "--penciller" | "--inker" | "--colorist" | "--letterer"
            | "--book-author" => {
                let role: Role = option
                    .trim_start_matches("--")
                    .replace('-', "_")
                    .parse()
                    .map_err(|_| format!("not understood: {option}"))?;
                work.contributors.push(Contributor {
                    name: person(option, value)?,
                    role,
                });
            }
            "--type" => {
                work.work_type = value
                    .parse()
                    .map_err(|why| refused(option, Invalid::new("type", why)))?;
            }
            "--short-publisher" => work.publisher_short = Some(line("short publisher")?),
            "--edition" => work.edition_statement = Some(line("edition")?),
            "--volume" => work.volume = Some(line("volume")?),
            "--series" => work.series = Some(line("series")?),
            "--in" => work.container_title = Some(line("larger work")?),
            "--number" => work.container_number = Some(line("number")?),
            "--pages" => work.location = Some(line("pages")?),
            "--medium" => work.medium = Some(line("medium")?),
            "--cite-as" => work.citation_override = Some(line("citation")?),
            "--description" => {
                let text = Prose::new(value)
                    .map_err(|why| refused(option, Invalid::new("description", why)))?;
                work.description = Some(text);
            }
            "--date" => {
                let date: PartialDate = value
                    .parse()
                    .map_err(|why| refused(option, Invalid::new("date published", why)))?;
                work.publication_date = Some(date);
            }
            "--accessed" => {
                let day: Date = value
                    .parse()
                    .map_err(|why| refused(option, Invalid::new("date accessed", why)))?;
                work.accessed_on = Some(day);
            }
            "--first-published" => {
                let years: FirstPublished = value
                    .parse()
                    .map_err(|why| refused(option, Invalid::new("year first published", why)))?;
                work.original_publication = Some(years);
            }
            "--subtitle" => work.subtitle = Some(line("subtitle")?),
            "--publisher" => work.publisher = Some(line("publisher")?),
            "--city" => work.publication_city = Some(line("city")?),
            "--year" => {
                let year = value
                    .parse()
                    .map_err(|_| format!("{option}: not a year"))
                    .and_then(|n| {
                        Year::new(n)
                            .map_err(|why| refused(option, Invalid::new("year published", why)))
                    })?;
                work.publication_date = Some(PartialDate::in_year(year));
            }
            "--isbn" => {
                let isbn: Isbn13 = value
                    .parse()
                    .map_err(|why| refused(option, Invalid::new("ISBN", why)))?;
                work.isbn13 = Some(isbn);
            }
            "--format" => {
                let format: Format = value
                    .parse()
                    .map_err(|why| refused(option, Invalid::new("format", why)))?;
                work.format = format;
            }
            _ => return Err(format!("not understood: {option}")),
        }
    }
    work.check().map_err(|invalid| invalid.to_string())?;

    let mut reading = match (finished, year_read) {
        (Some(day), None) => ReadingDetails::finished(day),
        (None, Some(year)) => ReadingDetails::in_year(year),
        (Some(day), Some(year)) => ReadingDetails {
            year_read: year,
            ..ReadingDetails::finished(day)
        },
        (None, None) => return Err("add needs --finished or --year-read".into()),
    };
    reading.rating = rating;
    reading.notes = notes;
    reading.check().map_err(|invalid| invalid.to_string())?;

    let again: Vec<&str> = flags
        .iter()
        .map(String::as_str)
        .filter(|flag| ["--reread", "--new"].contains(flag))
        .collect();
    let if_listed = match again[..] {
        [] => IfListed::Ask,
        ["--reread"] => IfListed::AddReading,
        ["--new"] => IfListed::AddAnyway,
        _ => return Err("give --reread or --new, not both".into()),
    };
    Ok(NewEntry {
        work,
        reading,
        if_listed,
    })
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Request, String> {
    let mut data_dir = None;
    let mut words: Vec<String> = Vec::new();
    let mut options: Vec<(String, String)> = Vec::new();
    let mut flags: Vec<String> = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let Some(word) = arg.to_str() else {
            // A file name need not be text; nothing else may be otherwise.
            words.push(arg.to_string_lossy().into_owned());
            continue;
        };
        match word {
            "--data-dir" => {
                let folder = args.next().ok_or("--data-dir needs a folder after it")?;
                data_dir = Some(PathBuf::from(folder));
            }
            "--reread" | "--new" | "--markdown" | "--no-hyphens" | "--no-counts"
            | "--descriptions" | "--apply" => {
                flags.push(word.to_owned());
            }
            option if option.starts_with("--") => {
                let value = args
                    .next()
                    .ok_or_else(|| format!("{option} needs a value after it"))?;
                let value = value
                    .into_string()
                    .map_err(|_| format!("{option}: the value is not text"))?;
                options.push((option.to_owned(), value));
            }
            _ => words.push(word.to_owned()),
        }
    }
    let mut words = words.into_iter();
    let name = words.next().ok_or("no command given")?;
    let mut file = |what: &str| {
        words
            .next()
            .map(PathBuf::from)
            .ok_or(format!("{name} needs {what} after it"))
    };
    let command = match name.as_str() {
        "version" => Command::Version,
        "where" => Command::Where,
        "limits" => Command::Limits,
        "init" => Command::Init,
        "list" => Command::List {
            markdown: flags.iter().any(|flag| flag == "--markdown"),
        },
        "backup" => Command::Backup,
        "export" => Command::Export(file("a file to write")?),
        "import" => Command::Import(file("a file to read")?),
        "import-document" => Command::ImportDocument(file("a document to read")?),
        "report" => Command::Report,
        "compare-documents" => {
            let first = file("two documents to compare")?;
            Command::CompareDocuments(first, file("a second document")?)
        }
        "export-document" => {
            let file = file("a file to write")?;
            let mut chosen = Options::default();
            for (option, value) in &options {
                if option != "--arrangement" {
                    return Err(format!("not understood: {option}"));
                }
                chosen.arrangement = Arrangement::NAMES
                    .iter()
                    .find(|(name, _)| name == value)
                    .map(|(_, arrangement)| *arrangement)
                    .ok_or_else(|| format!("--arrangement: no arrangement is called {value}"))?;
            }
            chosen.hyphens = !flags.iter().any(|flag| flag == "--no-hyphens");
            chosen.counts = !flags.iter().any(|flag| flag == "--no-counts");
            chosen.descriptions = flags.iter().any(|flag| flag == "--descriptions");
            Command::ExportDocument {
                file,
                options: chosen,
            }
        }
        "check-document" => {
            let file = file("a document to read")?;
            let review = match options.as_slice() {
                [] => None,
                [(option, page)] if option == "--review" => Some(PathBuf::from(page)),
                [(option, _), ..] => return Err(format!("not understood: {option}")),
            };
            Command::CheckDocument { file, review }
        }
        "revise" => {
            let file = file("a corrections file to read")?;
            let review = match options.as_slice() {
                [] => None,
                [(option, page)] if option == "--review" => Some(PathBuf::from(page)),
                [(option, _), ..] => return Err(format!("not understood: {option}")),
            };
            Command::Revise {
                file,
                review,
                apply: flags.iter().any(|flag| flag == "--apply"),
            }
        }
        "add" => Command::Add(Box::new(parse_add(&options, &flags)?)),
        _ => return Err(format!("not understood: {name}")),
    };
    if let Some(extra) = words.next() {
        return Err(format!("not understood: {extra}"));
    }
    let stray = match command {
        Command::Add(_) => flags
            .iter()
            .find(|flag| !["--reread", "--new"].contains(&flag.as_str())),
        Command::List { .. } => options
            .first()
            .map(|(option, _)| option)
            .or(flags.iter().find(|flag| *flag != "--markdown")),
        Command::CheckDocument { .. } => flags.first(),
        Command::Revise { .. } => flags.iter().find(|flag| *flag != "--apply"),
        Command::ExportDocument { .. } => flags.iter().find(|flag| {
            !["--no-hyphens", "--no-counts", "--descriptions"].contains(&flag.as_str())
        }),
        _ => options.first().map(|(option, _)| option).or(flags.first()),
    };
    if let Some(option) = stray {
        return Err(format!("not understood: {option}"));
    }
    Ok(Request { data_dir, command })
}

/// The data folder to use, from the choices in the order the usage text
/// gives. The environment is handed in so this can be tested.
fn data_dir(
    chosen: Option<PathBuf>,
    env: impl Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, String> {
    let set = |name: &str| env(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = chosen.or_else(|| set("WORKS_READ_DATA_DIR")) {
        return Ok(dir);
    }
    // The XDG rules say a relative XDG_DATA_HOME is to be ignored.
    if let Some(base) = set("XDG_DATA_HOME").filter(|p| p.is_absolute()) {
        return Ok(base.join("works-read"));
    }
    set("HOME")
        .map(|home| home.join(".local/share/works-read"))
        .ok_or_else(|| "no data folder: HOME is not set, so pass --data-dir".into())
}

/// A failure from the core, with what to try next when it has
/// something to suggest.
fn explain(problem: works_core::Error) -> String {
    match problem.next_step() {
        Some(step) => format!("{problem} {step}"),
        None => problem.to_string(),
    }
}

/// The limits this program runs under. It only ever works on local
/// files, so it gives up everything else before touching any of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Limits {
    /// Whether files can be changed only in the data folder and the
    /// folder of the file being written.
    files: Option<Enforced>,
    /// Whether every socket is refused.
    sockets: bool,
}

impl Limits {
    /// Not applied: for tests, which share their process with others.
    #[cfg(test)]
    const NONE: Self = Self {
        files: None,
        sockets: false,
    };

    fn apply(writable: &[&Path]) -> Self {
        let files = match works_sandbox::limit_writes(writable) {
            Ok(level) => Some(level),
            Err(why) => {
                eprintln!("works-read-cli: could not limit file access: {why}");
                None
            }
        };
        let sockets = match works_sandbox::deny_sockets() {
            Ok(()) => true,
            Err(why) => {
                eprintln!("works-read-cli: could not refuse sockets: {why}");
                false
            }
        };
        Self { files, sockets }
    }

    fn describe(self, writable: &[&Path]) -> String {
        let mut lines = Vec::new();
        lines.push(match self.files {
            Some(Enforced::Fully) => "Files can be changed only in:".to_owned(),
            Some(Enforced::Partly) => {
                "Files can be changed only in (this kernel enforces part of the limit):".to_owned()
            }
            Some(Enforced::Not) | None => {
                "Files are NOT limited (this kernel has no Landlock). Intended:".to_owned()
            }
        });
        lines.extend(writable.iter().map(|p| format!("  {}", p.display())));
        lines.push(
            match self.files {
                Some(Enforced::Fully) => "TCP connections: refused",
                _ => "TCP connections: not limited by Landlock",
            }
            .to_owned(),
        );
        lines.push(if self.sockets {
            "Sockets of every kind: refused".to_owned()
        } else {
            "Sockets: NOT refused".to_owned()
        });
        lines.join("\n")
    }
}

/// The folders a command may change: the data folder, and for a
/// command that writes a file of the owner's choosing the folder that
/// file goes in.
fn writable(command: &Command, data: &Path) -> Vec<PathBuf> {
    let mut folders = vec![data.to_owned()];
    let written = match command {
        Command::Export(file) | Command::ExportDocument { file, .. } => Some(file),
        Command::CheckDocument { review, .. } | Command::Revise { review, .. } => review.as_ref(),
        _ => None,
    };
    if let Some(file) = written
        && let Ok(file) = std::path::absolute(file)
        && let Some(folder) = file.parent()
    {
        folders.push(folder.to_owned());
    }
    folders
}

/// The list as citations under the year each was finished.
fn list(entries: &[Entry], markdown: bool) -> String {
    if entries.is_empty() {
        return "The reading list is empty.".into();
    }
    let mut lines: Vec<String> = Vec::new();
    let mut current = None;
    for entry in entries {
        let year = entry.reading.details.year_read;
        if current != Some(year) {
            let count = entries
                .iter()
                .filter(|e| e.reading.details.year_read == year)
                .count();
            lines.push(format!("{year} ({count})"));
            current = Some(year);
        }
        let citation = cite(&entry.work.details, Style::Mla7);
        lines.push(if markdown {
            format!("  {}", citation.markdown())
        } else {
            format!("  {}", citation.plain())
        });
    }
    lines.join("\n")
}

/// Reads a document and works out what importing it would write.
fn planned(file: &Path) -> Result<works_core::import::Plan, String> {
    let document = works_core::import::odt::read_file(file).map_err(explain)?;
    let name = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    works_core::import::plan(&document, &name).map_err(explain)
}

fn add(db: &Database, new: &NewEntry, now: Timestamp) -> Result<String, String> {
    let listed = db.possible_duplicates(&new.work).map_err(explain)?;
    match (listed.first(), new.if_listed) {
        (Some(work), IfListed::Ask) => Err(format!(
            "\"{}\" is already on the list. Pass --reread to add another reading of it, or \
             --new if this is a different work.",
            work.details.title
        )),
        (Some(work), IfListed::AddReading) => {
            db.add_reading(work.id, &new.reading, now)
                .map_err(explain)?;
            Ok(format!(
                "Added a reading of \"{}\" in {}.",
                work.details.title, new.reading.year_read
            ))
        }
        (None, IfListed::AddReading) => {
            Err("--reread was given, but no such work is on the list.".into())
        }
        (_, IfListed::Ask | IfListed::AddAnyway) => {
            db.add_entry(&new.work, &new.reading, now)
                .map_err(explain)?;
            Ok(format!(
                "Added \"{}\", read in {}.",
                new.work.title, new.reading.year_read
            ))
        }
    }
}

fn run(command: Command, data: &Path, limits: Limits, now: Timestamp) -> Result<String, String> {
    match command {
        Command::Version => return Ok(format!("works-read {}", works_core::VERSION)),
        Command::Where => return Ok(data.display().to_string()),
        Command::Limits => {
            let folders = writable(&command, data);
            let folders: Vec<&Path> = folders.iter().map(PathBuf::as_path).collect();
            return Ok(limits.describe(&folders));
        }
        Command::CheckDocument { file, review } => {
            let plan = planned(&file)?;
            let mut said = plan.report.summary();
            if let Some(page) = review {
                works_core::paths::write_new(
                    &page,
                    works_core::import::review_page(&plan).as_bytes(),
                )
                .map_err(explain)?;
                said.push_str(&format!("\nWrote the review page to {}.", page.display()));
            }
            return Ok(said);
        }
        Command::CompareDocuments(first, second) => {
            let (first, second) = (planned(&first)?, planned(&second)?);
            let found = works_core::import::compare(&first, &second);
            let mut said = vec![format!(
                "{} entries are the same in both. {} are only in the first, {} only in the second.",
                found.same,
                found.only_in_first.len(),
                found.only_in_second.len()
            )];
            said.extend(works_core::import::descriptions_left_out(
                first.report.descriptions + second.report.descriptions,
            ));
            for (heading, entries) in [
                ("Only in the first:", &found.only_in_first),
                ("Only in the second:", &found.only_in_second),
            ] {
                if !entries.is_empty() {
                    said.push(heading.to_owned());
                    said.extend(
                        entries
                            .iter()
                            .map(|(year, entry)| format!("  {year}  {entry}")),
                    );
                }
            }
            return Ok(said.join("\n"));
        }
        _ => {}
    }
    let dir = DataDir::open(data).map_err(explain)?;
    let db = Database::open(&dir, now).map_err(explain)?;
    // The day's backup is of the list as it was before this command
    // changes it. One that fails is reported and does not stop the
    // command, except when the command is the backup itself.
    let backup = db.rolling_backup(&dir, now);
    if !matches!(command, Command::Backup)
        && let Err(problem) = &backup
    {
        eprintln!("works-read-cli: today's backup was not made. {problem}");
    }
    match command {
        Command::Version | Command::Where | Command::Limits => Ok(String::new()),
        Command::Init => Ok(format!(
            "The reading list is at {}.",
            dir.database().display()
        )),
        Command::Add(new) => add(&db, &new, now),
        Command::List { markdown } => Ok(list(&db.entries().map_err(explain)?, markdown)),
        Command::Export(file) => {
            let exported = db.export(now).map_err(explain)?;
            exported.write_to(&file).map_err(explain)?;
            Ok(format!(
                "Wrote {} works and {} readings to {}.",
                exported.works.len(),
                exported.readings.len(),
                file.display()
            ))
        }
        Command::Import(file) => {
            let read = DataFile::read_from(&file).map_err(explain)?;
            let imported = db.import(&read).map_err(explain)?;
            Ok(format!(
                "Read {} works and {} readings from {}.",
                imported.works,
                imported.readings,
                file.display()
            ))
        }
        Command::CheckDocument { .. } | Command::CompareDocuments(..) => Ok(String::new()),
        Command::ExportDocument { file, options } => {
            let listing = export::arrange(&db.entries().map_err(explain)?, &options);
            let extension = file.extension().and_then(|e| e.to_str()).unwrap_or("");
            let bytes = match extension.to_lowercase().as_str() {
                "odt" => export::odt::write(&listing),
                "docx" => export::docx::write(&listing),
                _ => return Err("The file's name must end in .odt or .docx.".into()),
            }
            .map_err(explain)?;
            works_core::paths::write_new(&file, &bytes).map_err(explain)?;
            Ok(format!(
                "Wrote {} citations to {}.",
                listing.len(),
                file.display()
            ))
        }
        Command::ImportDocument(file) => {
            let plan = planned(&file)?;
            if !plan.report.balances() {
                return Err(format!(
                    "The document's paragraphs are not all accounted for, so nothing was imported.\n{}",
                    plan.report.summary()
                ));
            }
            db.import_document(&plan, now).map_err(explain)?;
            Ok(format!(
                "{}\nImported into {}.",
                plan.report.summary(),
                dir.database().display()
            ))
        }
        Command::Report => {
            let kept = db.legacy_entries().map_err(explain)?;
            if kept.is_empty() {
                return Ok("No document has been imported into this reading list.".into());
            }
            let count = |status| kept.iter().filter(|e| e.details.status == status).count();
            let (parsed, review, skipped) = (
                count(LegacyStatus::Parsed),
                count(LegacyStatus::NeedsReview),
                count(LegacyStatus::Skipped),
            );
            let linked = kept.iter().filter(|e| e.details.reading.is_some()).count();
            Ok(format!(
                "Paragraphs kept from the imported document: {}\n  parsed:       {parsed:4}\n  \
                 needs review: {review:4}\n  skipped:      {skipped:4}\n\
                 {}\nReadings still on the list from it: {linked}.",
                kept.len(),
                if parsed + review + skipped == kept.len() {
                    "  Every paragraph is accounted for."
                } else {
                    "  THE COUNTS DO NOT BALANCE."
                }
            ))
        }
        Command::Revise {
            file,
            review,
            apply,
        } => {
            let corrections = Corrections::read_from(&file)
                .map_err(explain)?
                .map_err(|problem| problem.to_string())?;
            let works: Vec<Work> = (db.entries().map_err(explain)?.into_iter())
                .map(|entry| entry.work)
                .collect();
            let revisions = corrections
                .plan(&works)
                .map_err(|problem| format!("{problem}\nNothing was changed."))?;
            let mut said = vec![format!(
                "{} corrections read. Each fits the list as it stands.",
                revisions.len()
            )];
            // Nothing is emptied without the file saying so, and
            // nothing is emptied without it being said here.
            for (number, revision) in (1..).zip(&revisions) {
                let emptied = revision.emptied();
                if !emptied.is_empty() {
                    said.push(format!(
                        "Correction {number} empties: {}.",
                        emptied.join("; ")
                    ));
                }
            }
            if let Some(page) = review {
                works_core::paths::write_new(&page, revise::review_page(&revisions).as_bytes())
                    .map_err(explain)?;
                said.push(format!("Wrote the review page to {}.", page.display()));
            }
            if apply {
                let changes: Vec<_> = (revisions.into_iter())
                    .map(|revision| (revision.work.id, revision.corrected))
                    .collect();
                db.revise(&changes, now).map_err(explain)?;
                said.push(format!("Corrected {} works.", changes.len()));
            } else {
                said.push("Nothing was changed. Pass --apply to make the corrections.".into());
            }
            Ok(said.join("\n"))
        }
        Command::Backup => Ok(match backup.map_err(explain)? {
            BackupOutcome::Written(path) => format!("Wrote {}.", path.display()),
            BackupOutcome::Unchanged => "Nothing has changed since the last backup.".into(),
            BackupOutcome::AlreadyToday => "Today's backup was already made.".into(),
            BackupOutcome::NothingToKeep => "The reading list is empty.".into(),
        }),
    }
}

fn main() -> ExitCode {
    let request = match parse(std::env::args_os().skip(1)) {
        Ok(request) => request,
        Err(problem) => {
            eprintln!("works-read-cli: {problem}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let data = match data_dir(request.data_dir, |name| std::env::var_os(name)) {
        Ok(dir) => dir,
        Err(problem) => {
            eprintln!("works-read-cli: {problem}");
            return ExitCode::from(2);
        }
    };
    // The data folder must exist before the limits are set, since a
    // folder that is not there cannot be named in them. `where` only
    // reports, and makes nothing.
    if !matches!(
        request.command,
        Command::Version
            | Command::Where
            | Command::CheckDocument { .. }
            | Command::CompareDocuments(..)
    ) && let Err(problem) = DataDir::open(&data)
    {
        eprintln!("works-read-cli: {}", explain(problem));
        return ExitCode::FAILURE;
    }
    let folders = writable(&request.command, &data);
    let folders: Vec<&Path> = folders.iter().map(PathBuf::as_path).collect();
    let limits = Limits::apply(&folders);

    let now = Timestamp::from_system(SystemTime::now());
    match run(request.command, &data, limits, now) {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("works-read-cli: {problem}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
