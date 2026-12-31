//! The list of entries: headings and citations in one scrolling
//! column. Rows are made only for what is on screen and reused as the
//! list scrolls, so it stays quick however long the list is.

use std::rc::Rc;

use gtk::gio;
use gtk::glib::BoxedAnyObject;
use gtk::prelude::*;
use works_core::ReadingId;
use works_core::mla::Citation;

use crate::citation::CitationText;

/// One row of the list.
pub enum Row {
    /// A heading: a year, a kind of work, a category.
    Heading(String),
    /// One reading of a work, shown as the work's citation.
    Entry {
        reading: ReadingId,
        citation: Citation,
        /// Marked for the owner to look over.
        review: bool,
    },
}

/// The list and what it needs to be refilled.
pub struct List {
    pub view: gtk::ListView,
    store: gio::ListStore,
    selection: gtk::SingleSelection,
}

/// The widgets of one row: a heading and a citation, of which one is
/// shown.
fn row_widgets() -> gtk::Box {
    let heading = gtk::Label::builder()
        .xalign(0.0)
        .use_markup(false)
        .css_classes(["title-4", "list-heading"])
        .build();
    let citation = CitationText::new();
    let mark = gtk::Image::builder()
        .icon_name("dialog-question-symbolic")
        .tooltip_text("Kept as written; needs review")
        .valign(gtk::Align::Start)
        .css_classes(["dim-label"])
        .build();
    let entry = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    entry.append(&citation);
    entry.append(&mark);
    let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
    row.append(&heading);
    row.append(&entry);
    row
}

impl List {
    /// A new, empty list. `on_select` is told the reading selected, or
    /// nothing when the selection is cleared.
    pub fn new(on_select: impl Fn(Option<ReadingId>) + 'static) -> Self {
        let store = gio::ListStore::new::<BoxedAnyObject>();
        let selection = gtk::SingleSelection::builder()
            .model(&store)
            .autoselect(false)
            .can_unselect(true)
            .build();

        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                item.set_child(Some(&row_widgets()));
            }
        });
        factory.connect_bind(|_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let (Some(data), Some(row)) = (
                item.item().and_downcast::<BoxedAnyObject>(),
                item.child().and_downcast::<gtk::Box>(),
            ) else {
                return;
            };
            let (Some(heading), Some(entry)) = (
                row.first_child().and_downcast::<gtk::Label>(),
                row.last_child().and_downcast::<gtk::Box>(),
            ) else {
                return;
            };
            let data = data.borrow::<Row>();
            let is_entry = matches!(*data, Row::Entry { .. });
            heading.set_visible(!is_entry);
            entry.set_visible(is_entry);
            // A heading is not something to select or open.
            item.set_selectable(is_entry);
            item.set_activatable(is_entry);
            match &*data {
                Row::Heading(text) => heading.set_label(text),
                Row::Entry {
                    citation, review, ..
                } => {
                    if let Some(text) = entry.first_child().and_downcast::<CitationText>() {
                        text.set(citation);
                    }
                    if let Some(mark) = entry.last_child() {
                        mark.set_visible(*review);
                    }
                }
            }
        });

        let on_select = Rc::new(on_select);
        selection.connect_selected_item_notify(move |selection| {
            let reading = selection
                .selected_item()
                .and_downcast::<BoxedAnyObject>()
                .and_then(|data| match &*data.borrow::<Row>() {
                    Row::Entry { reading, .. } => Some(*reading),
                    Row::Heading(_) => None,
                });
            on_select(reading);
        });

        let view = gtk::ListView::builder()
            .model(&selection)
            .factory(&factory)
            .css_classes(["entries"])
            .build();
        Self {
            view,
            store,
            selection,
        }
    }

    /// Shows `rows`, keeping `keep` selected if it is among them.
    pub fn show(&self, rows: Vec<Row>, keep: Option<ReadingId>) {
        let selected = rows
            .iter()
            .position(|row| matches!(row, Row::Entry { reading, .. } if Some(*reading) == keep));
        let items: Vec<BoxedAnyObject> = rows.into_iter().map(BoxedAnyObject::new).collect();
        self.store.splice(0, self.store.n_items(), &items);
        let position = selected
            .and_then(|index| u32::try_from(index).ok())
            .unwrap_or(gtk::INVALID_LIST_POSITION);
        self.selection.set_selected(position);
    }

    /// Clears the selection.
    pub fn unselect(&self) {
        self.selection.set_selected(gtk::INVALID_LIST_POSITION);
    }
}
