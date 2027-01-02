//! The form for adding or correcting an entry. It only shows fields
//! and collects what is typed; which fields a kind of work has, and
//! whether what was typed is valid, is `works-core`'s to say.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use works_core::describe::Suggestion;
use works_core::intake::Photo;
use works_core::intake::draft::{Draft, Source};
use works_core::library::form::{Field, PersonEntry, ReadingForm, WorkForm, fields, usual_roles};
use works_core::{Format, Role, WorkType};

use crate::citation::CitationText;

/// Every text field the form can show, in the order shown. Which of
/// them a kind of work has is asked of the core.
const TEXT_FIELDS: &[Field] = &[
    Field::Title,
    Field::Subtitle,
    Field::PartOf,
    Field::Number,
    Field::Location,
    Field::Publisher,
    Field::PublisherShort,
    Field::City,
    Field::Published,
    Field::FirstPublished,
    Field::Accessed,
    Field::Edition,
    Field::Volume,
    Field::Series,
    Field::Medium,
    Field::Isbn,
    Field::Language,
    Field::PageCount,
    Field::Categories,
    Field::CiteAs,
];

const KIND_NAMES: &[(&str, WorkType)] = &[
    ("Book", WorkType::Book),
    ("Article", WorkType::Article),
    ("Essay", WorkType::Essay),
    ("Story", WorkType::Story),
    ("Poem", WorkType::Poem),
    ("Film", WorkType::Film),
    ("Performance", WorkType::Performance),
    ("Television", WorkType::Television),
    ("Recording", WorkType::Recording),
    ("Web page", WorkType::Web),
    ("Other", WorkType::Other),
];

const FORMAT_NAMES: &[(&str, Format)] = &[
    ("Print", Format::Print),
    ("E-book", Format::Ebook),
    ("Audiobook", Format::Audiobook),
];

const ROLE_NAMES: &[(&str, Role)] = &[
    ("Author", Role::Author),
    ("Editor", Role::Editor),
    ("Translator", Role::Translator),
    ("Illustrator", Role::Illustrator),
    ("Introduction by", Role::Introduction),
    ("Foreword by", Role::Foreword),
    ("Afterword by", Role::Afterword),
    ("Author of the book it is in", Role::BookAuthor),
    ("Narrator", Role::Narrator),
    ("Director", Role::Director),
    ("Performer", Role::Performer),
    ("Writer (comic)", Role::Writer),
    ("Artist (comic)", Role::Artist),
    ("Penciller", Role::Penciller),
    ("Inker", Role::Inker),
    ("Colorist", Role::Colorist),
    ("Letterer", Role::Letterer),
];

const RATING_NAMES: &[&str] = &["No rating", "★", "★★", "★★★", "★★★★", "★★★★★"];

/// A row to type one line into. Its label is shown as it is.
fn entry_row(label: &str, text: &str) -> adw::EntryRow {
    let row = adw::EntryRow::builder().use_markup(false).build();
    row.set_title(label);
    row.set_text(text);
    row
}

/// A box to type several lines into, with a caption above it.
fn notes_box(caption: &str, text: &str) -> (gtk::Box, gtk::TextView) {
    let view = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .top_margin(8)
        .bottom_margin(8)
        .left_margin(10)
        .right_margin(10)
        .height_request(72)
        .css_classes(["card"])
        .build();
    view.buffer().set_text(text);
    let holder = gtk::Box::new(gtk::Orientation::Vertical, 6);
    holder.append(
        &gtk::Label::builder()
            .label(caption)
            .xalign(0.0)
            .css_classes(["heading"])
            .build(),
    );
    holder.append(&view);
    (holder, view)
}

fn text_of(view: &gtk::TextView) -> String {
    let buffer = view.buffer();
    buffer
        .text(&buffer.start_iter(), &buffer.end_iter(), false)
        .into()
}

/// The widgets of one person on the form.
struct PersonRow {
    row: gtk::Box,
    role: gtk::DropDown,
    family: gtk::Entry,
    given: gtk::Entry,
    suffix: gtk::Entry,
}

