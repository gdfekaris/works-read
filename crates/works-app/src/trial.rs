//! Work that reaches the model, done off the window's thread: reading
//! the chosen files, preparing the photos on a confined thread, and
//! asking each model. Also the page that shows what the models read.
//!
//! Photos are bytes in memory here and nowhere else. They are dropped
//! when the work returns.

use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use adw::prelude::*;
use relm4::ComponentSender;
use works_core::intake::{ExtractError, Extraction, Extractor, MAX_PHOTOS, Photo};
use works_core::library::form::{Field, fields};
use works_core::mla::{Style, cite};
use works_core::{MODELS, Micros, Reserved, Usage, WorkType};
use works_keys::ApiKey;
use works_net::Client;
use works_net::extract::ClaudeExtractor;
use works_net::messages::{Claude, Effort};

use crate::app::{App, Msg};

/// A request the spending ceiling has let through, for one model.
#[derive(Debug)]
pub struct Asked {
    pub reserved: Reserved,
    pub model: &'static str,
}

/// What one model made of the photos.
#[derive(Debug)]
pub struct Answer {
    pub reserved: Reserved,
    pub model: &'static str,
    pub seconds: f64,
    pub outcome: Result<Extraction, ExtractError>,
}

/// The work stopped before any model was asked; the reservations come
/// back to be released.
#[derive(Debug)]
pub struct Stopped {
    pub why: String,
    pub asked: Vec<Asked>,
}

/// The bytes of one chosen file, refused without reading it all if it
/// is larger than a photo may be.
fn read(path: &PathBuf) -> Result<Vec<u8>, String> {
    let name = path
        .file_name()
        .map_or_else(|| "a file".to_owned(), |n| n.to_string_lossy().into_owned());
    let failed = |e: std::io::Error| format!("{name} could not be read ({e})");
    let file = std::fs::File::open(path).map_err(failed)?;
    let mut data = Vec::new();
    file.take(works_media::MAX_FILE_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(failed)?;
    if u64::try_from(data.len()).unwrap_or(u64::MAX) > works_media::MAX_FILE_BYTES {
        return Err(format!("{name} is too large to be a photo"));
    }
    Ok(data)
}

/// Decodes and re-encodes the files on a thread that can open no file
/// and use no socket, since a decoder is where a hostile file would
/// strike. The originals are dropped as soon as they are decoded.
fn prepare(files: Vec<(String, Vec<u8>)>) -> Result<Vec<Photo>, String> {
    let work = std::thread::spawn(move || {
        if let Err(why) = works_sandbox::confine_thread() {
            // The Flatpak sandbox still holds; say so and carry on.
            eprintln!("works-read: could not confine the photo thread: {why}");
        }
        files
            .into_iter()
            .map(|(name, data)| {
                works_media::prepare(&data)
                    .map(|prepared| Photo::new(prepared.jpeg))
                    .map_err(|why| format!("{name}: {why}"))
            })
            .collect::<Result<Vec<Photo>, String>>()
    });
    work.join()
        .unwrap_or_else(|_| Err("a photo could not be prepared".to_owned()))
}

/// Reads and prepares the chosen files.
pub fn photos(paths: &[PathBuf]) -> Result<Vec<Photo>, String> {
    if paths.is_empty() || paths.len() > MAX_PHOTOS {
        return Err(format!("choose between 1 and {MAX_PHOTOS} photos"));
    }
    let mut files = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        files.push((name, read(path)?));
    }
    prepare(files)
}

