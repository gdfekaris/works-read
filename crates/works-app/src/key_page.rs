//! The page for the API key that photo intake needs, and for what the
//! model may cost in a month.
//!
//! A typed key or passphrase leaves its box once, on the press of a
//! button, in a type that wipes itself; the box is cleared at once and
//! nothing on the page ever shows a key again.

use adw::prelude::*;
use relm4::ComponentSender;
use works_core::{MODELS, MonthSpending};
use works_keys::{ApiKey, MIN_PASSPHRASE_CHARS, Passphrase};

use crate::app::{App, Msg};

/// What the app holds of the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// No key: none saved, none entered.
    Nothing,
    /// A saved key, waiting for its passphrase.
    Locked,
    /// A key in memory, saved or not.
    Unlocked { saved: bool },
}

const ABOUT: &str = "Adding a book from photos sends the photos you choose, with their \
    location and camera details removed, to Anthropic's Claude API, together with a fixed \
    request to read what is printed on the book. Nothing from your reading list is sent. \
    This needs an API key from the Claude Console, where use is billed to your account.";

const ADVICE: &str = "Make a key for this app alone and give it its own spending limit in \
    the Console: such a key can be revoked there at any time without touching anything \
    else. A saved key is encrypted under your passphrase, which is stored nowhere, so if \
    you forget it, remove the saved key and enter the key again.";

fn group(title: &str, description: &str) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    group.set_title(title);
    if !description.is_empty() {
        group.set_description(Some(description));
    }
    group
}

fn secret(title: &str) -> adw::PasswordEntryRow {
    adw::PasswordEntryRow::builder().title(title).build()
}

fn button(label: &str, classes: &[&str]) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .halign(gtk::Align::Start)
        .css_classes(classes.to_vec())
        .build()
}

/// Takes what was typed out of a box, leaving it empty.
fn take(row: &adw::PasswordEntryRow) -> String {
    let text = row.text().to_string();
    row.set_text("");
    text
}

fn buttons(all: &[&gtk::Button]) -> gtk::Box {
    let row = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .margin_top(12)
        .build();
    for button in all {
        row.append(*button);
    }
    row
}

/// The rows for entering a key for the first time.
fn enter(sender: &ComponentSender<App>) -> adw::PreferencesGroup {
    let group = group("API Key", ADVICE);
    let key = secret("API key");
    let first = secret("Passphrase to lock it with");
    let again = secret("The passphrase again");
    for row in [&key, &first, &again] {
        group.add(row);
    }
    let save = button("Save the Key", &["suggested-action"]);
    let once = button("Use Without Saving", &[]);
    once.set_tooltip_text(Some(
        "The key is held until the app closes or 15 minutes pass without use.",
    ));
    {
        let (key, first, again, sender) =
            (key.clone(), first.clone(), again.clone(), sender.clone());
        save.connect_clicked(move |_| {
            let typed = ApiKey::new(take(&key));
            let passphrase = Passphrase::new(take(&first));
            let repeated = Passphrase::new(take(&again));
            let message = match (typed, passphrase, repeated) {
                (None, _, _) => Msg::KeyRefused("That is not an API key."),
                (_, None, _) | (_, _, None) => Msg::KeyRefused("Type the passphrase twice."),
                (Some(_), Some(a), Some(b)) if !a.same_as(&b) => {
                    Msg::KeyRefused("The two passphrases differ.")
                }
                (Some(_), Some(a), _) if !a.long_enough() => {
                    Msg::KeyRefused("The passphrase needs at least 12 characters.")
                }
                (Some(key), Some(passphrase), _) => Msg::KeySave(key, passphrase),
            };
            sender.input(message);
        });
    }
    {
        let (first, again, sender) = (first.clone(), again.clone(), sender.clone());
        once.connect_clicked(move |_| {
            // Anything typed for a passphrase is not kept either.
            drop((take(&first), take(&again)));
            sender.input(match ApiKey::new(take(&key)) {
                Some(key) => Msg::KeyUse(key),
                None => Msg::KeyRefused("That is not an API key."),
            });
        });
    }
    group.add(&buttons(&[&save, &once]));
    debug_assert_eq!(MIN_PASSPHRASE_CHARS, 12);
    group
}

/// The rows for a saved key that is locked.
fn unlock(sender: &ComponentSender<App>) -> adw::PreferencesGroup {
    let group = group(
        "API Key",
        "A key is saved. Type its passphrase to use it; it is forgotten again after \
         15 minutes without use.",
    );
    let passphrase = secret("Passphrase");
    group.add(&passphrase);
    let open = button("Unlock", &["suggested-action"]);
    let remove = button("Remove the Saved Key", &["destructive-action"]);
    let ask = {
        let (passphrase, sender) = (passphrase.clone(), sender.clone());
        move || {
            sender.input(match Passphrase::new(take(&passphrase)) {
                Some(passphrase) => Msg::KeyUnlock(passphrase),
                None => Msg::KeyRefused("Type the passphrase."),
            });
        }
    };
    let on_enter = ask.clone();
    passphrase.connect_entry_activated(move |_| on_enter());
    open.connect_clicked(move |_| ask());
    let s = sender.clone();
    remove.connect_clicked(move |_| s.input(Msg::KeyRemove));
    group.add(&buttons(&[&open, &remove]));
    group
}