fn person_row(person: &PersonEntry) -> (PersonRow, gtk::Button) {
    let names: Vec<&str> = ROLE_NAMES.iter().map(|(name, _)| *name).collect();
    let role = gtk::DropDown::from_strings(&names);
    let at = ROLE_NAMES
        .iter()
        .position(|(_, role)| *role == person.role)
        .and_then(|index| u32::try_from(index).ok());
    role.set_selected(at.unwrap_or(0));
    let entry = |hint: &str, text: &str, chars: i32, grow: bool| {
        gtk::Entry::builder()
            .placeholder_text(hint)
            .text(text)
            .width_chars(chars)
            .hexpand(grow)
            .build()
    };
    let family = entry("Family name, or the whole name", &person.family, 16, true);
    let given = entry("Given names", &person.given, 12, true);
    let suffix = entry("Jr.", &person.suffix, 4, false);
    role.set_tooltip_text(Some(
        "What this person did for the work. The citation puts each role where MLA has it.",
    ));
    family.set_tooltip_text(Some(
        "The family name. For a single name, a pen name written as one, or a group, \
         put the whole name here and leave the given names empty.",
    ));
    given.set_tooltip_text(Some(
        "Given names and initials, as printed on the title page.",
    ));
    suffix.set_tooltip_text(Some("A suffix after the name, such as Jr. or III."));
    let remove = gtk::Button::builder()
        .icon_name("list-remove-symbolic")
        .tooltip_text("Remove This Person")
        .css_classes(["flat"])
        .build();
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(6)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(8)
        .margin_end(8)
        .build();
    row.append(&role);
    row.append(&family);
    row.append(&given);
    row.append(&suffix);
    row.append(&remove);
    (
        PersonRow {
            row,
            role,
            family,
            given,
            suffix,
        },
        remove,
    )
}

/// The form on screen.
pub struct FormView {
    pub root: gtk::Widget,
    /// The form as it was opened, which carries through whatever the
    /// form does not show.
    opened: WorkForm,
    kind: adw::ComboRow,
    format: adw::ComboRow,
    text: Vec<(Field, adw::EntryRow)>,
    description: gtk::TextView,
    suggest: Suggest,
    work_notes: gtk::TextView,
    people: Rc<RefCell<Vec<PersonRow>>>,
    finished: adw::EntryRow,
    rating: adw::ComboRow,
    reading_notes: gtk::TextView,
    /// Where a problem with what was typed, or a warning, is said,
    /// with a button when the owner has something to decide.
    message: gtk::Box,
    message_text: gtk::Label,
    message_button: gtk::Button,
    /// The group the work's rows are in, and the row for its form.
    about: adw::PreferencesGroup,
    #[cfg(feature = "preview")]
    scrolled: gtk::ScrolledWindow,
}

/// The button that asks the model what the work is, and the place its
/// suggestion is shown for the owner to take or leave.
struct Suggest {
    root: gtk::Box,
    button: gtk::Button,
    /// What is happening, or why no suggestion came.
    status: gtk::Label,
    /// Where the key's passphrase, or a key, is typed when the model
    /// cannot be asked without one, so the form need not be left.
    key_box: gtk::Box,
    key_entry: gtk::PasswordEntry,
    key_button: gtk::Button,
    /// Whether what is typed there is the passphrase of a saved key.
    key_saved: Rc<Cell<bool>>,
    card: gtk::Box,
    description: gtk::Label,
    categories: gtk::Label,
    use_description: gtk::Button,
    use_categories: gtk::Button,
    /// The suggestion on show.
    held: Rc<RefCell<Suggestion>>,
    /// Whether an answer is awaited for this form.
    asking: Rc<Cell<bool>>,
}

/// A label for the model's words: plain text, wrapped, selectable.
fn suggested_text() -> gtk::Label {
    gtk::Label::builder()
        .use_markup(false)
        .wrap(true)
        .xalign(0.0)
        .selectable(true)
        .build()
}

