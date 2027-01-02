//! The window: the list on one side, the selected entry on the other.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, SystemTime};

use adw::prelude::*;
use gtk::{gdk, glib};
use relm4::{ComponentParts, ComponentSender, SimpleComponent};
use works_core::intake::Photo;
use works_core::intake::draft::Looked;
use works_core::library::form::{Field, ReadingForm, WorkForm, name_from_text};
use works_core::library::view::{self, Grouping, Options, Order};
use works_core::mla::{Citation, Style, cite, clipboard_html, clipboard_text};
use works_core::paths::DataDir;
use works_core::{
    CategoryId, Database, Entry, Line, PersonId, ReadingId, Timestamp, WorkId, WorkType, Year,
};
use works_keys::{ApiKey, KdfParams, Passphrase, Session};
use works_sandbox::Enforced;

use crate::chosen_page;
use crate::citation::CitationText;
use crate::details;
use crate::export_page::{self, Choice, FileKind};
use crate::filters::{self, Filter, Filters};
use crate::form::{FormView, Purpose};
use crate::key_page::{self, Held};
use crate::list::{List, Row};
use crate::pages;
use crate::trial::{self, Answer, Asked, Read, Stopped};

/// Which of the limits the app puts on itself at startup the kernel
/// enforces. The Flatpak sandbox holds either way; these are a second
/// wall, and the owner is told when part of it is missing.
pub struct Protections {
    pub files: Enforced,
    pub sockets: bool,
}

impl Protections {
    /// What is missing, for the notice; empty when everything holds.
    fn missing(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        match self.files {
            Enforced::Fully => {}
            // Kernels before Landlock ABI 4 limit files but not ports.
            Enforced::Partly => missing.push("the limit on network ports"),
            Enforced::Not => missing.push("the limits on changing files and on network ports"),
        }
        if !self.sockets {
            missing.push("the filter on kinds of network connection");
        }
        missing
    }

    /// The notice to show, or none when everything holds.
    fn notice(&self) -> Option<String> {
        let missing = self.missing();
        (!missing.is_empty()).then(|| {
            format!(
                "This system does not support some of the app's own protections: {}. \
                 The Flatpak sandbox still applies.",
                missing.join(" and ")
            )
        })
    }
}

/// Whether the app found what it needs to begin.
pub enum Start {
    /// The data folder is there and the app's alone.
    Ready(DataDir),
    /// The data folder could not be made or protected; the text says why
    /// and what to try.
    NoDataFolder(String),
}

/// `problem` in full for the owner: what went wrong and, when there is
/// one, what to try.
pub fn explain(problem: &works_core::Error) -> String {
    match problem.next_step() {
        Some(step) => format!("{problem} {step}"),
        None => problem.to_string(),
    }
}

/// What the window is started with.
pub struct Init {
    pub protections: Protections,
    pub start: Start,
    /// Where the owner's choice of a light or dark window is kept.
    pub appearance_file: std::path::PathBuf,
}

/// Something the owner did, or that follows from it.
#[derive(Debug)]
pub enum Msg {
    Search(String),
    /// The owner chose a light or dark window, or the desktop's.
    Appearance(works_core::Appearance),
    GroupBy(Grouping),
    OrderBy(Order),
    /// Show one year only, or every year.
    Filter(Filter),
    Selected(Option<ReadingId>),
    /// The entry's page was left, on a narrow window.
    Closed,
    CopySelected,
    /// Copy the citations gathered on the page for them.
    ChosenCopy,
    ChosenRemove(WorkId),
    ChosenClear,
    /// Put the gathered citations in alphabetical order.
    ChosenSort,
    /// Gather every entry the list shows.
    ChosenAddShown,
    DeleteSelected,
    Restore(ReadingId),
    ShowTrash,
    EmptyTrash,
    About,
    /// Open the form for a new entry.
    Add,
    /// Open the form on the selected entry.
    Edit,
    FormSave,
    /// Clear an entry's review mark and keep its wording as it is.
    FormKeepAsWritten,
    FormCancel,
    /// The button on the form's message: add a reading of the work
    /// already on the list, in place of a second copy of it.
    FormAddReading,
    /// Open one of the pages for keeping the list in order.
    ShowPage(Page),
    ClosePage,
    /// The short form typed for a publisher; empty clears it.
    SetPublisherShort(Line, String),
    RenamePerson(PersonId, String),
    RenameCategory(CategoryId, String),
    RemoveCategory(CategoryId),
    /// Something typed on the key page was not usable; the text says
    /// what.
    KeyRefused(&'static str),
    /// Save the key under the passphrase, and use it.
    KeySave(ApiKey, Passphrase),
    /// Use the key without saving it.
    KeyUse(ApiKey),
    /// Open the saved key with the passphrase.
    KeyUnlock(Passphrase),
    /// Locking or unlocking finished: the key, or why not.
    KeyDone(Result<ApiKey, String>),
    /// Forget the key held in memory.
    KeyLock,
    /// Delete the saved key.
    KeyRemove,
    /// The monthly ceiling, in US cents.
    SetCeiling(u32),
    /// Time has passed: forget the key if it has gone unused.
    Tick,
    /// The model for reading photos, one of the app's list.
    SetModel(&'static str),
    /// Send a few words to see that the key works.
    KeyTest,
    KeyTested(
        works_core::Reserved,
        Result<Vec<(String, works_core::Usage)>, works_core::intake::ExtractError>,
    ),
    /// Ask for the photos of a book to add.
    IntakeChoose,
    IntakeChosen(Vec<PathBuf>),
    /// The model has read the photos, or could not.
    IntakeRead(works_core::Reserved, Result<Read, String>),
    /// The catalog has answered, or could not be asked.
    IntakeLooked(
        works_core::Isbn13,
        Result<Option<works_core::intake::draft::CatalogRecord>, String>,
    ),
    /// Ask the model what the work on the open form is.
    FormSuggest,
    /// The passphrase typed on the form, to unlock the saved key and
    /// then ask.
    FormUnlock(Passphrase),
    /// A key typed on the form, to use without saving and then ask.
    FormUseKey(ApiKey),
    /// What was typed on the form for the key cannot be one.
    FormKeyRefused(bool, &'static str),
    /// The model has answered that, for a draft or for the open form,
    /// or could not.
    Described(
        works_core::Reserved,
        Result<works_core::describe::Described, works_core::intake::ExtractError>,
    ),
    /// Ask for the photos of one book to try the models on.
    TrialChoose,
    TrialChosen(Vec<PathBuf>),
    TrialDone(Result<Vec<Answer>, Stopped>),
    /// Stop waiting for the models.
    TrialStop,
    TrialCopy,
    /// What to write was chosen; ask where.
    ExportChosen(Choice),
    /// Where to write was chosen.
    ExportTo(Choice, gtk::gio::File),
    /// Development only: choose by place in a menu or in the list.
    #[cfg(feature = "preview")]
    PreviewGroup(usize),
    #[cfg(feature = "preview")]
    PreviewOrder(usize),
    #[cfg(feature = "preview")]
    PreviewSelect(usize),
    /// The list narrowed to whoever is first credited on the Nth
    /// entry shown.
    #[cfg(feature = "preview")]
    PreviewPerson(usize),
    #[cfg(feature = "preview")]
    PreviewFormEnd,
    #[cfg(feature = "preview")]
    PreviewDraft(Vec<PathBuf>),
    /// The open form asking for a key, or with `true` a passphrase.
    #[cfg(feature = "preview")]
    PreviewNeedKey(bool),
    /// A made-up suggestion on the open form; `true` also uses it.
    #[cfg(feature = "preview")]
    PreviewSuggested(bool),
}

/// What to do with a passphrase or a key typed on the form: it is
/// checked for shape here, so that a message only ever carries it in
/// its guarded type.
fn form_key(sender: &ComponentSender<App>) -> impl Fn(String, bool) + 'static {
    let sender = sender.clone();
    move |text, saved| {
        sender.input(if saved {
            match Passphrase::new(text) {
                Some(passphrase) => Msg::FormUnlock(passphrase),
                None => Msg::FormKeyRefused(true, "Type the key's passphrase."),
            }
        } else {
            match ApiKey::new(text) {
                Some(key) => Msg::FormUseKey(key),
                None => Msg::FormKeyRefused(false, "That is not an API key."),
            }
        });
    }
}

/// What the form says when the model cannot be asked without the key.
const NEEDS_PASSPHRASE: &str = "The API key is locked. Type its passphrase to ask.";
const NEEDS_KEY: &str = "No API key is in use. Paste one here to use it, unsaved, until the app \
    closes or 15 minutes pass without use. To save a key, use API Key in the main menu.";

/// A page that takes the entry's pane while the owner keeps something
/// in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Publishers,
    People,
    Categories,
    Export,
    /// Citations gathered from the list, to copy together.
    Chosen,
    /// The API key and the month's spending.
    Key,
    /// The models at work on photos, then what each read.
    Trial,
}

/// What each choice of grouping and order is called in the menus, in
/// the order offered.
const GROUPINGS: &[(&str, Grouping)] = &[
    ("Year read", Grouping::Year),
    ("Kind of work", Grouping::Kind),
    ("Category", Grouping::Category),
    ("No headings", Grouping::None),
];
const ORDERS: &[(&str, Order)] = &[
    ("As read", Order::AsRead),
    ("Author", Order::Author),
    ("Title", Order::Title),
    ("Date published", Order::Published),
    ("Date added", Order::Added),
];

pub struct App {
    db: Option<Database>,
    appearance_file: std::path::PathBuf,
    /// Every entry on the list, in the database's order.
    entries: Vec<Entry>,
    /// For an entry imported from the old document, its wording there.
    originals: BTreeMap<ReadingId, String>,
    options: Options,
    selected: Option<ReadingId>,
    /// The works whose citations are gathered to copy together, in the
    /// order chosen. Kept until cleared or the app is closed.
    chosen: Vec<WorkId>,
    window: adw::ApplicationWindow,
    list: List,
    split: adw::NavigationSplitView,
    /// Holds the selected entry's page.
    entry_page: adw::Bin,
    entry_buttons: gtk::Box,
    /// "list", or one of the pages that stand in for it.
    stack: gtk::Stack,
    nothing_found: adw::StatusPage,
    title: adw::WindowTitle,
    filters: Filters,
    /// Above the list while it is narrowed to one person: who, and
    /// what the list holds of theirs.
    person_strip: gtk::Box,
    person_name: gtk::Label,
    person_summary: gtk::Label,
    /// For the entry's page, which is built where no sender is passed.
    input: relm4::Sender<Msg>,
    /// On the page that stands in for an empty list, while filters
    /// are what emptied it.
    clear_filters: gtk::Button,
    toasts: adw::ToastOverlay,
    /// The trash's window while it is open, and the rows in it.
    trash: Option<(adw::Dialog, gtk::ListBox)>,
    /// The form while it is open.
    form: Option<OpenForm>,
    /// The buttons shown above the form in place of the entry's own.
    form_buttons: gtk::Box,
    keep_button: gtk::Button,
    /// The page open in the entry's pane, if one is.
    page: Option<Page>,
    done_button: gtk::Button,
    /// The API key while the app holds it.
    session: Session,
    /// Where a saved key is kept; nothing without a data folder.
    key_file: Option<PathBuf>,
    /// The key is being locked or unlocked on another thread.
    key_busy: bool,
    /// Set to stop the request to the model that is under way.
    cancel: Arc<AtomicBool>,
    /// What the models last read, as text, for copying.
    trial_report: String,
    /// A book whose photos have been read and whose edition is being
    /// looked up: the photos and what was read from them.
    intake: Option<(Vec<Photo>, works_core::intake::Extracted)>,
    /// Who is waiting for the model to say what a work is. One such
    /// request is made at a time.
    describing: Option<Describing>,
    /// The open form is waiting for the key to be unlocked, to ask the
    /// model once it is.
    suggest_when_unlocked: bool,
}

/// Who a suggested description and categories are for.
enum Describing {
    /// A draft from photos, which opens once the answer is in: the
    /// photos and the draft so far.
    Draft(Vec<Photo>, works_core::intake::draft::Draft),
    /// The form on screen.
    Form,
}

/// The form on screen and what it is for.
struct OpenForm {
    view: FormView,
    /// The entry being corrected; nothing for a new entry.
    editing: Option<ReadingId>,
    /// A work already on the list that the new entry looks like. Set
    /// when the owner has been warned, so that saving again adds the
    /// entry all the same.
    looks_like: Option<WorkId>,
}

fn now() -> Timestamp {
    Timestamp::from_system(SystemTime::now())
}

/// A page that stands where the list would: a picture, a few words,
/// and a sentence. The sentence may hold a path or a system message,
/// so it is shown as it is, never read as markup.
fn status(icon: &str, title: &str, description: &str) -> adw::StatusPage {
    adw::StatusPage::builder()
        .icon_name(icon)
        .title(title)
        .description(glib::markup_escape_text(description))
        .vexpand(true)
        .build()
}

/// A passing message whose text is shown as it is. Markup is switched
/// off first and the text given after: given together, the text could
/// be read as markup before the switch took hold.
fn plain_toast(text: &str) -> adw::Toast {
    let toast = adw::Toast::builder().use_markup(false).build();
    toast.set_title(text);
    toast
}

/// A labelled choice for the view menu.
fn choice(label: &str, names: &[&str]) -> (gtk::Box, gtk::DropDown) {
    let drop = gtk::DropDown::from_strings(names);
    drop.set_hexpand(true);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(
        &gtk::Label::builder()
            .label(label)
            .xalign(0.0)
            .width_chars(9)
            .build(),
    );
    row.append(&drop);
    (row, drop)
}

impl App {
    fn say(&self, text: &str) {
        self.toasts.add_toast(plain_toast(text));
    }

