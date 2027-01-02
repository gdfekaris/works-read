//! One entry laid out for reading: its citation, what is recorded
//! about the work, each time it was read, and for an entry that came
//! from the old document its wording there.

use adw::prelude::*;
use works_core::library::form::month_day_year;
use works_core::mla::{Style, cite};
use works_core::{Entry, PersonName, Reading, Role};

use crate::citation::CitationText;

/// A row naming a field and giving its value. Both are shown as text,
/// never read as markup, and the value can be selected and copied.
fn field(name: &str, value: &str) -> adw::ActionRow {
    // Markup is switched off first and the text given after, in two
    // steps: given together, the text could be read as markup before
    // the switch took hold.
    let row = adw::ActionRow::builder()
        .use_markup(false)
        .subtitle_selectable(true)
        .css_classes(["property"])
        .build();
    row.set_title(name);
    row.set_subtitle(value);
    row
}

fn group(title: &str) -> adw::PreferencesGroup {
    adw::PreferencesGroup::builder().title(title).build()
}

/// A name as it is said: given name first.
pub fn name(name: &PersonName) -> String {
    match name {
        PersonName::Personal {
            family,
            given,
            suffix,
        } => {
            let mut text = match given {
                Some(given) => format!("{given} {family}"),
                None => family.to_string(),
            };
            if let Some(suffix) = suffix {
                text.push_str(", ");
                text.push_str(suffix.as_str());
            }
            text
        }
        PersonName::Literal(name) => name.to_string(),
    }
}

/// What a role is called beside a name.
pub fn role_word(role: Role) -> &'static str {
    match role {
        Role::Author => "Author",
        Role::Editor => "Editor",
        Role::Translator => "Translator",
        Role::BookAuthor => "Author of the book",
        Role::Illustrator => "Illustrator",
        Role::Narrator => "Narrator",
        Role::Introduction => "Introduction",
        Role::Foreword => "Foreword",
        Role::Afterword => "Afterword",
        Role::Director => "Director",
        Role::Performer => "Performer",
        Role::Writer => "Writer",
        Role::Artist => "Artist",
        Role::Penciller => "Penciller",
        Role::Inker => "Inker",
        Role::Colorist => "Colorist",
        Role::Letterer => "Letterer",
    }
}

/// When a reading was finished, as exactly as is known.
pub fn finished(reading: &Reading) -> String {
    match reading.details.finished_on {
        Some(day) => month_day_year(day),
        None => reading.details.year_read.to_string(),
    }
}

/// The filled stars of a rating out of five.
fn stars(rating: u8) -> String {
    let filled = usize::from(rating.min(5));
    format!("{}{}", "★".repeat(filled), "☆".repeat(5 - filled))
}