impl Suggest {
    fn new() -> Self {
        let button = gtk::Button::builder()
            .label("Suggest Description and Categories")
            .halign(gtk::Align::Start)
            .tooltip_text(
                "Asks the model what this work is. Its title, people, year, and publisher \
                 are sent, with the names of your categories; never your notes. You choose \
                 what to use, and nothing is saved until you save.",
            )
            .build();
        let status = gtk::Label::builder()
            .use_markup(false)
            .wrap(true)
            .xalign(0.0)
            .css_classes(["dim-label"])
            .visible(false)
            .build();
        let key_entry = gtk::PasswordEntry::builder()
            .show_peek_icon(true)
            .hexpand(true)
            .build();
        let key_button = gtk::Button::builder()
            .css_classes(["suggested-action"])
            .build();
        let key_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(8)
            .visible(false)
            .build();
        key_box.append(&key_entry);
        key_box.append(&key_button);
        {
            // Enter in the box does what the button does.
            let button = key_button.clone();
            key_entry.connect_activate(move |_| button.emit_clicked());
        }
        let description = suggested_text();
        let categories = suggested_text();
        let use_description = gtk::Button::with_label("Use Description");
        let use_categories = gtk::Button::with_label("Use Categories");
        let dismiss = gtk::Button::with_label("Dismiss");
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        buttons.append(&use_description);
        buttons.append(&use_categories);
        buttons.append(&dismiss);
        let card = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .css_classes(["card", "suggestion"])
            .visible(false)
            .build();
        card.append(
            &gtk::Label::builder()
                .label("Suggested by the model")
                .xalign(0.0)
                .css_classes(["dim-label", "caption"])
                .build(),
        );
        card.append(&description);
        card.append(&categories);
        card.append(&buttons);
        {
            let card = card.clone();
            dismiss.connect_clicked(move |_| card.set_visible(false));
        }
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.append(&button);
        root.append(&status);
        root.append(&key_box);
        root.append(&card);
        Self {
            root,
            button,
            status,
            key_box,
            key_entry,
            key_button,
            key_saved: Rc::default(),
            card,
            description,
            categories,
            use_description,
            use_categories,
            held: Rc::default(),
            asking: Rc::default(),
        }
    }

    fn say(&self, text: &str) {
        self.status.set_label(text);
        self.status.set_visible(true);
    }
}

/// What the top of the form says and offers.
pub enum Purpose<'a> {
    /// A new entry.
    Add,
    /// Correcting an entry.
    Edit,
    /// Correcting an entry kept as written from the old list, whose
    /// wording there is shown above the form.
    Review { written: &'a str },
    /// A new entry drafted from photos of a book, which are shown above
    /// the form with what the owner should look at.
    FromPhotos {
        photos: &'a [Photo],
        draft: &'a Draft,
    },
}

/// The photos side by side, drawn from the bytes in memory. They live
/// as long as the form does and are written nowhere.
fn photo_strip(photos: &[Photo]) -> gtk::ScrolledWindow {
    let strip = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .build();
    for photo in photos {
        let bytes = gtk::glib::Bytes::from(photo.jpeg());
        // These are the app's own re-encoded JPEGs, so a failure here
        // would be a surprise; the form is still usable without one.
        if let Ok(texture) = gtk::gdk::Texture::from_bytes(&bytes) {
            let picture = gtk::Picture::for_paintable(&texture);
            picture.set_content_fit(gtk::ContentFit::Contain);
            picture.set_can_shrink(true);
            picture.set_height_request(320);
            picture.set_width_request(240);
            strip.append(&picture);
        }
    }
    gtk::ScrolledWindow::builder()
        .vscrollbar_policy(gtk::PolicyType::Never)
        .child(&strip)
        .build()
}