/// Asks each model in turn to read the photos of one book.
pub fn ask(
    key: &ApiKey,
    paths: &[PathBuf],
    asked: Vec<Asked>,
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<Answer>, Stopped> {
    let photos = match photos(paths) {
        Ok(photos) => photos,
        Err(why) => return Err(Stopped { why, asked }),
    };
    let client = Client::new();
    let mut answers = Vec::new();
    for Asked { reserved, model } in asked {
        let reader = ClaudeExtractor::new(Claude::new(&client, key), model, Effort::Medium);
        let started = Instant::now();
        let outcome = reader.extract(&photos, cancel);
        answers.push(Answer {
            reserved,
            model,
            seconds: started.elapsed().as_secs_f64(),
            outcome,
        });
    }
    Ok(answers)
}

/// Sends a few words to see that the key works.
pub fn test(
    key: &ApiKey,
    model: &'static str,
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<(String, Usage)>, ExtractError> {
    let client = Client::new();
    ClaudeExtractor::new(Claude::new(&client, key), model, Effort::Low).test(cancel)
}

fn label_of(model: &str) -> &str {
    MODELS
        .iter()
        .find(|(id, _)| *id == model)
        .map_or(model, |(_, label)| *label)
}

/// What one model read, as plain lines: the citation the entry would
/// have, then each field that was read.
pub fn lines(extraction: &Extraction) -> Vec<String> {
    let extracted = &extraction.extracted;
    let form = extracted.to_form();
    let mut lines = Vec::new();
    match form.to_details() {
        Ok(details) => lines.push(cite(&details, Style::Mla7).plain()),
        Err(why) => lines.push(format!("(not yet a whole entry: {why})")),
    }
    for field in fields(WorkType::Book) {
        let read = form.get(field);
        if !read.is_empty() {
            lines.push(format!("{}: {read}", field.label(WorkType::Book)));
        }
    }
    for person in &extracted.people {
        let mut name = person.family.to_string();
        for part in [&person.given, &person.suffix].into_iter().flatten() {
            name.push_str(", ");
            name.push_str(part.as_str());
        }
        lines.push(format!(
            "{}: {name}",
            crate::details::role_word(person.role)
        ));
    }
    if extracted.isbn_misread {
        lines.push("An ISBN was read but its check digit fails, so it was left out.".to_owned());
    }
    if extracted.is_empty() {
        lines.push("Nothing was read from the photos.".to_owned());
    }
    debug_assert!(fields(WorkType::Book).contains(&Field::Title));
    lines
}

/// One model's part of the report: its name, cost and time, and what it
/// read or why it could not.
pub fn section(
    model: &str,
    seconds: f64,
    outcome: &Result<Extraction, ExtractError>,
    cost: Option<Micros>,
) -> (String, Vec<String>) {
    let cost = cost.map_or_else(|| "cost not known".to_owned(), |cost| cost.to_string());
    let heading = format!("{} ({cost}, {seconds:.1} s)", label_of(model));
    let body = match outcome {
        Ok(extraction) => lines(extraction),
        Err(why) => vec![why.to_string()],
    };
    (heading, body)
}

/// The page shown while the models work.
pub fn working(photos: usize, sender: &ComponentSender<App>) -> gtk::Widget {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .build();
    column.append(
        &adw::Spinner::builder()
            .width_request(32)
            .height_request(32)
            .build(),
    );
    let photos = if photos == 1 {
        "1 photo".to_owned()
    } else {
        format!("{photos} photos")
    };
    column.append(&gtk::Label::new(Some(&format!(
        "Reading {photos} with each model. This can take a minute."
    ))));
    let stop = gtk::Button::builder()
        .label("Stop")
        .halign(gtk::Align::Center)
        .build();
    let s = sender.clone();
    stop.connect_clicked(move |_| s.input(Msg::TrialStop));
    column.append(&stop);
    column.upcast()
}

/// The page of what each model read. Everything a model said is shown
/// as plain text, never as markup.
pub fn report(sections: &[(String, Vec<String>)], sender: &ComponentSender<App>) -> gtk::Widget {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(18)
        .margin_bottom(24)
        .margin_start(18)
        .margin_end(18)
        .build();
    column.append(
        &gtk::Label::builder()
            .label(
                "What each model read from the same photos. Nothing was saved, and the \
                 photos have been dropped. Compare with the book in your hand.",
            )
            .wrap(true)
            .xalign(0.0)
            .css_classes(["dim-label"])
            .build(),
    );
    for (heading, body) in sections {
        let title = gtk::Label::builder()
            .use_markup(false)
            .xalign(0.0)
            .css_classes(["heading"])
            .build();
        title.set_label(heading);
        column.append(&title);
        let text = gtk::Label::builder()
            .use_markup(false)
            .wrap(true)
            .xalign(0.0)
            .selectable(true)
            .build();
        text.set_label(&body.join("\n"));
        column.append(&text);
    }
    let copy = gtk::Button::builder()
        .label("Copy the Report")
        .halign(gtk::Align::Start)
        .build();
    let s = sender.clone();
    copy.connect_clicked(move |_| s.input(Msg::TrialCopy));
    column.append(&copy);
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(
            &adw::Clamp::builder()
                .maximum_size(680)
                .child(&column)
                .build(),
        )
        .vexpand(true)
        .build()
        .upcast()
}

#[cfg(test)]
mod tests {
    use works_core::intake::{Extracted, Unusable};

    use super::*;

    const ANSWER: &str = r#"{"title": "Low Tide", "subtitle": null,
        "publisher": "Northlight Press", "city": "Lakeland", "year_published": "2019",
        "year_first_published": null, "edition": null, "volume": null, "series": null,
        "isbn": "978-0-306-40615-8",
        "people": [{"role": "author", "family_name": "Okafor", "given_names": "Ada",
                    "suffix": null}]}"#;

    fn extraction() -> Extraction {
        Extraction {
            extracted: Extracted::from_answer(ANSWER).unwrap(),
            attempts: Vec::new(),
        }
    }

    #[test]
    fn a_report_shows_the_citation_then_each_field_read() {
        let lines = lines(&extraction());
        assert_eq!(
            lines[0],
            "Okafor, Ada. Low Tide. Lakeland: Northlight, 2019. Print."
        );
        assert!(lines.contains(&"Title: Low Tide".to_owned()));
        assert!(lines.contains(&"Author: Okafor, Ada".to_owned()));
        assert!(lines.iter().any(|line| line.contains("check digit fails")));
        assert!(!lines.iter().any(|line| line.starts_with("Subtitle")));
    }

    #[test]
    fn a_section_names_the_model_its_cost_and_its_time() {
        let read = Ok(extraction());
        let (heading, body) = section("claude-haiku-5-5", 3.26, &read, Some(Micros(4_000)));
        assert_eq!(heading, "Claude Haiku 5.5 ($0.01, 3.3 s)");
        assert_eq!(body.len(), lines(&extraction()).len());
        let failed = Err(ExtractError::Unusable {
            why: Unusable::Declined,
            attempts: Vec::new(),
        });
        let (heading, body) = section("claude-haiku-5-5", 1.0, &failed, None);
        assert_eq!(heading, "Claude Haiku 5.5 (cost not known, 1.0 s)");
        assert_eq!(
            body,
            ["The photos could not be read: the model declined to read these photos."]
        );
        // A model the app does not list is shown by its own name.
        assert!(
            section("other", 1.0, &failed, None)
                .0
                .starts_with("other (")
        );
    }

    #[test]
    fn files_that_are_not_photos_stop_the_work_with_their_name() {
        let dir = std::env::temp_dir().join(format!("works-read-trial-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = dir.join("notes.txt");
        std::fs::write(&text, b"not a photo").unwrap();
        let why = photos(std::slice::from_ref(&text)).unwrap_err();
        assert_eq!(why, "notes.txt: this is not a JPEG, PNG, or WebP photo");
        let missing = dir.join("gone.jpg");
        assert!(
            photos(&[missing])
                .unwrap_err()
                .starts_with("gone.jpg could not be read")
        );
        assert!(photos(&[]).is_err());
        assert!(photos(&vec![text; MAX_PHOTOS + 1]).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