/// The page for one entry. `readings` are every reading of the work
/// still on the list, the selected one among them; `original` is the
/// entry's wording in the document it was imported from, if it was.
/// `show_person` is told when a credited name is pressed, to show
/// everything else that credits them.
pub fn page(
    entry: &Entry,
    readings: &[&Reading],
    original: Option<&str>,
    show_person: impl Fn(PersonName) + Clone + 'static,
) -> gtk::Widget {
    let work = &entry.work.details;
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(18)
        .margin_bottom(24)
        .margin_start(18)
        .margin_end(18)
        .css_classes(["details"])
        .build();

    let citation = CitationText::new();
    citation.add_css_class("details-citation");
    citation.set(&cite(work, Style::Mla7));
    column.append(&citation);

    if let Some(description) = &work.description {
        column.append(
            &gtk::Label::builder()
                .label(description.as_str())
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .xalign(0.0)
                .selectable(true)
                .css_classes(["details-description"])
                .build(),
        );
    }

    if work.needs_review {
        let note = adw::Banner::builder().use_markup(false).build();
        note.set_title("Kept as written in the old list. It needs review.");
        note.set_revealed(true);
        column.append(&note);
    }

    let read = group(if readings.len() == 1 {
        "Read"
    } else {
        "Read More Than Once"
    });
    for reading in readings {
        let mut said = Vec::new();
        if let Some(rating) = reading.details.rating {
            said.push(stars(rating.get()));
        }
        if let Some(notes) = &reading.details.notes {
            said.push(notes.to_string());
        }
        let row = field(&finished(reading), &said.join("\n"));
        if reading.id == entry.reading.id && readings.len() > 1 {
            row.add_suffix(
                &gtk::Label::builder()
                    .label("this entry")
                    .css_classes(["dim-label"])
                    .build(),
            );
        }
        read.add(&row);
    }
    column.append(&read);

    let about = group("The Work");
    about.add(&field("Kind", work.work_type.as_str()));
    about.add(&field("Title", work.title.as_str()));
    let text = [
        ("Subtitle", &work.subtitle),
        ("Part of", &work.container_title),
        ("Number", &work.container_number),
        ("Pages or place", &work.location),
        ("Publisher, as printed", &work.publisher),
        ("Publisher, as cited", &work.publisher_short),
        ("City", &work.publication_city),
        ("Edition", &work.edition_statement),
        ("Volume", &work.volume),
        ("Series", &work.series),
        ("Medium", &work.medium),
        ("Language", &work.language),
    ];
    for (label, value) in text {
        if let Some(value) = value {
            about.add(&field(label, value.as_str()));
        }
    }
    if let Some(date) = work.publication_date {
        about.add(&field("Published", &date.to_string()));
    }
    if let Some(first) = &work.original_publication {
        about.add(&field("First published", first.as_str()));
    }
    if let Some(day) = work.accessed_on {
        about.add(&field("Accessed", &day.to_string()));
    }
    about.add(&field("Form", work.format.as_str()));
    if let Some(isbn) = &work.isbn13 {
        about.add(&field("ISBN", isbn.as_str()));
    }
    if let Some(pages) = work.page_count {
        about.add(&field("Pages", &pages.to_string()));
    }
    if !work.categories.is_empty() {
        let names: Vec<&str> = work.categories.iter().map(|c| c.as_str()).collect();
        about.add(&field("Categories", &names.join(", ")));
    }
    if let Some(notes) = &work.notes {
        about.add(&field("Notes", notes.as_str()));
    }
    column.append(&about);

    if !work.contributors.is_empty() {
        let people = group("People");
        for contributor in &work.contributors {
            let row = field(role_word(contributor.role), &name(&contributor.name));
            row.set_activatable(true);
            row.set_tooltip_text(Some("Show Everything That Credits This Person"));
            row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
            let (person, show) = (contributor.name.clone(), show_person.clone());
            row.connect_activated(move |_| show(person.clone()));
            people.add(&row);
        }
        column.append(&people);
    }

    // The wording in the old document is kept for good, but it is not
    // part of the entry as it now stands, so it waits behind a row the
    // owner opens.
    if let Some(original) = original {
        let row = adw::ExpanderRow::builder().use_markup(false).build();
        row.set_title("In the Old List");
        row.add_row(&field("As written", original));
        let old = adw::PreferencesGroup::new();
        old.add(&row);
        column.append(&old);
    }

    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(
            &adw::Clamp::builder()
                .maximum_size(700)
                .child(&column)
                .build(),
        )
        .vexpand(true)
        .build()
        .upcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rating_is_shown_as_stars_out_of_five() {
        assert_eq!(stars(1), "★☆☆☆☆");
        assert_eq!(stars(5), "★★★★★");
        assert_eq!(stars(9), "★★★★★");
    }

    #[test]
    fn a_name_is_shown_in_reading_order() {
        let line = |text: &str| works_core::Line::new(text).unwrap();
        let junior = PersonName::Personal {
            family: line("Hale"),
            given: Some(line("Tom")),
            suffix: Some(line("Jr.")),
        };
        assert_eq!(name(&junior), "Tom Hale, Jr.");
        assert_eq!(
            name(&PersonName::Literal(line("Harbor Society"))),
            "Harbor Society"
        );
        for role in Role::ALL {
            assert!(!role_word(*role).is_empty());
        }
    }
}