/// What the owner should look at in a draft: the notes, then each field
/// the photos and the catalog give differently. Everything is shown as
/// plain text.
fn draft_notes(draft: &Draft, kind: WorkType) -> gtk::Label {
    let mut lines: Vec<String> = draft.notes.clone();
    for difference in &draft.differences {
        lines.push(format!(
            "{}: the photos say \u{201c}{}\u{201d}; the catalog says \u{201c}{}\u{201d}.",
            difference.field.label(kind),
            difference.photo,
            difference.catalog
        ));
    }
    let label = gtk::Label::builder()
        .use_markup(false)
        .wrap(true)
        .xalign(0.0)
        .selectable(true)
        .build();
    label.set_label(&lines.join("\n"));
    label
}

/// A small note at the end of a row saying where its text came from.
/// It goes when the owner changes the text, which is then theirs.
fn mark(row: &adw::EntryRow, source: Source) {
    let note = gtk::Label::builder()
        .label(source.label())
        .css_classes(["dim-label", "caption"])
        .build();
    row.add_suffix(&note);
    row.connect_changed(move |_| note.set_visible(false));
}

impl FormView {
    /// Builds the form. `on_message_button` is called when the button
    /// on the form's message is pressed, which is how the owner
    /// answers a warning.
    pub fn new(
        purpose: &Purpose<'_>,
        work: &WorkForm,
        reading: &ReadingForm,
        on_message_button: impl Fn() + 'static,
    ) -> Self {
        let column = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(18)
            .margin_top(12)
            .margin_bottom(24)
            .margin_start(18)
            .margin_end(18)
            .build();

        // Shown at once, with no animation, so that a problem with
        // what was typed is never missed.
        let message_text = gtk::Label::builder()
            .use_markup(false)
            .wrap(true)
            .xalign(0.0)
            .hexpand(true)
            .build();
        let message_button = gtk::Button::new();
        message_button.set_valign(gtk::Align::Center);
        message_button.connect_clicked(move |_| on_message_button());
        let message = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(12)
            .css_classes(["form-message"])
            .visible(false)
            .build();
        message.append(&message_text);
        message.append(&message_button);

        if let Purpose::FromPhotos { photos, draft } = purpose {
            let seen = adw::PreferencesGroup::builder()
                .title("From the Photos")
                .description("Check each field against the book. Nothing is saved until you save, and the photos are dropped when this form closes.")
                .build();
            seen.add(&photo_strip(photos));
            let notes = draft_notes(draft, work.kind);
            notes.set_margin_top(12);
            seen.add(&notes);
            column.append(&seen);
        }

        if let Purpose::Review { written } = purpose {
            let old = adw::PreferencesGroup::builder()
                .title("As Written in the Old List")
                .description("Fill in the fields from this. Saving replaces it with the citation made from the fields.")
                .build();
            let text = CitationText::new();
            text.set(&works_core::mla::Citation::from_marked(written));
            text.set_margin_top(10);
            text.set_margin_bottom(10);
            text.set_margin_start(12);
            text.set_margin_end(12);
            let card = adw::Bin::builder()
                .child(&text)
                .css_classes(["card"])
                .build();
            old.add(&card);
            column.append(&old);
        }

        // What kind of thing it is decides which fields are shown.
        let about = adw::PreferencesGroup::builder().title("The Work").build();
        let kind_names: Vec<&str> = KIND_NAMES.iter().map(|(name, _)| *name).collect();
        let kind = adw::ComboRow::builder()
            .title("Kind")
            .model(&gtk::StringList::new(&kind_names))
            .build();
        let at = KIND_NAMES.iter().position(|(_, k)| *k == work.kind);
        kind.set_selected(at.and_then(|i| u32::try_from(i).ok()).unwrap_or(0));
        kind.set_tooltip_text(Some(
            "What sort of work this is. It decides which fields are shown below and how \
             the citation is laid out.",
        ));
        about.add(&kind);
        let format_names: Vec<&str> = FORMAT_NAMES.iter().map(|(name, _)| *name).collect();
        let format = adw::ComboRow::builder()
            .title("Form")
            .model(&gtk::StringList::new(&format_names))
            .build();
        let at = FORMAT_NAMES.iter().position(|(_, f)| *f == work.format);
        format.set_selected(at.and_then(|i| u32::try_from(i).ok()).unwrap_or(0));
        format.set_tooltip_text(Some(Field::Format.help(work.kind)));

        // The rows are put in the group, in the order the kind of work
        // has them, once the form is whole.
        let text: Vec<(Field, adw::EntryRow)> = TEXT_FIELDS
            .iter()
            .map(|field| {
                let row = entry_row(field.label(work.kind), work.get(*field));
                row.set_tooltip_text(Some(field.help(work.kind)));
                (*field, row)
            })
            .collect();
        if let Purpose::FromPhotos { draft, .. } = purpose {
            for (field, row) in &text {
                // The categories have a note of their own, below.
                if let Some(source) = draft.sources.get(field)
                    && *field != Field::Categories
                {
                    mark(row, *source);
                }
            }
        }
        // Where the categories came from when the model chose them,
        // until the owner changes them and they are the owner's.
        let categories_note = gtk::Label::builder()
            .label(Source::Model.label())
            .css_classes(["dim-label", "caption"])
            .visible(false)
            .build();
        if let Some((_, row)) = text.iter().find(|(field, _)| *field == Field::Categories) {
            row.add_suffix(&categories_note);
            let note = categories_note.clone();
            row.connect_changed(move |_| note.set_visible(false));
        }
        let drafted = |field| matches!(purpose, Purpose::FromPhotos { draft, .. } if draft.sources.contains_key(&field));
        categories_note.set_visible(drafted(Field::Categories));
        column.append(&about);

        // The people, in the order printed on the work.
        let people_group = adw::PreferencesGroup::builder()
            .title("People")
            .description("In the order printed on the work. For an organisation or a single name, leave the given names empty.")
            .build();
        if let Purpose::FromPhotos { draft, .. } = purpose
            && let Some(source) = draft.people
        {
            people_group.set_description(Some(&format!(
                "These names were {}. Check them, and their order, against the title page.",
                source.label()
            )));
        }
        let people_list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        let people: Rc<RefCell<Vec<PersonRow>>> = Rc::default();
        let add_person = {
            let (people, list) = (people.clone(), people_list.clone());
            Rc::new(move |person: &PersonEntry| {
                let (row, remove) = person_row(person);
                list.append(&row.row);
                let (people_for_remove, list_for_remove, widget) =
                    (people.clone(), list.clone(), row.row.clone());
                remove.connect_clicked(move |_| {
                    people_for_remove
                        .borrow_mut()
                        .retain(|person| person.row != widget);
                    // The list wraps each row in one of its own.
                    if let Some(wrapper) = widget.parent() {
                        list_for_remove.remove(&wrapper);
                    }
                });
                people.borrow_mut().push(row);
            })
        };
        for person in &work.people {
            add_person(person);
        }
        let another = gtk::Button::builder()
            .label("Add a Person")
            .halign(gtk::Align::Start)
            .margin_top(8)
            .build();
        {
            let (add_person, kind) = (add_person.clone(), kind.clone());
            another.connect_clicked(move |_| {
                let kind = KIND_NAMES
                    .get(kind.selected() as usize)
                    .map_or(WorkType::Book, |(_, kind)| *kind);
                add_person(&PersonEntry::new(usual_roles(kind)[0]));
            });
        }
        people_group.add(&people_list);
        people_group.add(&another);
        column.append(&people_group);

        let (description_box, description) = notes_box("Description", work.get(Field::Description));
        description.set_tooltip_text(Some(Field::Description.help(work.kind)));
        // Where the words came from when the model wrote them, until
        // the owner changes them and they are the owner's.
        let description_note = gtk::Label::builder()
            .label(Source::Model.label())
            .xalign(0.0)
            .css_classes(["dim-label", "caption"])
            .visible(drafted(Field::Description))
            .build();
        description_box.append(&description_note);
        {
            let note = description_note.clone();
            description
                .buffer()
                .connect_changed(move |_| note.set_visible(false));
        }
        let suggest = Suggest::new();
        {
            // Using a part of the suggestion puts it in its field, in
            // place of what was there, marked as the model's.
            let (held, view, note) = (
                suggest.held.clone(),
                description.clone(),
                description_note.clone(),
            );
            suggest.use_description.connect_clicked(move |button| {
                if let Some(text) = &held.borrow().description {
                    view.buffer().set_text(text.as_str());
                    note.set_visible(true);
                    button.set_sensitive(false);
                }
            });
            let (held, note) = (suggest.held.clone(), categories_note.clone());
            let row = text
                .iter()
                .find(|(field, _)| *field == Field::Categories)
                .map(|(_, row)| row.clone());
            suggest.use_categories.connect_clicked(move |button| {
                if let Some(row) = &row {
                    row.set_text(&held.borrow().categories_text());
                    note.set_visible(true);
                    button.set_sensitive(false);
                }
            });
        }
        description_box.append(&suggest.root);
        column.append(&description_box);
        let (work_notes_box, work_notes) = notes_box("Notes on the work", work.get(Field::Notes));
        column.append(&work_notes_box);

        // The reading: when it was finished, and what the owner made
        // of it.
        let read = adw::PreferencesGroup::builder()
            .title("This Reading")
            .build();
        let finished = entry_row(
            "Finished (a date, MM-DD-YYYY, or only the year)",
            &reading.finished,
        );
        finished.set_tooltip_text(Some(
            "The day you finished it, month first, as in 12-31-2026. Slashes work too. \
             Type the year alone when the day is not known. The entry is listed under \
             this year.",
        ));
        read.add(&finished);
        let rating = adw::ComboRow::builder()
            .title("Rating")
            .model(&gtk::StringList::new(RATING_NAMES))
            .build();
        rating.set_selected(u32::from(reading.rating.unwrap_or(0).min(5)));
        rating.set_tooltip_text(Some(
            "What you made of it, out of five. It is yours alone and is never printed \
             in a citation.",
        ));
        read.add(&rating);
        column.append(&read);
        let (reading_notes_box, reading_notes) = notes_box("Notes on this reading", &reading.notes);
        column.append(&reading_notes_box);

        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(
                &adw::Clamp::builder()
                    .maximum_size(750)
                    .child(&column)
                    .build(),
            )
            .vexpand(true)
            .build();
        let form = Self {
            root: gtk::Box::new(gtk::Orientation::Vertical, 0).upcast(),
            opened: work.clone(),
            kind,
            format,
            text,
            description,
            suggest,
            work_notes,
            people,
            finished,
            rating,
            reading_notes,
            message,
            message_text,
            message_button,
            about,
            #[cfg(feature = "preview")]
            scrolled: scrolled.clone(),
        };
        form.show_fields_for(work.kind);
        {
            // Choosing another kind shows that kind's fields. Nothing
            // typed is lost: a field out of sight keeps its text.
            let rows: Vec<(Field, adw::EntryRow)> = form.text.clone();
            let (format_row, about) = (form.format.clone(), form.about.clone());
            form.kind.connect_selected_notify(move |kind| {
                let kind = KIND_NAMES
                    .get(kind.selected() as usize)
                    .map_or(WorkType::Book, |(_, kind)| *kind);
                show_fields(&about, &rows, &format_row, kind);
            });
        }

        if let Some(root) = form.root.downcast_ref::<gtk::Box>() {
            root.append(&form.message);
            root.append(&scrolled);
        }
        form
    }