    fn problem(&self, problem: &works_core::Error) {
        self.say(&explain(problem));
    }

    /// Reads the list again from the database.
    fn load(&mut self) {
        let Some(db) = &self.db else { return };
        match db.entries() {
            Ok(entries) => self.entries = entries,
            Err(problem) => self.problem(&problem),
        }
    }

    /// The entries shown, in the order shown.
    fn shown(&self) -> Vec<&Entry> {
        view::view(&self.entries, &self.options)
            .into_iter()
            .flat_map(|section| section.rows)
            .filter_map(|row| self.entries.get(row))
            .collect()
    }

    /// The citations gathered to copy, each with its work.
    fn chosen_citations(&self) -> Vec<(WorkId, Citation)> {
        view::chosen(&self.entries, &self.chosen)
            .into_iter()
            .map(|entry| (entry.work.id, cite(&entry.work.details, Style::Mla7)))
            .collect()
    }

    /// Adds a work to those gathered, unless it is there already.
    fn choose(&mut self, work: WorkId) -> bool {
        let new = !self.chosen.contains(&work);
        if new {
            self.chosen.push(work);
        }
        new
    }

    /// Draws the page of gathered citations again, if it is open.
    fn refresh_chosen(&mut self, sender: &ComponentSender<Self>) {
        // A work deleted since it was chosen is forgotten here.
        self.chosen = self
            .chosen_citations()
            .into_iter()
            .map(|(work, _)| work)
            .collect();
        // Only its content is set: on a narrow window the page may be
        // out of sight behind the list, and should stay there.
        if self.page == Some(Page::Chosen) {
            let page = chosen_page::page(&self.chosen_citations(), sender);
            self.entry_page.set_child(Some(&page));
        }
    }

    fn entry(&self, reading: ReadingId) -> Option<&Entry> {
        self.entries.iter().find(|e| e.reading.id == reading)
    }

    /// Puts the list on screen as the options say, and sets everything
    /// that depends on it: the count in the title, the years on offer.
    fn refresh(&mut self) {
        let sections = view::view(&self.entries, &self.options);
        let mut rows = Vec::new();
        let mut count = 0;
        for section in &sections {
            if let Some(heading) = &section.heading {
                rows.push(Row::Heading(format!("{heading} ({})", section.rows.len())));
            }
            for entry in section.rows.iter().filter_map(|row| self.entries.get(*row)) {
                count += 1;
                rows.push(Row::Entry {
                    reading: entry.reading.id,
                    citation: cite(&entry.work.details, Style::Mla7),
                    review: entry.work.details.needs_review,
                });
            }
        }
        // A reading shown twice, under two categories, is counted once.
        if self.options.grouping == Grouping::Category {
            count = self.shown().len().min(count);
        }
        self.nothing_found
            .set_description(Some(filters::nothing_found(&self.options)));
        self.clear_filters.set_visible(self.options.filtered());
        let total = self.entries.len();
        self.title.set_subtitle(&match (total, count) {
            (0, _) => String::new(),
            (1, 1) => "1 entry".to_owned(),
            (_, shown) if shown == total => format!("{total} entries"),
            (_, shown) => format!("{shown} of {total} entries"),
        });
        if self.stack.visible_child_name().as_deref() != Some("problem") {
            self.stack.set_visible_child_name(if total == 0 {
                "empty"
            } else if rows.is_empty() {
                "nothing"
            } else {
                "list"
            });
        }
        // The selection is kept if the entry is still shown; the list
        // reports it gone otherwise.
        self.list.show(rows, self.selected);
        self.show_entry();
    }

    /// Makes the filter panel offer what the list now has, and show
    /// the filters that are on. One the list no longer has anything
    /// for is taken off.
    fn fill_filters(&mut self) {
        // A person renamed or no longer credited cannot be shown.
        let credited = (self.options.person.as_ref())
            .and_then(|person| Some((person, view::credited(&self.entries, person)?)));
        match credited {
            Some((person, credited)) => {
                self.person_name.set_label(&details::name(person));
                self.person_summary
                    .set_label(&filters::credited_words(&credited));
            }
            None => self.options.person = None,
        }
        self.person_strip.set_visible(self.options.person.is_some());
        let review = view::review_offered(&self.entries, &self.options);
        self.filters
            .show(view::offered(&self.entries), review, &mut self.options);
    }

    /// Shows the selected entry's page, or the page that asks for a
    /// selection.
    fn show_entry(&mut self) {
        // While the form or a page is open it has the pane.
        if self.form.is_some() || self.page.is_some() {
            return;
        }
        let page = self.selected.and_then(|id| self.entry(id)).map(|entry| {
            let readings: Vec<&works_core::Reading> = self
                .entries
                .iter()
                .filter(|e| e.work.id == entry.work.id)
                .map(|e| &e.reading)
                .collect();
            let original = self.originals.get(&entry.reading.id).map(String::as_str);
            let input = self.input.clone();
            details::page(entry, &readings, original, move |person| {
                input.emit(Msg::Filter(Filter::Person(Some(person))));
            })
        });
        self.entry_buttons.set_sensitive(page.is_some());
        match page {
            Some(page) => self.entry_page.set_child(Some(&page)),
            None => {
                self.selected = None;
                let ask = status(
                    "edit-find-symbolic",
                    "No Entry Selected",
                    "Choose an entry from the list to see everything recorded about it.",
                );
                self.entry_page.set_child(Some(&ask));
                self.split.set_show_content(false);
            }
        }
    }

    /// Shows a page for keeping the list in order, filled afresh.
    fn show_page(&mut self, page: Page, sender: &ComponentSender<Self>) {
        let Some(db) = &self.db else { return };
        let built = match page {
            Page::Publishers => db.publishers().map(|all| pages::publishers(&all, sender)),
            Page::People => db.people().and_then(|all| {
                let credits = db.credits()?;
                Ok(pages::people(&all, &credits, sender))
            }),
            Page::Categories => db.categories().map(|all| pages::categories(&all, sender)),
            Page::Export => {
                let years: Vec<Year> = view::years(&self.entries)
                    .into_iter()
                    .map(|(year, _)| year)
                    .collect();
                Ok(export_page::page(&years, sender))
            }
            Page::Key => db.month_spending(now()).and_then(|month| {
                let model = db.model()?;
                Ok(key_page::page(
                    self.held(),
                    Some(&month),
                    model,
                    self.key_busy,
                    sender,
                ))
            }),
            Page::Chosen => Ok(chosen_page::page(&self.chosen_citations(), sender)),
            // Built where the trial starts and ends, not from here.
            Page::Trial => return,
        };
        match built {
            Ok(widget) => {
                if page == Page::Chosen {
                    // With no entry selected, a click on any entry is
                    // a new selection, and so is heard.
                    self.selected = None;
                    self.list.unselect();
                }
                self.form = None;
                self.page = Some(page);
                self.entry_page.set_child(Some(&widget));
                self.entry_buttons.set_visible(false);
                self.form_buttons.set_visible(false);
                self.done_button.set_visible(true);
                self.split.set_show_content(true);
            }
            Err(problem) => self.problem(&problem),
        }
    }