/// The model that reads the photos, and the two ways to try it.
fn model(chosen: &str, sender: &ComponentSender<App>) -> adw::PreferencesGroup {
    let group = group(
        "Model",
        "The dearer models read small or awkward print more surely. Try them on photos \
         of a book or two before choosing: the trial sends the same photos to each \
         model and shows what each read, saving nothing.",
    );
    let names: Vec<&str> = MODELS.iter().map(|(_, name)| *name).collect();
    let row = adw::ComboRow::builder()
        .title("Model for reading photos")
        .model(&gtk::StringList::new(&names))
        .build();
    let at = MODELS.iter().position(|(id, _)| *id == chosen).unwrap_or(0);
    row.set_selected(u32::try_from(at).unwrap_or(0));
    let s = sender.clone();
    row.connect_selected_notify(move |row| {
        let picked = usize::try_from(row.selected())
            .ok()
            .and_then(|at| MODELS.get(at));
        if let Some((id, _)) = picked {
            s.input(Msg::SetModel(id));
        }
    });
    group.add(&row);
    let test = button("Test the Key", &[]);
    test.set_tooltip_text(Some(
        "Sends a few words to the chosen model. Costs a fraction of a cent.",
    ));
    let s = sender.clone();
    test.connect_clicked(move |_| s.input(Msg::KeyTest));
    let trial = button("Try on Photos…", &[]);
    trial.set_tooltip_text(Some(
        "Choose the photos of one book. Each of the three models reads them.",
    ));
    let s = sender.clone();
    trial.connect_clicked(move |_| s.input(Msg::TrialChoose));
    group.add(&buttons(&[&test, &trial]));
    group
}

/// The rows for a key in use.
fn in_use(saved: bool, sender: &ComponentSender<App>) -> adw::PreferencesGroup {
    let group = group("API Key", "");
    let row = adw::ActionRow::builder().title("A key is in use").build();
    row.set_subtitle(if saved {
        "It is forgotten after 15 minutes without use; the passphrase brings it back."
    } else {
        "It is not saved, and is forgotten when the app closes or after 15 minutes without use."
    });
    group.add(&row);
    let lock = button(if saved { "Lock Now" } else { "Forget the Key" }, &[]);
    let s = sender.clone();
    lock.connect_clicked(move |_| s.input(Msg::KeyLock));
    if saved {
        let remove = button("Remove the Saved Key", &["destructive-action"]);
        let s = sender.clone();
        remove.connect_clicked(move |_| s.input(Msg::KeyRemove));
        group.add(&buttons(&[&lock, &remove]));
    } else {
        group.add(&buttons(&[&lock]));
    }
    group
}

/// What the month has cost and the ceiling on it.
fn spending(month: &MonthSpending, sender: &ComponentSender<App>) -> adw::PreferencesGroup {
    let group = group(
        "Spending",
        "Before each request the app adds up the month and sends nothing that could \
         pass the ceiling. The figures are the app's own count at published prices; \
         the Console has the bill.",
    );
    let spent = adw::ActionRow::builder().title("This month").build();
    let requests = match month.requests {
        1 => "1 request".to_owned(),
        n => format!("{n} requests"),
    };
    spent.set_subtitle(&format!("{} in {requests}", month.spent));
    group.add(&spent);
    let ceiling = adw::SpinRow::with_range(0.0, 1000.0, 1.0);
    ceiling.set_title("Monthly ceiling, in US dollars");
    // Whole dollars are offered; a ceiling is a round number.
    ceiling.set_value((month.ceiling.0 / 1_000_000) as f64);
    let s = sender.clone();
    ceiling.connect_value_notify(move |row| {
        let dollars = row.value().clamp(0.0, 1000.0).round() as u32;
        s.input(Msg::SetCeiling(dollars * 100));
    });
    group.add(&ceiling);
    group
}

/// The page. While `busy`, the key is being locked or unlocked, which
/// takes about a second, and nothing can be pressed.
pub fn page(
    held: Held,
    month: Option<&MonthSpending>,
    chosen_model: &str,
    busy: bool,
    sender: &ComponentSender<App>,
) -> gtk::Widget {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(24)
        .margin_top(18)
        .margin_bottom(24)
        .margin_start(18)
        .margin_end(18)
        .build();
    column.append(
        &gtk::Label::builder()
            .label(ABOUT)
            .use_markup(false)
            .wrap(true)
            .xalign(0.0)
            .build(),
    );
    if busy {
        let working = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        working.append(&adw::Spinner::new());
        working.append(&gtk::Label::new(Some("Working on the key…")));
        column.append(&working);
    } else {
        column.append(&match held {
            Held::Nothing => enter(sender),
            Held::Locked => unlock(sender),
            Held::Unlocked { saved } => in_use(saved, sender),
        });
        if matches!(held, Held::Unlocked { .. }) {
            column.append(&model(chosen_model, sender));
        }
    }
    if let Some(month) = month {
        column.append(&spending(month, sender));
    }
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(
            &adw::Clamp::builder()
                .maximum_size(750)
                .child(&column)
                .build(),
        )
        .vexpand(true)
        .build()
        .upcast()
}