    fn show_fields_for(&self, kind: WorkType) {
        show_fields(&self.about, &self.text, &self.format, kind);
    }

    fn chosen_kind(&self) -> WorkType {
        KIND_NAMES
            .get(self.kind.selected() as usize)
            .map_or(WorkType::Book, |(_, kind)| *kind)
    }

    /// What has been typed.
    pub fn read(&self) -> (WorkForm, ReadingForm) {
        let mut work = self.opened.clone();
        work.kind = self.chosen_kind();
        work.format = FORMAT_NAMES
            .get(self.format.selected() as usize)
            .map_or(Format::Print, |(_, format)| *format);
        for (field, row) in &self.text {
            work.set(*field, &row.text());
        }
        work.set(Field::Description, &text_of(&self.description));
        work.set(Field::Notes, &text_of(&self.work_notes));
        work.people = self
            .people
            .borrow()
            .iter()
            .map(|person| PersonEntry {
                role: ROLE_NAMES
                    .get(person.role.selected() as usize)
                    .map_or(Role::Author, |(_, role)| *role),
                family: person.family.text().into(),
                given: person.given.text().into(),
                suffix: person.suffix.text().into(),
            })
            .collect();
        let reading = ReadingForm {
            finished: self.finished.text().into(),
            rating: u8::try_from(self.rating.selected())
                .ok()
                .filter(|stars| *stars > 0),
            notes: text_of(&self.reading_notes),
        };
        (work, reading)
    }