    /// What the app holds of the key just now.
    fn held(&self) -> Held {
        if self.session.is_unlocked() {
            Held::Unlocked {
                saved: self.session.is_saved(),
            }
        } else if self.session.is_saved() {
            Held::Locked
        } else {
            Held::Nothing
        }
    }

    /// Puts a page made elsewhere in the entry's pane.
    fn show_built(&mut self, page: Page, widget: &gtk::Widget) {
        self.form = None;
        self.page = Some(page);
        self.entry_page.set_child(Some(widget));
        self.entry_buttons.set_visible(false);
        self.form_buttons.set_visible(false);
        self.done_button.set_visible(true);
        self.split.set_show_content(true);
    }

    /// Asks the owner for photos through the system's file chooser,
    /// which is what lets the app read them with no access of its own
    /// to the owner's folders.
    fn choose_photos(&self, sender: &ComponentSender<Self>, then: fn(Vec<PathBuf>) -> Msg) {
        let photos = gtk::FileFilter::new();
        photos.set_name(Some("Photos (JPEG, PNG, WebP)"));
        for kind in ["image/jpeg", "image/png", "image/webp"] {
            photos.add_mime_type(kind);
        }
        let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&photos);
        let dialog = gtk::FileDialog::builder()
            .title("Choose the Photos of One Book")
            .filters(&filters)
            .build();
        let sender = sender.clone();
        dialog.open_multiple(
            Some(&self.window),
            None::<&gtk::gio::Cancellable>,
            move |chosen| {
                // Closing the dialog without choosing is not a problem
                // to report.
                let Ok(files) = chosen else { return };
                let paths: Vec<PathBuf> = files
                    .iter::<gtk::gio::File>()
                    .filter_map(Result::ok)
                    .filter_map(|file| file.path())
                    .collect();
                sender.input(then(paths));
            },
        );
    }

    /// Opens the form on a draft made from photos, for the owner to
    /// check and save. The photos live in the form and go with it.
    fn open_draft(
        &mut self,
        photos: &[Photo],
        draft: &works_core::intake::draft::Draft,
        sender: &ComponentSender<Self>,
    ) {
        let reading = ReadingForm::today(now().date());
        let purpose = Purpose::FromPhotos { photos, draft };
        let answer = sender.clone();
        let view = FormView::new(&purpose, &draft.form, &reading, move || {
            answer.input(Msg::FormAddReading);
        });
        view.on_suggest({
            let sender = sender.clone();
            move || sender.input(Msg::FormSuggest)
        });
        view.on_key(form_key(sender));
        self.page = None;
        self.done_button.set_visible(false);
        self.keep_button.set_visible(false);
        self.entry_page.set_child(Some(&view.root));
        self.entry_buttons.set_visible(false);
        self.form_buttons.set_visible(true);
        self.form = Some(OpenForm {
            view,
            editing: None,
            looks_like: None,
        });
        self.split.set_show_content(true);
    }

    /// Asks the model what the work on `form` is, off the window's
    /// thread; the answer comes back as [`Msg::Described`]. An error
    /// is a sentence saying why nothing was sent.
    fn ask_describe(
        &mut self,
        form: &WorkForm,
        sender: &ComponentSender<Self>,
    ) -> Result<(), String> {
        use works_core::describe::{Asked, offered};
        if self.describing.is_some() {
            return Err(
                "The model is already being asked about a work. Try again when it has answered."
                    .to_owned(),
            );
        }
        let Some(db) = &self.db else {
            return Err("The reading list is not open.".to_owned());
        };
        let categories = db.categories().map_err(|problem| explain(&problem))?;
        let asked = Asked::new(form, offered(&categories)).map_err(|why| why.to_string())?;
        let Some(key) = self.session.key(Instant::now()).cloned() else {
            return Err("The API key is no longer unlocked.".to_owned());
        };
        let model = db.model().map_err(|problem| explain(&problem))?;
        let most = works_net::describe::most(&asked);
        let reserved = db
            .reserve_call(now(), works_core::Task::Describe, model, most)
            .map_err(|problem| explain(&problem))?;
        let cancel = self.cancel.clone();
        let sender = sender.clone();
        glib::spawn_future_local(async move {
            let done =
                gtk::gio::spawn_blocking(move || trial::describe(&key, model, &asked, &cancel))
                    .await;
            let outcome = done.unwrap_or_else(|_| {
                Err(works_core::intake::ExtractError::Lost(
                    "the work stopped unexpectedly".to_owned(),
                ))
            });
            sender.input(Msg::Described(reserved, outcome));
        });
        Ok(())
    }

    /// Asks the model for a description and categories for a draft
    /// made from photos, and opens the draft when the answer is in, or
    /// at once, saying why, if the model cannot be asked.
    fn finish_draft(
        &mut self,
        photos: Vec<Photo>,
        mut draft: works_core::intake::draft::Draft,
        sender: &ComponentSender<Self>,
    ) {
        match self.ask_describe(&draft.form, sender) {
            Ok(()) => self.describing = Some(Describing::Draft(photos, draft)),
            Err(why) => {
                draft.not_suggested(&why);
                self.open_draft(&photos, &draft, sender);
            }
        }
    }

    /// The key, if the app holds one, for a request about to be made.
    /// Says what to do when there is none.
    fn key_for_request(&mut self) -> Option<ApiKey> {
        let key = self.session.key(Instant::now()).cloned();
        if key.is_none() {
            self.say("Unlock or enter the API key first.");
        }
        key
    }

    /// Draws the key page again if it is the one showing.
    fn refresh_key_page(&mut self, sender: &ComponentSender<Self>) {
        if self.page == Some(Page::Key) {
            self.show_page(Page::Key, sender);
        }
    }

    /// Runs the slow part of locking or unlocking the key, which works
    /// through half a gigabyte of memory by design, off the window's
    /// thread, and sends the result back as [`Msg::KeyDone`].
    fn key_work(
        &mut self,
        sender: &ComponentSender<Self>,
        work: impl FnOnce() -> Result<ApiKey, works_keys::KeyFileError> + Send + 'static,
    ) {
        self.key_busy = true;
        self.refresh_key_page(sender);
        let sender = sender.clone();
        glib::spawn_future_local(async move {
            let done = gtk::gio::spawn_blocking(work).await;
            sender.input(Msg::KeyDone(match done {
                Ok(Ok(key)) => Ok(key),
                Ok(Err(problem)) => Err(problem.to_string()),
                Err(_) => Err("the work on the key stopped unexpectedly".to_owned()),
            }));
        });
    }

    /// Leaves the page and reads the list again, since what the page
    /// changed shows in the citations.
    fn close_page(&mut self) {
        self.page = None;
        self.done_button.set_visible(false);
        self.entry_buttons.set_visible(true);
        self.load();
        self.refresh();
    }

    /// Opens the form: on the selected entry, or empty for a new one.
    fn open_form(&mut self, editing: Option<ReadingId>, sender: &ComponentSender<Self>) {
        let today = now().date();
        let entry = editing.and_then(|id| self.entry(id)).cloned();
        let (purpose_text, work, reading) = match &entry {
            Some(entry) => {
                let mut work = WorkForm::from_details(&entry.work.details);
                // An entry kept as written is corrected by filling in
                // its fields: the old wording is shown above the form,
                // and saving drops it and the mark.
                let written = entry
                    .work
                    .details
                    .citation_override
                    .as_ref()
                    .filter(|_| entry.work.details.needs_review)
                    .map(ToString::to_string);
                if written.is_some() {
                    work.set(Field::CiteAs, "");
                }
                work.needs_review = false;
                (
                    written,
                    work,
                    ReadingForm::from_details(&entry.reading.details),
                )
            }
            None => (
                None,
                WorkForm::new(WorkType::Book),
                ReadingForm::today(today),
            ),
        };
        let purpose = match (&entry, &purpose_text) {
            (None, _) => Purpose::Add,
            (Some(_), Some(written)) => Purpose::Review { written },
            (Some(_), None) => Purpose::Edit,
        };
        let answer = sender.clone();
        let view = FormView::new(&purpose, &work, &reading, move || {
            answer.input(Msg::FormAddReading);
        });
        view.on_suggest({
            let sender = sender.clone();
            move || sender.input(Msg::FormSuggest)
        });
        view.on_key(form_key(sender));
        self.page = None;
        self.done_button.set_visible(false);
        self.keep_button
            .set_visible(matches!(purpose, Purpose::Review { .. }));
        self.entry_page.set_child(Some(&view.root));
        self.entry_buttons.set_visible(false);
        self.form_buttons.set_visible(true);
        self.form = Some(OpenForm {
            view,
            editing: editing.filter(|_| entry.is_some()),
            looks_like: None,
        });
        self.split.set_show_content(true);
    }

    /// Closes the form and shows `select`, or whatever was selected.
    fn close_form(&mut self, select: Option<ReadingId>) {
        self.form = None;
        self.form_buttons.set_visible(false);
        self.entry_buttons.set_visible(true);
        if select.is_some() {
            self.selected = select;
        }
        self.load();
        self.fill_filters();
        self.refresh();
        if self.selected.is_some() {
            self.split.set_show_content(true);
        }
    }

