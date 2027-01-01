//! The page for gathering citations to copy together: while it is
//! open, each entry clicked in the list is added to it.

use adw::prelude::*;
use relm4::ComponentSender;
use works_core::WorkId;
use works_core::mla::Citation;

use crate::app::{App, Msg};
use crate::citation::CitationText;

/// What the copy button says for `count` citations.
fn copy_label(count: usize) -> String {
    match count {
        1 => "Copy 1 Citation".to_owned(),
        count => format!("Copy {count} Citations"),
    }
}

/// The page, holding `chosen` in the order they were chosen.
pub fn page(chosen: &[(WorkId, Citation)], sender: &ComponentSender<App>) -> gtk::Widget {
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
            .label("Selected Citations")
            .xalign(0.0)
            .css_classes(["title-2"])
            .build(),
    );
    column.append(
        &gtk::Label::builder()
            .label(
                "Click an entry in the list to add its citation here. They are copied together, \
                 in the order below.",
            )
            .wrap(true)
            .xalign(0.0)
            .css_classes(["dim-label"])
            .build(),
    );

    let copy = gtk::Button::builder()
        .label(copy_label(chosen.len()))
        .css_classes(["suggested-action"])
        .sensitive(!chosen.is_empty())
        .build();
    let s = sender.clone();
    copy.connect_clicked(move |_| s.input(Msg::ChosenCopy));
    let all = gtk::Button::builder()
        .label("Add All Shown")
        .tooltip_text("Add every entry now in the list")
        .build();
    let s = sender.clone();
    all.connect_clicked(move |_| s.input(Msg::ChosenAddShown));
    let sort = gtk::Button::builder()
        .label("Sort by Author")
        .tooltip_text("Put them in alphabetical order, as in a list of works cited")
        .sensitive(chosen.len() > 1)
        .build();
    let s = sender.clone();
    sort.connect_clicked(move |_| s.input(Msg::ChosenSort));
    let clear = gtk::Button::builder()
        .label("Clear")
        .sensitive(!chosen.is_empty())
        .build();
    let s = sender.clone();
    clear.connect_clicked(move |_| s.input(Msg::ChosenClear));
    // The buttons go onto a second line where the pane is narrow.
    let buttons = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(8)
        .row_spacing(8)
        .max_children_per_line(4)
        .homogeneous(false)
        .build();
    buttons.insert(&copy, -1);
    buttons.insert(&all, -1);
    buttons.insert(&sort, -1);
    buttons.insert(&clear, -1);
    column.append(&buttons);

    if chosen.is_empty() {
        column.append(
            &gtk::Label::builder()
                .label("Nothing is selected yet.")
                .margin_top(24)
                .css_classes(["dim-label"])
                .build(),
        );
    } else {
        let rows = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .build();
        for (work, citation) in chosen {
            let text = CitationText::new();
            text.set(citation);
            let remove = gtk::Button::builder()
                .icon_name("list-remove-symbolic")
                .tooltip_text("Take This Citation Off")
                .valign(gtk::Align::Center)
                .css_classes(["flat"])
                .build();
            let (work, s) = (*work, sender.clone());
            remove.connect_clicked(move |_| s.input(Msg::ChosenRemove(work)));
            let row = gtk::Box::builder()
                .orientation(gtk::Orientation::Horizontal)
                .spacing(12)
                .margin_top(8)
                .margin_bottom(8)
                .margin_start(12)
                .margin_end(6)
                .build();
            row.append(&text);
            row.append(&remove);
            rows.append(
                &gtk::ListBoxRow::builder()
                    .activatable(false)
                    .child(&row)
                    .build(),
            );
        }
        column.append(&rows);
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

#[cfg(test)]
mod tests {
    use super::copy_label;

    #[test]
    fn the_copy_button_counts_naturally() {
        assert_eq!(copy_label(0), "Copy 0 Citations");
        assert_eq!(copy_label(1), "Copy 1 Citation");
        assert_eq!(copy_label(7), "Copy 7 Citations");
    }
}