    /// What to do when the owner asks for a suggestion.
    pub fn on_suggest(&self, asked: impl Fn() + 'static) {
        self.suggest.button.connect_clicked(move |_| asked());
    }

    /// What to do with what the owner types when the key is needed:
    /// the text, and whether it is the passphrase of a saved key
    /// (otherwise it is a key). The box is emptied as it is taken.
    pub fn on_key(&self, typed: impl Fn(String, bool) + 'static) {
        let (entry, saved) = (
            self.suggest.key_entry.clone(),
            self.suggest.key_saved.clone(),
        );
        self.suggest.key_button.connect_clicked(move |_| {
            let text = entry.text().to_string();
            entry.set_text("");
            typed(text, saved.get());
        });
    }

    /// Asks for the saved key's passphrase, or for a key if none is
    /// saved, here on the form, with `why` said above the box.
    pub fn need_key(&self, saved: bool, why: &str) {
        let suggest = &self.suggest;
        suggest.asking.set(false);
        suggest.button.set_sensitive(true);
        suggest.key_saved.set(saved);
        suggest.key_entry.set_text("");
        suggest.key_button.set_label(if saved {
            "Unlock and Ask"
        } else {
            "Use and Ask"
        });
        suggest.say(why);
        suggest.key_box.set_visible(true);
        suggest.key_entry.grab_focus();
    }