    /// Saves what the form holds. Says on the form what is wrong, if
    /// something is, and changes nothing then.
    fn save_form(&mut self) {
        let (Some(db), Some(open)) = (&self.db, &mut self.form) else {
            return;
        };
        let (work, reading) = open.view.read();
        let details = match work.to_details() {
            Ok(details) => details,
            Err(invalid) => return open.view.say(&invalid.to_string(), None),
        };
        let old = open
            .editing
            .and_then(|id| self.entries.iter().find(|e| e.reading.id == id));
        let read = match reading.to_details(old.map(|entry| &entry.reading.details)) {
            Ok(read) => read,
            Err(invalid) => return open.view.say(&invalid.to_string(), None),
        };
        let saved = match old {
            Some(entry) => db
                .update_work(entry.work.id, &details, now())
                .and_then(|()| db.update_reading(entry.reading.id, &read, now()))
                .map(|()| entry.reading.id),
            None => {
                // A work that looks like one already listed is asked
                // about once; saving again adds it all the same.
                if open.looks_like.is_none() {
                    match db.possible_duplicates(&details) {
                        Ok(found) => {
                            if let Some(first) = found.first() {
                                open.looks_like = Some(first.id);
                                return open.view.say(
                                    "A work with this title and author, or this ISBN, is already \
                                     on the list. Save again to add it as a separate work.",
                                    Some("Add a Reading of It Instead"),
                                );
                            }
                        }
                        Err(problem) => return open.view.say(&explain(&problem), None),
                    }
                }
                db.add_entry(&details, &read, now())
                    .map(|(_, reading)| reading)
            }
        };
        match saved {
            Ok(reading) => {
                self.close_form(Some(reading));
                self.say("Saved.");
            }
            Err(problem) => {
                if let Some(open) = &self.form {
                    open.view.say(&explain(&problem), None);
                }
            }
        }
    }

    /// Puts citations on the clipboard, as text and as HTML with their
    /// italics, so that they paste well anywhere.
    fn copy(&self, citations: &[Citation]) {
        if citations.is_empty() {
            self.say("There is nothing to copy.");
            return;
        }
        let html = glib::Bytes::from_owned(clipboard_html(citations).into_bytes());
        let text = glib::Bytes::from_owned(clipboard_text(citations).into_bytes());
        let content = gdk::ContentProvider::new_union(&[
            gdk::ContentProvider::for_bytes("text/html", &html),
            gdk::ContentProvider::for_bytes("text/plain;charset=utf-8", &text),
            gdk::ContentProvider::for_value(&clipboard_text(citations).to_value()),
        ]);
        match self.window.clipboard().set_content(Some(&content)) {
            Ok(()) if citations.len() == 1 => self.say("Copied the citation."),
            Ok(()) => self.say(&format!("Copied {} citations.", citations.len())),
            Err(_) => self.say("The citations could not be copied."),
        }
    }

    /// Fills the trash's window with what is in the trash.
    fn fill_trash(&self, sender: &ComponentSender<Self>) {
        let (Some(db), Some((_, rows))) = (&self.db, &self.trash) else {
            return;
        };
        rows.remove_all();
        let trashed = match db.trash() {
            Ok(trashed) => trashed,
            Err(problem) => return self.problem(&problem),
        };
        for entry in &trashed {
            let text = CitationText::new();
            text.set(&cite(&entry.work.details, Style::Mla7));
            let restore = gtk::Button::builder()
                .label("Restore")
                .valign(gtk::Align::Center)
                .build();
            let (id, sender) = (entry.reading.id, sender.clone());
            restore.connect_clicked(move |_| sender.input(Msg::Restore(id)));
            let row = gtk::Box::builder()
                .orientation(gtk::Orientation::Horizontal)
                .spacing(12)
                .margin_top(8)
                .margin_bottom(8)
                .margin_start(12)
                .margin_end(12)
                .build();
            row.append(&text);
            row.append(&restore);
            rows.append(&row);
        }
        rows.set_placeholder(Some(
            &gtk::Label::builder()
                .label("The trash is empty.")
                .margin_top(24)
                .margin_bottom(24)
                .css_classes(["dim-label"])
                .build(),
        ));
    }

    fn open_trash(&mut self, sender: &ComponentSender<Self>) {
        let rows = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .valign(gtk::Align::Start)
            .build();
        let empty = gtk::Button::builder()
            .label("Empty Trash…")
            .css_classes(["destructive-action"])
            .build();
        let ask = sender.clone();
        let parent = self.window.clone();
        empty.connect_clicked(move |_| {
            let sure = adw::AlertDialog::builder()
                .heading("Empty the Trash?")
                .body("Everything in it will be deleted for good. This cannot be undone.")
                .build();
            sure.add_response("cancel", "Cancel");
            sure.add_response("empty", "Delete for Good");
            sure.set_response_appearance("empty", adw::ResponseAppearance::Destructive);
            sure.set_default_response(Some("cancel"));
            sure.set_close_response("cancel");
            let ask = ask.clone();
            sure.connect_response(Some("empty"), move |_, _| ask.input(Msg::EmptyTrash));
            sure.present(Some(&parent));
        });
        let header = adw::HeaderBar::new();
        header.pack_start(&empty);
        let page = adw::ToolbarView::new();
        page.add_top_bar(&header);
        page.set_content(Some(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&rows)
                .build(),
        ));
        let dialog = adw::Dialog::builder()
            .title("Trash")
            .content_width(620)
            .content_height(520)
            .child(&page)
            .build();
        self.trash = Some((dialog.clone(), rows));
        self.fill_trash(sender);
        dialog.present(Some(&self.window));
    }
}

impl SimpleComponent for App {
    type Init = Init;
    type Input = Msg;
    type Output = ();
    type Root = adw::ApplicationWindow;
    type Widgets = ();

    fn init_root() -> Self::Root {
        adw::ApplicationWindow::builder()
            .title("works-read")
            .default_width(1250)
            .default_height(836)
            .width_request(360)
            .height_request(360)
            .build()
    }

    fn init(
        init: Self::Init,
        window: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        crate::look::install();
        let appearance = works_core::appearance::read(&init.appearance_file);
        crate::look::show(appearance);

        let notice = adw::Banner::builder()
            .button_label("_Dismiss")
            .use_markup(false)
            .build();
        if let Some(text) = init.protections.notice() {
            notice.set_title(&text);
            notice.set_revealed(true);
        }
        notice.connect_button_clicked(|banner| banner.set_revealed(false));

        // The list, and the pages that stand in for it.
        let select = sender.clone();
        let list = List::new(move |reading| select.input(Msg::Selected(reading)));
        let stack = gtk::Stack::new();
        stack.add_named(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&list.view)
                .vexpand(true)
                .build(),
            Some("list"),
        );
        stack.add_named(
            &status(
                "accessories-dictionary-symbolic",
                "No Entries Yet",
                "Everything you finish reading will be listed here.",
            ),
            Some("empty"),
        );
        let nothing_found = status(
            "edit-find-symbolic",
            "Nothing Found",
            "No entry matches what you searched for.",
        );
        let clear_filters = gtk::Button::builder()
            .label("Clear Filters")
            .halign(gtk::Align::Center)
            .css_classes(["pill"])
            .visible(false)
            .build();
        let s = sender.clone();
        clear_filters.connect_clicked(move |_| s.input(Msg::Filter(Filter::Clear)));
        nothing_found.set_child(Some(&clear_filters));
        stack.add_named(&nothing_found, Some("nothing"));

        // Open the reading list. A failure is said in words where the
        // list would be.
        let mut db = None;
        let mut originals = BTreeMap::new();
        let key_file = match &init.start {
            Start::Ready(dir) => Some(dir.key_file()),
            Start::NoDataFolder(_) => None,
        };
        let key_saved = key_file.as_ref().is_some_and(|file| file.exists());
        let opened = match init.start {
            Start::Ready(dir) => Database::open(&dir, now())
                .and_then(|opened| {
                    // The day's copy, before anything is changed today.
                    opened.rolling_backup(&dir, now())?;
                    for kept in opened.legacy_entries()? {
                        if let Some(reading) = kept.details.reading {
                            originals
                                .insert(reading, kept.details.original_text.as_str().to_owned());
                        }
                    }
                    Ok(opened)
                })
                .map_err(|problem| explain(&problem)),
            Start::NoDataFolder(why) => Err(why),
        };
        match opened {
            Ok(opened) => db = Some(opened),
            Err(why) => {
                let page = status(
                    "dialog-error-symbolic",
                    "The Reading List Cannot Be Opened",
                    &why,
                );
                stack.add_named(&page, Some("problem"));
                stack.set_visible_child_name("problem");
            }
        }

        // The view menu: headings and order.
        let grouping_names: Vec<&str> = GROUPINGS.iter().map(|(name, _)| *name).collect();
        let order_names: Vec<&str> = ORDERS.iter().map(|(name, _)| *name).collect();
        let (group_row, group) = choice("Headings", &grouping_names);
        let (order_row, order) = choice("Order", &order_names);
        let view_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_top(10)
            .margin_bottom(10)
            .margin_start(10)
            .margin_end(10)
            .build();
        for row in [&group_row, &order_row] {
            view_box.append(row);
        }
        let s = sender.clone();
        group.connect_selected_notify(move |drop| {
            if let Some((_, grouping)) = GROUPINGS.get(drop.selected() as usize) {
                s.input(Msg::GroupBy(*grouping));
            }
        });
        let s = sender.clone();
        order.connect_selected_notify(move |drop| {
            if let Some((_, order)) = ORDERS.get(drop.selected() as usize) {
                s.input(Msg::OrderBy(*order));
            }
        });
        let s = sender.clone();
        let filters = Filters::new(move |filter| s.input(Msg::Filter(filter)));
        let view_menu = gtk::MenuButton::builder()
            .icon_name("view-sort-descending-symbolic")
            .tooltip_text("Headings and Order")
            .popover(&gtk::Popover::builder().child(&view_box).build())
            .build();

