//! The pages for keeping the list's publishers, people, and categories
//! in order: each is corrected once, here, for every work it is on.

use adw::prelude::*;
use relm4::ComponentSender;
use works_core::library::form::name_as_text;
use works_core::mla::publisher_by_rule;
use works_core::{Category, Line, Person};

use crate::app::{App, Msg};
use crate::filters::Filter;

/// A page: a few words on what it is for, then its rows.
fn page(about: &str, rows: &gtk::ListBox, nothing: &str) -> gtk::Widget {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(14)
        .margin_top(18)
        .margin_bottom(24)
        .margin_start(18)
        .margin_end(18)
        .build();
    column.append(
        &gtk::Label::builder()
            .label(about)
            .use_markup(false)
            .wrap(true)
            .xalign(0.0)
            .css_classes(["dim-label"])
            .build(),
    );
    if rows.first_child().is_some() {
        column.append(rows);
    } else {
        column.append(
            &gtk::Label::builder()
                .label(nothing)
                .margin_top(24)
                .css_classes(["dim-label"])
                .build(),
        );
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

fn rows() -> gtk::ListBox {
    gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build()
}

/// A row to correct one line of text, with a button to apply it. Its
/// caption is shown as it is.
fn row(caption: &str, text: &str) -> adw::EntryRow {
    let row = adw::EntryRow::builder()
        .use_markup(false)
        .show_apply_button(true)
        .build();
    row.set_title(caption);
    row.set_text(text);
    row
}

fn works(count: usize) -> String {
    if count == 1 {
        "1 work".to_owned()
    } else {
        format!("{count} works")
    }
}

/// Each publisher as printed, to give the short form it is cited by.
pub fn publishers(
    all: &[(Line, Option<Line>, usize)],
    sender: &ComponentSender<App>,
) -> gtk::Widget {
    let list = rows();
    for (printed, short, count) in all {
        let caption = format!(
            "{printed}  ·  {}  ·  by rule: {}",
            works(*count),
            publisher_by_rule(printed.as_str())
        );
        let entry = row(&caption, short.as_ref().map_or("", Line::as_str));
        let (printed, sender) = (printed.clone(), sender.clone());
        entry.connect_apply(move |entry| {
            sender.input(Msg::SetPublisherShort(printed.clone(), entry.text().into()));
        });
        list.append(&entry);
    }
    page(
        "Each publisher's name as printed. Type the short form a citation should give, such as \
         a surname alone, and press the tick. Left empty, the name is shortened by rule, as shown.",
        &list,
        "No work on the list names a publisher.",
    )
}

/// Each person, to correct the name everywhere at once.
pub fn people(
    all: &[Person],
    credits: &std::collections::BTreeMap<works_core::PersonId, usize>,
    sender: &ComponentSender<App>,
) -> gtk::Widget {
    let list = rows();
    for person in all {
        let count = credits.get(&person.id).copied().unwrap_or(0);
        let entry = row(&works(count), &name_as_text(&person.name));
        if count > 0 {
            let show = gtk::Button::builder()
                .icon_name("view-list-symbolic")
                .tooltip_text("Show Everything That Credits This Person")
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build();
            let (name, sender) = (person.name.clone(), sender.clone());
            show.connect_clicked(move |_| {
                sender.input(Msg::Filter(Filter::Person(Some(name.clone()))));
            });
            entry.add_suffix(&show);
        }
        let (id, sender) = (person.id, sender.clone());
        entry.connect_apply(move |entry| {
            sender.input(Msg::RenamePerson(id, entry.text().into()));
        });
        list.append(&entry);
    }
    page(
        "Everyone credited on the list. Write a person family name first, \"Family, Given\"; an \
         organisation or a single name as it stands. Giving someone exactly the name of another \
         makes the two one person.",
        &list,
        "Nobody is credited on the list yet.",
    )
}

/// The owner's categories, to rename or remove.
pub fn categories(all: &[Category], sender: &ComponentSender<App>) -> gtk::Widget {
    let list = rows();
    for category in all {
        let entry = row("Category", category.name.as_str());
        let remove = gtk::Button::builder()
            .icon_name("user-trash-symbolic")
            .tooltip_text("Remove This Category")
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        let (id, s) = (category.id, sender.clone());
        remove.connect_clicked(move |_| s.input(Msg::RemoveCategory(id)));
        entry.add_suffix(&remove);
        let s = sender.clone();
        entry.connect_apply(move |entry| {
            s.input(Msg::RenameCategory(id, entry.text().into()));
        });
        list.append(&entry);
    }
    page(
        "Your own headings for grouping works. A work is filed under a category on its form. \
         Removing a category leaves its works on the list, unfiled.",
        &list,
        "There are no categories yet. Type one on a work's form to make it.",
    )
}

#[cfg(test)]
mod tests {
    use super::works;

    #[test]
    fn a_count_of_works_reads_naturally() {
        assert_eq!(works(0), "0 works");
        assert_eq!(works(1), "1 work");
        assert_eq!(works(12), "12 works");
    }
}