    /// Shows that the key is being unlocked, which takes a moment.
    pub fn unlocking(&self) {
        self.suggest.asking.set(true);
        self.suggest.button.set_sensitive(false);
        self.suggest.key_box.set_visible(false);
        self.suggest.say("Unlocking the key\u{2026}");
    }

    /// The key is unlocked and the model can now be asked.
    pub fn unlocked(&self) {
        self.suggest.asking.set(false);
        self.suggest.button.set_sensitive(true);
        self.suggest.status.set_visible(false);
    }

    /// Whether an answer, or the key, is awaited for this form.
    pub fn is_asking(&self) -> bool {
        self.suggest.asking.get()
    }

    /// Shows that the model has been asked and the answer is awaited.
    pub fn asking(&self) {
        self.suggest.asking.set(true);
        self.suggest.button.set_sensitive(false);
        self.suggest.card.set_visible(false);
        self.suggest.key_box.set_visible(false);
        self.suggest.say("Asking the model\u{2026}");
    }

    /// Shows what the model suggests, for the owner to take or leave.
    /// Nothing on the form is changed by this.
    pub fn suggested(&self, suggestion: &Suggestion) {
        let suggest = &self.suggest;
        suggest.asking.set(false);
        suggest.button.set_sensitive(true);
        suggest.status.set_visible(false);
        if suggestion.description_too_long {
            suggest.say(
                "The model's description was longer than a description may be, so it is not shown.",
            );
        }
        if suggestion.is_empty() {
            if !suggestion.description_too_long {
                suggest.say(
                    "The model did not recognise this work well enough to describe it. \
                     Filling in more of the form, such as the author or the year, may help.",
                );
            }
            return suggest.card.set_visible(false);
        }
        match &suggestion.description {
            Some(text) => suggest.description.set_label(text.as_str()),
            None => suggest.description.set_label("No description."),
        }
        if suggestion.categories.is_empty() {
            suggest.categories.set_label("No categories.");
        } else {
            suggest
                .categories
                .set_label(&format!("Categories: {}", suggestion.categories_text()));
        }
        suggest
            .use_description
            .set_sensitive(suggestion.description.is_some());
        suggest
            .use_categories
            .set_sensitive(!suggestion.categories.is_empty());
        suggest.held.replace(suggestion.clone());
        suggest.card.set_visible(true);
    }