        // The main menu.
        let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let main_popover = gtk::Popover::builder().child(&menu_box).build();
        for (label, message) in [
            ("Add from Photos…", (|| Msg::IntakeChoose) as fn() -> Msg),
            ("Copy Selected Citations", || Msg::ShowPage(Page::Chosen)),
            ("Publishers", || Msg::ShowPage(Page::Publishers)),
            ("People", || Msg::ShowPage(Page::People)),
            ("Categories", || Msg::ShowPage(Page::Categories)),
            ("Export…", || Msg::ShowPage(Page::Export)),
            ("API Key and Spending", || Msg::ShowPage(Page::Key)),
            ("Trash", || Msg::ShowTrash),
            ("About works-read", || Msg::About),
        ] {
            let button = gtk::Button::builder()
                .label(label)
                .css_classes(["flat"])
                .build();
            if let Some(child) = button.child().and_downcast::<gtk::Label>() {
                child.set_xalign(0.0);
            }
            let (s, popover) = (sender.clone(), main_popover.clone());
            button.connect_clicked(move |_| {
                popover.popdown();
                s.input(message());
            });
            menu_box.append(&button);
        }
        // The one setting: a light window, a dark one, or the
        // desktop's. It stays open while the owner tries each.
        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        menu_box.append(
            &gtk::Label::builder()
                .label("Appearance")
                .xalign(0.0)
                .margin_top(6)
                .margin_start(9)
                .css_classes(["dim-label", "caption"])
                .build(),
        );
        let looks = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .homogeneous(true)
            .margin_top(4)
            .margin_bottom(4)
            .margin_start(6)
            .margin_end(6)
            .css_classes(["linked"])
            .build();
        let mut first: Option<gtk::ToggleButton> = None;
        for choice in works_core::Appearance::ALL {
            let button = gtk::ToggleButton::builder()
                .label(choice.label())
                .active(*choice == appearance)
                .build();
            match &first {
                Some(first) => button.set_group(Some(first)),
                None => first = Some(button.clone()),
            }
            let s = sender.clone();
            button.connect_toggled(move |button| {
                if button.is_active() {
                    s.input(Msg::Appearance(*choice));
                }
            });
            looks.append(&button);
        }
        menu_box.append(&looks);
        let main_menu = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("Main Menu")
            .popover(&main_popover)
            .build();

        // Search.
        let search_entry = gtk::SearchEntry::builder()
            .placeholder_text("Search titles, names, publishers, notes")
            .hexpand(true)
            .build();
        let s = sender.clone();
        search_entry.connect_search_changed(move |entry| s.input(Msg::Search(entry.text().into())));
        let search_bar = gtk::SearchBar::builder()
            .child(
                &adw::Clamp::builder()
                    .maximum_size(570)
                    .child(&search_entry)
                    .build(),
            )
            .build();
        search_bar.connect_entry(&search_entry);
        search_bar.set_key_capture_widget(Some(&window));
        let search_button = gtk::ToggleButton::builder()
            .icon_name("edit-find-symbolic")
            .tooltip_text("Search")
            .build();
        search_button
            .bind_property("active", &search_bar, "search-mode-enabled")
            .bidirectional()
            .build();

        // The list's side of the window.
        let title = adw::WindowTitle::new("works-read", "");
        let list_header = adw::HeaderBar::builder().title_widget(&title).build();
        let add = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .tooltip_text("Add an Entry")
            .build();
        let s = sender.clone();
        add.connect_clicked(move |_| s.input(Msg::Add));
        list_header.pack_start(&add);
        list_header.pack_start(&search_button);
        list_header.pack_start(&filters.button);
        list_header.pack_end(&main_menu);
        list_header.pack_end(&view_menu);
        let list_content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list_content.append(&notice);
        // Who the list is narrowed to, with the way back.
        let person_name = gtk::Label::builder()
            .use_markup(false)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .css_classes(["heading"])
            .build();
        let person_summary = gtk::Label::builder()
            .use_markup(false)
            .xalign(0.0)
            .wrap(true)
            .css_classes(["dim-label", "caption"])
            .build();
        let person_words = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(2)
            .hexpand(true)
            .build();
        person_words.append(&person_name);
        person_words.append(&person_summary);
        let person_close = gtk::Button::builder()
            .icon_name("window-close-symbolic")
            .tooltip_text("Show the Whole List Again")
            .valign(gtk::Align::Center)
            .css_classes(["flat", "circular"])
            .build();
        let s = sender.clone();
        person_close.connect_clicked(move |_| s.input(Msg::Filter(Filter::Person(None))));
        let person_strip = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(12)
            .margin_top(8)
            .margin_bottom(8)
            .margin_start(18)
            .margin_end(12)
            .visible(false)
            .build();
        person_strip.append(&person_words);
        person_strip.append(&person_close);
        list_content.append(&person_strip);
        list_content.append(&stack);
        let list_side = adw::ToolbarView::new();
        list_side.add_top_bar(&list_header);
        list_side.add_top_bar(&search_bar);
        list_side.set_content(Some(&list_content));

        // The entry's side.
        let copy = gtk::Button::builder()
            .icon_name("edit-copy-symbolic")
            .tooltip_text("Copy the Citation")
            .build();
        let s = sender.clone();
        copy.connect_clicked(move |_| s.input(Msg::CopySelected));
        let delete = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text("Delete This Entry")
            .build();
        let s = sender.clone();
        delete.connect_clicked(move |_| s.input(Msg::DeleteSelected));
        let edit = gtk::Button::builder()
            .icon_name("document-edit-symbolic")
            .tooltip_text("Correct This Entry")
            .build();
        let s = sender.clone();
        edit.connect_clicked(move |_| s.input(Msg::Edit));
        let entry_buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        entry_buttons.append(&edit);
        entry_buttons.append(&copy);
        entry_buttons.append(&delete);
        // The form's own buttons, shown in their place while it is open.
        let cancel = gtk::Button::with_label("Cancel");
        let s = sender.clone();
        cancel.connect_clicked(move |_| s.input(Msg::FormCancel));
        let keep_button = gtk::Button::builder()
            .label("Keep as Written")
            .tooltip_text("Clear the review mark and leave the citation as it is")
            .build();
        let s = sender.clone();
        keep_button.connect_clicked(move |_| s.input(Msg::FormKeepAsWritten));
        let save = gtk::Button::builder()
            .label("Save")
            .css_classes(["suggested-action"])
            .build();
        let s = sender.clone();
        save.connect_clicked(move |_| s.input(Msg::FormSave));
        let form_buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        form_buttons.append(&cancel);
        form_buttons.append(&keep_button);
        form_buttons.append(&save);
        form_buttons.set_visible(false);
        let done_button = gtk::Button::builder()
            .label("Done")
            .css_classes(["suggested-action"])
            .visible(false)
            .build();
        let s = sender.clone();
        done_button.connect_clicked(move |_| s.input(Msg::ClosePage));
        let entry_header = adw::HeaderBar::builder().show_title(false).build();
        entry_header.pack_end(&entry_buttons);
        entry_header.pack_end(&form_buttons);
        entry_header.pack_end(&done_button);
        let entry_page = adw::Bin::new();
        let entry_side = adw::ToolbarView::new();
        entry_side.add_top_bar(&entry_header);
        entry_side.set_content(Some(&entry_page));