    /// Says why no suggestion came.
    pub fn not_suggested(&self, why: &str) {
        self.suggest.asking.set(false);
        self.suggest.button.set_sensitive(true);
        self.suggest.say(why);
    }

    /// Development only: presses both of the suggestion's buttons.
    #[cfg(feature = "preview")]
    pub fn use_suggestion(&self) {
        self.suggest.use_description.emit_clicked();
        self.suggest.use_categories.emit_clicked();
    }

    /// Development only: shows the end of the form.
    #[cfg(feature = "preview")]
    pub fn scroll_to_end(&self) {
        let adjustment = self.scrolled.vadjustment();
        adjustment.set_value(adjustment.upper());
    }

    /// Says something at the top of the form, with a button if the
    /// owner has something to decide.
    pub fn say(&self, text: &str, button: Option<&str>) {
        self.message_text.set_label(text);
        self.message_button.set_visible(button.is_some());
        if let Some(label) = button {
            self.message_button.set_label(label);
        }
        self.message.set_visible(true);
    }
}

/// Puts the rows a kind of work has into the group, in that kind's
/// order and under that kind's names for them. A field the kind does
/// not have is still shown, after the others, if it holds something:
/// nothing recorded is ever out of reach.
fn show_fields(
    about: &adw::PreferencesGroup,
    rows: &[(Field, adw::EntryRow)],
    format: &adw::ComboRow,
    kind: WorkType,
) {
    for (_, row) in rows {
        if row.parent().is_some() {
            about.remove(row);
        }
    }
    if format.parent().is_some() {
        about.remove(format);
    }
    let shown = fields(kind);
    for field in &shown {
        if *field == Field::Format {
            about.add(format);
        } else if let Some((_, row)) = rows.iter().find(|(f, _)| f == field) {
            row.set_title(field.label(kind));
            row.set_tooltip_text(Some(field.help(kind)));
            about.add(row);
        }
    }
    for (field, row) in rows {
        if !shown.contains(field) && !row.text().is_empty() {
            row.set_title(field.label(kind));
            row.set_tooltip_text(Some(field.help(kind)));
            about.add(row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_form_and_role_can_be_chosen() {
        for kind in WorkType::ALL {
            assert_eq!(
                KIND_NAMES.iter().filter(|(_, k)| k == kind).count(),
                1,
                "{kind}"
            );
        }
        for format in Format::ALL {
            assert_eq!(FORMAT_NAMES.iter().filter(|(_, f)| f == format).count(), 1);
        }
        for role in Role::ALL {
            assert_eq!(
                ROLE_NAMES.iter().filter(|(_, r)| r == role).count(),
                1,
                "{role}"
            );
        }
        assert_eq!(RATING_NAMES.len(), 6);
    }

    #[test]
    fn every_text_field_of_every_kind_has_a_row() {
        for kind in WorkType::ALL {
            for field in fields(*kind) {
                let has_row = TEXT_FIELDS.contains(&field);
                // The form of a book, the description, and the notes
                // have widgets of their own.
                assert!(
                    has_row || matches!(field, Field::Format | Field::Description | Field::Notes),
                    "{kind}: {field:?}"
                );
            }
        }
    }
}