        let split = adw::NavigationSplitView::builder()
            .sidebar(
                &adw::NavigationPage::builder()
                    .title("works-read")
                    .child(&list_side)
                    .build(),
            )
            .content(
                &adw::NavigationPage::builder()
                    .title("Entry")
                    .child(&entry_side)
                    .build(),
            )
            .min_sidebar_width(380.0)
            .max_sidebar_width(900.0)
            .sidebar_width_fraction(0.56)
            .build();
        let s = sender.clone();
        split.connect_show_content_notify(move |split| {
            if split.is_collapsed() && !split.shows_content() {
                s.input(Msg::Closed);
            }
        });
        // On a narrow window the entry takes the list's place.
        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            760.0,
            adw::LengthUnit::Sp,
        ));
        narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
        window.add_breakpoint(narrow);

        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&split));
        window.set_content(Some(&toasts));

        let mut model = App {
            db,
            appearance_file: init.appearance_file,
            entries: Vec::new(),
            originals,
            options: Options::default(),
            selected: None,
            chosen: Vec::new(),
            window: window.clone(),
            list,
            split,
            entry_page,
            entry_buttons,
            stack,
            nothing_found,
            title,
            filters,
            person_strip,
            person_name,
            person_summary,
            input: sender.input_sender().clone(),
            clear_filters,
            toasts,
            trash: None,
            form: None,
            form_buttons,
            keep_button,
            page: None,
            done_button,
            session: Session::locked(key_saved, Instant::now()),
            key_file,
            key_busy: false,
            cancel: Arc::new(AtomicBool::new(false)),
            trial_report: String::new(),
            intake: None,
            describing: None,
            suggest_when_unlocked: false,
        };
        // The key is forgotten after a quarter of an hour without use;
        // looking twice a minute is often enough.
        let tick = sender.clone();
        glib::timeout_add_seconds_local(30, move || {
            tick.input(Msg::Tick);
            glib::ControlFlow::Continue
        });
        #[cfg(feature = "preview")]
        let started = std::time::Instant::now();
        model.load();
        #[cfg(feature = "preview")]
        eprintln!(
            "preview: read {} entries in {:?}",
            model.entries.len(),
            started.elapsed()
        );
        model.fill_filters();
        model.refresh();
        #[cfg(feature = "preview")]
        eprintln!("preview: list ready after {:?}", started.elapsed());

        #[cfg(feature = "preview")]
        crate::preview::after_start(&window, &sender);

        ComponentParts { model, widgets: () }
    }

    fn update(&mut self, message: Self::Input, sender: ComponentSender<Self>) {
        #[cfg(feature = "preview")]
        eprintln!("preview: {message:?}");
        match message {
            Msg::Search(text) => {
                if self.options.search != text {
                    self.options.search = text;
                    #[cfg(feature = "preview")]
                    let started = std::time::Instant::now();
                    self.refresh();
                    #[cfg(feature = "preview")]
                    eprintln!("preview: searched in {:?}", started.elapsed());
                }
            }
            Msg::GroupBy(grouping) => {
                if self.options.grouping != grouping {
                    self.options.grouping = grouping;
                    self.refresh();
                }
            }
            Msg::OrderBy(order) => {
                if self.options.order != order {
                    self.options.order = order;
                    self.refresh();
                }
            }
            Msg::Filter(filter) => {
                let before = self.options.clone();
                filter.apply(&mut self.options);
                if self.options != before {
                    // On a narrow window the list is behind the page
                    // the person was chosen from.
                    if self.options.person.is_some() && self.options.person != before.person {
                        self.split.set_show_content(false);
                    }
                    self.fill_filters();
                    self.refresh();
                }
            }
            Msg::Selected(reading) if self.page == Some(Page::Chosen) => {
                // While citations are being gathered, a click on an
                // entry adds it and leaves the page open.
                let Some(work) = reading.and_then(|id| self.entry(id)).map(|e| e.work.id) else {
                    return;
                };
                let new = self.choose(work);
                // Unselected again, so that the next click is heard
                // even on the same entry.
                self.list.unselect();
                if !new {
                    return self.say("That citation is already selected.");
                }
                if self.split.is_collapsed() {
                    // The page is out of sight behind the list.
                    let toast = plain_toast(&format!("Selected; {} so far.", self.chosen.len()));
                    toast.set_button_label(Some("Show"));
                    let s = sender.clone();
                    toast.connect_button_clicked(move |_| s.input(Msg::ShowPage(Page::Chosen)));
                    self.toasts.add_toast(toast);
                }
                self.refresh_chosen(&sender);
            }
            Msg::Selected(reading) => {
                // Choosing another entry leaves the form, saving
                // nothing; choosing none leaves it open.
                if self.form.is_some() || self.page.is_some() {
                    if reading.is_none() {
                        return;
                    }
                    if self.page.is_some() {
                        self.close_page();
                    }
                    self.form = None;
                    self.form_buttons.set_visible(false);
                    self.entry_buttons.set_visible(true);
                    self.selected = None;
                }
                if self.selected != reading {
                    self.selected = reading;
                    self.show_entry();
                }
                if reading.is_some() {
                    self.split.set_show_content(true);
                }
            }
            // Going back to the list on a narrow window is how more
            // citations are gathered there; the page stays open.
            Msg::Closed if self.page == Some(Page::Chosen) => {}
            Msg::Closed => {
                // Going back from the form leaves it, saving nothing.
                if self.page.is_some() {
                    self.close_page();
                }
                self.form = None;
                self.form_buttons.set_visible(false);
                self.entry_buttons.set_visible(true);
                self.selected = None;
                self.list.unselect();
                self.show_entry();
            }
            Msg::ShowPage(page) => self.show_page(page, &sender),
            Msg::KeyRefused(why) => self.say(why),
            Msg::KeySave(key, passphrase) => {
                let Some(file) = self.key_file.clone() else {
                    return;
                };
                self.session = Session::locked(true, Instant::now());
                self.key_work(&sender, move || {
                    let sealed = works_keys::seal(&key, &passphrase, KdfParams::DEFAULT)?;
                    works_keys::save(&file, &sealed)?;
                    Ok(key)
                });
            }
            Msg::KeyUse(key) => {
                self.session.unlock(key, false, Instant::now());
                self.say("The key is in use and is not saved.");
                self.refresh_key_page(&sender);
            }
            Msg::KeyUnlock(passphrase) => {
                let Some(file) = self.key_file.clone() else {
                    return;
                };
                self.key_work(&sender, move || {
                    let sealed =
                        works_keys::load(&file)?.ok_or(works_keys::KeyFileError::CannotOpen)?;
                    works_keys::open(&sealed, &passphrase)
                });
            }
            Msg::KeyDone(outcome) => {
                self.key_busy = false;
                let saved = self.key_file.as_ref().is_some_and(|file| file.exists());
                // A form that asked for the key is answered on the form.
                let for_form = std::mem::take(&mut self.suggest_when_unlocked);
                let form = (self.form.as_ref()).filter(|open| for_form && open.view.is_asking());
                match outcome {
                    Ok(key) => {
                        self.session.unlock(key, saved, Instant::now());
                        self.say("The key is in use.");
                        if let Some(open) = form {
                            open.view.unlocked();
                            sender.input(Msg::FormSuggest);
                        }
                    }
                    Err(why) => {
                        self.session = Session::locked(saved, Instant::now());
                        let said = format!("That did not work: {why}.");
                        match form {
                            Some(open) => open.view.need_key(saved, &said),
                            None => self.say(&said),
                        }
                    }
                }
                self.refresh_key_page(&sender);
            }
            Msg::KeyLock => {
                self.session.lock();
                self.refresh_key_page(&sender);
            }
            Msg::KeyRemove => {
                let removed = match &self.key_file {
                    Some(file) => match std::fs::remove_file(file) {
                        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                        _ => Ok(()),
                    },
                    None => Ok(()),
                };
                match removed {
                    Ok(()) => {
                        self.session.forget();
                        self.say("The saved key was removed.");
                    }
                    Err(why) => self.say(&format!("The saved key could not be removed: {why}.")),
                }
                self.refresh_key_page(&sender);
            }
            Msg::SetCeiling(cents) => {
                let Some(db) = &self.db else { return };
                if let Err(problem) = db.set_spending_ceiling(cents) {
                    self.problem(&problem);
                }
            }
            Msg::SetModel(model) => {
                let Some(db) = &self.db else { return };
                if let Err(problem) = db.set_model(model) {
                    self.problem(&problem);
                }
            }
            Msg::KeyTest => {
                let Some(key) = self.key_for_request() else {
                    return;
                };
                let Some(db) = &self.db else { return };
                let reserved = db.model().and_then(|model| {
                    let most = works_net::extract::most_for_test();
                    let reserved = db.reserve_call(now(), works_core::Task::Test, model, most)?;
                    Ok((model, reserved))
                });
                let (model, reserved) = match reserved {
                    Ok(reserved) => reserved,
                    Err(problem) => return self.problem(&problem),
                };
                self.say("Asking the model…");
                self.cancel = Arc::new(AtomicBool::new(false));
                let cancel = self.cancel.clone();
                let sender = sender.clone();
                glib::spawn_future_local(async move {
                    let done =
                        gtk::gio::spawn_blocking(move || trial::test(&key, model, &cancel)).await;
                    let outcome = done.unwrap_or_else(|_| {
                        Err(works_core::intake::ExtractError::Lost(
                            "the work stopped unexpectedly".to_owned(),
                        ))
                    });
                    sender.input(Msg::KeyTested(reserved, outcome));
                });
            }
            Msg::KeyTested(reserved, outcome) => {
                let Some(db) = &self.db else { return };
                let cost =
                    works_core::intake::account(db, reserved, &outcome, |used| used.as_slice());
                match (outcome, cost) {
                    (_, Err(problem)) => self.problem(&problem),
                    (Ok(_), Ok(Some(cost))) => {
                        self.say(&format!("The key works. That cost {cost}."));
                    }
                    (Ok(_), Ok(None)) => self.say("The key works."),
                    (Err(why), Ok(_)) => self.say(&why.to_string().replace("photos", "words")),
                }
                self.refresh_key_page(&sender);
            }
            Msg::TrialChoose => {
                if self.key_for_request().is_some() {
                    self.choose_photos(&sender, Msg::TrialChosen);
                }
            }
            Msg::IntakeChoose => {
                if self.session.is_unlocked() {
                    self.choose_photos(&sender, Msg::IntakeChosen);
                } else {
                    // The key page is where a key is entered or unlocked.
                    self.show_page(Page::Key, &sender);
                    self.say(
                        "Adding from photos needs the API key. Enter or unlock it here first.",
                    );
                }
            }
            Msg::IntakeChosen(paths) => {
                let count = paths.len();
                if count == 0 || count > works_core::intake::MAX_PHOTOS {
                    return self.say(&format!(
                        "Choose between 1 and {} photos of one book.",
                        works_core::intake::MAX_PHOTOS
                    ));
                }
                let Some(key) = self.key_for_request() else {
                    return;
                };
                let Some(db) = &self.db else { return };
                let reserved = db.model().and_then(|model| {
                    let most = works_net::extract::most(count);
                    let reserved =
                        db.reserve_call(now(), works_core::Task::Extract, model, most)?;
                    Ok((model, reserved))
                });
                let (model, reserved) = match reserved {
                    Ok(reserved) => reserved,
                    Err(problem) => return self.problem(&problem),
                };
                self.intake = None;
                self.cancel = Arc::new(AtomicBool::new(false));
                let cancel = self.cancel.clone();
                let page = trial::working(count, &sender);
                self.show_built(Page::Trial, &page);
                let sender = sender.clone();
                glib::spawn_future_local(async move {
                    let done = gtk::gio::spawn_blocking(move || {
                        trial::read_book(&key, model, &paths, &cancel)
                    })
                    .await;
                    let read = done.unwrap_or_else(|_| {
                        Ok(Read {
                            photos: Vec::new(),
                            outcome: Err(works_core::intake::ExtractError::Lost(
                                "the work stopped unexpectedly".to_owned(),
                            )),
                        })
                    });
                    sender.input(Msg::IntakeRead(reserved, read));
                });
            }
            Msg::IntakeRead(reserved, read) => {
                let Some(db) = &self.db else { return };
                let Read { photos, outcome } = match read {
                    Ok(read) => read,
                    Err(why) => {
                        // Nothing was sent, so nothing is owed.
                        let _ = db.release_call(reserved);
                        self.close_page();
                        self.show_entry();
                        return self.say(&format!("Nothing was sent: {why}."));
                    }
                };
                let cost = works_core::intake::account(db, reserved, &outcome, |extraction| {
                    extraction.attempts.as_slice()
                });
                if let Err(problem) = &cost {
                    self.problem(problem);
                }
                let extracted = match outcome {
                    Ok(extraction) => extraction.extracted,
                    Err(why) => {
                        self.close_page();
                        self.show_entry();
                        return self.say(&why.to_string());
                    }
                };
                // The catalog is asked only for an ISBN it has not
                // answered for before, and only if one was read.
                let cached = match &extracted.isbn {
                    None => Some(Looked::NoIsbn),
                    Some(isbn) => db.catalog_cached(isbn, now()).unwrap_or(None),
                };
                if let Some(looked) = cached {
                    let draft = works_core::intake::draft::draft(&extracted, &looked);
                    return self.finish_draft(photos, draft, &sender);
                }
                let Some(isbn) = extracted.isbn.clone() else {
                    return;
                };
                self.intake = Some((photos, extracted));
                let cancel = self.cancel.clone();
                let sender = sender.clone();
                glib::spawn_future_local(async move {
                    let asked = isbn.clone();
                    let done =
                        gtk::gio::spawn_blocking(move || trial::look_up(&asked, &cancel)).await;
                    let looked =
                        done.unwrap_or_else(|_| Err("the lookup stopped unexpectedly".to_owned()));
                    sender.input(Msg::IntakeLooked(isbn, looked));
                });
            }
            Msg::IntakeLooked(isbn, looked) => {
                let Some((photos, extracted)) = self.intake.take() else {
                    return;
                };
                let looked = match looked {
                    Ok(record) => {
                        if let Some(db) = &self.db {
                            // A cache that cannot be written only means
                            // asking again another time.
                            let _ = db.cache_catalog(&isbn, now(), record.as_ref());
                        }
                        record.map_or(Looked::NotFound, Looked::Found)
                    }
                    Err(why) => Looked::Failed(why),
                };
                let draft = works_core::intake::draft::draft(&extracted, &looked);
                self.finish_draft(photos, draft, &sender);
            }
            Msg::FormSuggest => {
                let Some(open) = &self.form else { return };
                if open.view.is_asking() {
                    return;
                }
                if self.session.key(Instant::now()).is_none() {
                    // Asked for here, so the form need not be left.
                    let saved = self.session.is_saved();
                    let why = if saved { NEEDS_PASSPHRASE } else { NEEDS_KEY };
                    let Some(open) = &self.form else { return };
                    return open.view.need_key(saved, why);
                }
                let Some(open) = &self.form else { return };
                let (work, _) = open.view.read();
                // A request of its own, which a stop pressed earlier
                // does not reach.
                self.cancel = Arc::new(AtomicBool::new(false));
                let asked = self.ask_describe(&work, &sender);
                if asked.is_ok() {
                    self.describing = Some(Describing::Form);
                }
                let Some(open) = &self.form else { return };
                match asked {
                    Ok(()) => open.view.asking(),
                    Err(why) => open.view.not_suggested(&why),
                }
            }
            Msg::FormUnlock(passphrase) => {
                let Some(open) = &self.form else { return };
                open.view.unlocking();
                self.suggest_when_unlocked = true;
                sender.input(Msg::KeyUnlock(passphrase));
            }
            Msg::FormUseKey(key) => {
                self.session.unlock(key, false, Instant::now());
                sender.input(Msg::FormSuggest);
            }
            Msg::FormKeyRefused(saved, why) => {
                if let Some(open) = &self.form {
                    open.view.need_key(saved, why);
                }
            }
            Msg::Described(reserved, outcome) => {
                let Some(db) = &self.db else { return };
                let cost = works_core::intake::account(db, reserved, &outcome, |described| {
                    described.attempts.as_slice()
                });
                if let Err(problem) = &cost {
                    self.problem(problem);
                }
                let outcome = outcome
                    .map(|described| described.suggestion)
                    .map_err(|why| works_core::describe::failure(&why));
                match self.describing.take() {
                    Some(Describing::Draft(photos, mut draft)) => {
                        match &outcome {
                            Ok(suggestion) => draft.suggest(suggestion),
                            Err(why) => draft.not_suggested(why),
                        }
                        self.open_draft(&photos, &draft, &sender);
                    }
                    // Only the form that asked is answered: one opened
                    // since is not waiting for anything.
                    Some(Describing::Form) => {
                        if let Some(open) = self.form.as_ref().filter(|open| open.view.is_asking())
                        {
                            match &outcome {
                                Ok(suggestion) => open.view.suggested(suggestion),
                                Err(why) => open.view.not_suggested(why),
                            }
                        }
                    }
                    None => {}
                }
            }
            Msg::TrialChosen(paths) => {
                let count = paths.len();
                if count == 0 || count > works_core::intake::MAX_PHOTOS {
                    return self.say(&format!(
                        "Choose between 1 and {} photos of one book.",
                        works_core::intake::MAX_PHOTOS
                    ));
                }
                let Some(key) = self.key_for_request() else {
                    return;
                };
                let Some(db) = &self.db else { return };
                // Leave is asked for all three before anything is sent,
                // so the ceiling stops the whole trial or none of it.
                let most = works_net::extract::most(count);
                let mut asked = Vec::new();
                let mut refused = None;
                for (model, _) in works_core::MODELS {
                    match db.reserve_call(now(), works_core::Task::Compare, model, most) {
                        Ok(reserved) => asked.push(Asked { reserved, model }),
                        Err(problem) => {
                            refused = Some(problem);
                            break;
                        }
                    }
                }
                if let Some(problem) = refused {
                    for Asked { reserved, .. } in asked {
                        let _ = db.release_call(reserved);
                    }
                    return self.problem(&problem);
                }
                self.cancel = Arc::new(AtomicBool::new(false));
                let cancel = self.cancel.clone();
                let page = trial::working(count, &sender);
                self.show_built(Page::Trial, &page);
                let sender = sender.clone();
                glib::spawn_future_local(async move {
                    let done =
                        gtk::gio::spawn_blocking(move || trial::ask(&key, &paths, asked, &cancel))
                            .await;
                    // A worker that fell over took its reservations with
                    // it; they stay counted at their most.
                    sender.input(Msg::TrialDone(done.unwrap_or_else(|_| {
                        Err(Stopped {
                            why: "the work stopped unexpectedly".to_owned(),
                            asked: Vec::new(),
                        })
                    })));
                });
            }
            Msg::TrialDone(done) => {
                let Some(db) = &self.db else { return };
                let sections = match done {
                    Err(Stopped { why, asked }) => {
                        for Asked { reserved, .. } in asked {
                            let _ = db.release_call(reserved);
                        }
                        vec![("Nothing was sent".to_owned(), vec![why])]
                    }
                    Ok(answers) => {
                        let mut sections = Vec::new();
                        for answer in answers {
                            let Answer {
                                reserved,
                                outcome,
                                model,
                                seconds,
                            } = answer;
                            let cost =
                                works_core::intake::account(db, reserved, &outcome, |extraction| {
                                    extraction.attempts.as_slice()
                                });
                            sections.push(match cost {
                                Ok(cost) => trial::section(model, seconds, &outcome, cost),
                                Err(problem) => (model.to_owned(), vec![explain(&problem)]),
                            });
                        }
                        sections
                    }
                };
                self.trial_report = sections
                    .iter()
                    .map(|(heading, body)| format!("{heading}\n{}", body.join("\n")))
                    .collect::<Vec<_>>()
                    .join("\n\n");
                // Shown even if the owner has gone to another page: the
                // answers were paid for.
                let page = trial::report(&sections, &sender);
                self.show_built(Page::Trial, &page);
            }
            #[cfg(feature = "preview")]
            Msg::PreviewDraft(paths) => {
                use works_core::intake::draft::{CatalogRecord, draft};
                let read = r#"{"title": "Low Tide", "subtitle": null,
                    "publisher": "Northlight Press", "city": null, "year_published": "2019",
                    "year_first_published": "1987", "edition": "2nd ed.", "volume": null,
                    "series": null, "isbn": "9780306406157",
                    "people": [{"role": "author", "family_name": "Okafor",
                                "given_names": "Ada", "suffix": null},
                               {"role": "afterword", "family_name": "Reyes",
                                "given_names": "Ben", "suffix": null}]}"#;
                let line = |text: &str| Line::new(text).ok();
                let catalog = CatalogRecord {
                    title: line("Low tide"),
                    publisher: line("Harbor House"),
                    city: line("Lakeland"),
                    published: line("March 2019"),
                    pages: Some(212),
                    ..CatalogRecord::default()
                };
                let (Ok(photos), Ok(extracted)) = (
                    trial::photos(&paths),
                    works_core::intake::Extracted::from_answer(read),
                ) else {
                    return self.say("The preview's draft could not be made.");
                };
                let mut draft = draft(&extracted, &Looked::Found(catalog));
                draft.suggest(&works_core::describe::Suggestion {
                    description: works_core::Prose::new(
                        "A memoir of a year spent working on a harbor.",
                    )
                    .ok(),
                    description_too_long: false,
                    categories: vec!["Nonfiction".to_owned(), "Memoir".to_owned()],
                });
                self.open_draft(&photos, &draft, &sender);
            }
            Msg::TrialStop => {
                // Photos waiting for the catalog are dropped with it.
                self.intake = None;
                self.cancel.store(true, Ordering::Relaxed);
                self.say("Stopping after the request under way.");
            }
            Msg::TrialCopy => {
                self.window.clipboard().set_text(&self.trial_report);
                self.say("Copied.");
            }
            Msg::Tick => {
                if self.session.lock_if_idle(Instant::now()) {
                    self.say("The API key was forgotten after 15 minutes without use.");
                    self.refresh_key_page(&sender);
                }
            }
            Msg::ClosePage => {
                if self.page.is_some() {
                    self.close_page();
                    self.show_entry();
                }
            }
            Msg::SetPublisherShort(printed, typed) => {
                let Some(db) = &self.db else { return };
                let set = Line::optional(&typed)
                    .map_err(|why| works_core::Invalid::new("short form", why).to_string())
                    .and_then(|short| {
                        db.set_publisher_short(&printed, short.as_ref(), now())
                            .map_err(|problem| explain(&problem))
                    });
                match set {
                    Ok(1) => self.say("Set on 1 work."),
                    Ok(count) => self.say(&format!("Set on {count} works.")),
                    Err(why) => self.say(&why),
                }
            }
            Msg::RenamePerson(id, typed) => {
                let Some(db) = &self.db else { return };
                let renamed = name_from_text(&typed)
                    .map_err(|invalid| invalid.to_string())
                    .and_then(|name| {
                        db.rename_person(id, &name)
                            .map_err(|problem| explain(&problem))
                    });
                match renamed {
                    Ok(true) => {
                        self.say("That is someone already on the list; the two are now one.");
                        self.show_page(Page::People, &sender);
                    }
                    Ok(false) => self.say("Renamed."),
                    Err(why) => self.say(&why),
                }
            }
            Msg::RenameCategory(id, typed) => {
                let Some(db) = &self.db else { return };
                let renamed = Line::new(&typed)
                    .map_err(|why| works_core::Invalid::new("category", why).to_string())
                    .and_then(|name| {
                        db.rename_category(id, &name)
                            .map_err(|problem| explain(&problem))
                    });
                match renamed {
                    Ok(()) => self.say("Renamed."),
                    Err(why) => self.say(&why),
                }
            }
            Msg::RemoveCategory(id) => {
                let Some(db) = &self.db else { return };
                match db.remove_category(id) {
                    Ok(()) => {
                        self.say("Removed. Its works are still on the list.");
                        self.show_page(Page::Categories, &sender);
                    }
                    Err(problem) => self.problem(&problem),
                }
            }
            Msg::ExportChosen(choice) => {
                let dialog = gtk::FileDialog::builder()
                    .title("Save the Reading List")
                    .initial_name(choice.kind.file_name())
                    .build();
                let sender = sender.clone();
                dialog.save(
                    Some(&self.window),
                    None::<&gtk::gio::Cancellable>,
                    move |chosen| {
                        // Closing the dialog without choosing is not a
                        // problem to report.
                        if let Ok(file) = chosen {
                            sender.input(Msg::ExportTo(choice, file));
                        }
                    },
                );
            }
            Msg::ExportTo(choice, file) => {
                let Some(db) = &self.db else { return };
                let listing = || works_core::export::arrange(&self.entries, &choice.options);
                let bytes = match choice.kind {
                    FileKind::Odt => works_core::export::odt::write(&listing())
                        .map_err(|problem| explain(&problem)),
                    FileKind::Docx => works_core::export::docx::write(&listing())
                        .map_err(|problem| explain(&problem)),
                    FileKind::Pdf => crate::pdf::write(&listing()),
                    FileKind::Data => db
                        .export(now())
                        .and_then(|data| data.to_json())
                        .map(String::into_bytes)
                        .map_err(|problem| explain(&problem)),
                };
                // Written through the file the dialog gave, which in
                // the Flatpak is the app's only way to that folder.
                // Readable by the owner alone.
                let written = bytes.and_then(|bytes| {
                    file.replace_contents(
                        &bytes,
                        None,
                        false,
                        gtk::gio::FileCreateFlags::PRIVATE
                            | gtk::gio::FileCreateFlags::REPLACE_DESTINATION,
                        None::<&gtk::gio::Cancellable>,
                    )
                    .map_err(|problem| format!("The file could not be written: {problem}."))
                });
                match written {
                    Ok(_) => self.say("Saved."),
                    Err(why) => self.say(&why),
                }
            }
            Msg::Add => {
                if self.db.is_some() {
                    self.open_form(None, &sender);
                }
            }
            Msg::Edit => {
                if self.selected.is_some() {
                    self.open_form(self.selected, &sender);
                }
            }
            Msg::FormSave => self.save_form(),
            Msg::FormCancel => {
                if self.form.is_some() {
                    self.close_form(None);
                }
            }
            Msg::FormKeepAsWritten => {
                let entry = self
                    .form
                    .as_ref()
                    .and_then(|open| open.editing)
                    .and_then(|id| self.entry(id))
                    .cloned();
                if let (Some(db), Some(entry)) = (&self.db, entry) {
                    let mut details = entry.work.details.clone();
                    details.needs_review = false;
                    match db.update_work(entry.work.id, &details, now()) {
                        Ok(()) => {
                            self.close_form(Some(entry.reading.id));
                            self.say("Kept as written.");
                        }
                        Err(problem) => self.problem(&problem),
                    }
                }
            }
            Msg::FormAddReading => {
                let (Some(db), Some(open)) = (&self.db, &self.form) else {
                    return;
                };
                let Some(work) = open.looks_like else { return };
                let (_, reading) = open.view.read();
                let added = reading
                    .to_details(None)
                    .map_err(|invalid| invalid.to_string())
                    .and_then(|read| {
                        db.add_reading(work, &read, now())
                            .map_err(|problem| explain(&problem))
                    });
                match added {
                    Ok(reading) => {
                        self.close_form(Some(reading));
                        self.say("Added another reading of it.");
                    }
                    Err(why) => open.view.say(&why, None),
                }
            }
            Msg::CopySelected => {
                let citation = self
                    .selected
                    .and_then(|id| self.entry(id))
                    .map(|entry| cite(&entry.work.details, Style::Mla7));
                self.copy(citation.as_slice());
            }
            Msg::ChosenCopy => {
                let citations: Vec<Citation> = self
                    .chosen_citations()
                    .into_iter()
                    .map(|(_, citation)| citation)
                    .collect();
                self.copy(&citations);
            }
            Msg::ChosenRemove(work) => {
                self.chosen.retain(|chosen| *chosen != work);
                self.refresh_chosen(&sender);
            }
            Msg::ChosenSort => {
                self.chosen = view::chosen_alphabetically(&self.entries, &self.chosen);
                self.refresh_chosen(&sender);
            }
            Msg::ChosenClear => {
                self.chosen.clear();
                self.refresh_chosen(&sender);
            }
            Msg::ChosenAddShown => {
                let shown: Vec<WorkId> = self.shown().iter().map(|e| e.work.id).collect();
                for work in shown {
                    self.choose(work);
                }
                self.refresh_chosen(&sender);
            }
            Msg::DeleteSelected => {
                let (Some(db), Some(reading)) = (&self.db, self.selected) else {
                    return;
                };
                if let Err(problem) = db.trash_reading(reading, now()) {
                    return self.problem(&problem);
                }
                self.selected = None;
                self.load();
                self.fill_filters();
                self.refresh();
                let toast = plain_toast("Moved to the trash.");
                toast.set_button_label(Some("Undo"));
                toast.set_timeout(8);
                toast.connect_button_clicked(move |_| sender.input(Msg::Restore(reading)));
                self.toasts.add_toast(toast);
            }
            Msg::Restore(reading) => {
                let Some(db) = &self.db else { return };
                if let Err(problem) = db.restore_reading(reading) {
                    return self.problem(&problem);
                }
                self.load();
                self.fill_filters();
                self.selected = Some(reading);
                self.refresh();
                self.fill_trash(&sender);
            }
            Msg::ShowTrash => self.open_trash(&sender),
            Msg::EmptyTrash => {
                let Some(db) = &self.db else { return };
                match db.empty_trash() {
                    Ok(0) => self.say("The trash was already empty."),
                    Ok(1) => self.say("Deleted 1 entry for good."),
                    Ok(gone) => self.say(&format!("Deleted {gone} entries for good.")),
                    Err(problem) => self.problem(&problem),
                }
                self.fill_trash(&sender);
            }
            #[cfg(feature = "preview")]
            Msg::PreviewGroup(index) => {
                if let Some((_, grouping)) = GROUPINGS.get(index) {
                    self.options.grouping = *grouping;
                    self.refresh();
                }
            }
            #[cfg(feature = "preview")]
            Msg::PreviewOrder(index) => {
                if let Some((_, order)) = ORDERS.get(index) {
                    self.options.order = *order;
                    self.refresh();
                }
            }
            #[cfg(feature = "preview")]
            Msg::PreviewSelect(index) => {
                self.selected = self.shown().get(index).map(|entry| entry.reading.id);
                self.refresh();
                self.split.set_show_content(self.selected.is_some());
            }
            #[cfg(feature = "preview")]
            Msg::PreviewPerson(index) => {
                let person = (self.shown().get(index))
                    .and_then(|entry| entry.work.details.contributors.first())
                    .map(|contributor| contributor.name.clone());
                sender.input(Msg::Filter(Filter::Person(person)));
            }
            #[cfg(feature = "preview")]
            Msg::PreviewNeedKey(saved) => {
                if let Some(open) = &self.form {
                    let why = if saved { NEEDS_PASSPHRASE } else { NEEDS_KEY };
                    open.view.need_key(saved, why);
                }
            }
            #[cfg(feature = "preview")]
            Msg::PreviewSuggested(used) => {
                if let Some(open) = &self.form {
                    open.view.asking();
                    open.view.suggested(&works_core::describe::Suggestion {
                        description: works_core::Prose::new(
                            "A memoir of a year spent working on a harbor, told season by season.",
                        )
                        .ok(),
                        description_too_long: false,
                        categories: vec!["Nonfiction".to_owned(), "Memoir".to_owned()],
                    });
                    if used {
                        open.view.use_suggestion();
                    }
                }
            }
            #[cfg(feature = "preview")]
            Msg::PreviewFormEnd => {
                if let Some(open) = &self.form {
                    open.view.scroll_to_end();
                }
            }
            Msg::Appearance(choice) => {
                crate::look::show(choice);
                // The window has changed either way; only remembering
                // it for next time can fail.
                if let Err(problem) = works_core::appearance::write(&self.appearance_file, choice) {
                    self.say(&explain(&problem));
                }
            }
            Msg::About => {
                let about = adw::AboutDialog::builder()
                    .application_name("works-read")
                    .application_icon(crate::APP_ID)
                    .version(works_core::VERSION)
                    .comments("A lifetime reading list, kept as MLA citations.")
                    .website("https://github.com/gdfekaris/works-read")
                    .license_type(gtk::License::MitX11)
                    .build();
                about.present(Some(&self.window));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_owner_is_told_only_what_the_system_lacks() {
        let all = Protections {
            files: Enforced::Fully,
            sockets: true,
        };
        assert_eq!(all.notice(), None);
        let no_ports = Protections {
            files: Enforced::Partly,
            sockets: true,
        };
        let text = no_ports.notice().unwrap();
        assert!(text.contains("the limit on network ports."), "{text}");
        assert!(text.contains("Flatpak sandbox still applies"));
        let neither = Protections {
            files: Enforced::Not,
            sockets: false,
        };
        let text = neither.notice().unwrap();
        assert!(
            text.contains("changing files and on network ports and the filter"),
            "{text}"
        );
    }

    #[test]
    fn a_problem_is_explained_with_its_next_step() {
        let dir = std::env::temp_dir().join(format!("works-app-{}", std::process::id()));
        std::fs::write(&dir, "a file where a folder should be").unwrap();
        let problem = works_core::paths::DataDir::open(&dir.join("inside")).unwrap_err();
        let text = explain(&problem);
        assert!(
            text.starts_with("The app could not make its data folder"),
            "{text}"
        );
        std::fs::remove_file(dir).unwrap();
    }

    #[test]
    fn every_grouping_and_order_is_offered_once() {
        assert_eq!(GROUPINGS.len(), 4);
        assert_eq!(ORDERS.len(), 5);
        assert_eq!(GROUPINGS[0].1, Grouping::default());
        assert_eq!(ORDERS[0].1, Order::default());
    }
}
