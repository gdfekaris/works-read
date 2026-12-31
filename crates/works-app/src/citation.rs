//! A widget that sets one citation as a paragraph: wrapped to the
//! width it is given, the title in italics, and the second and later
//! lines set in, as the lines of a citation are.
//!
//! GTK's label cannot set a paragraph's later lines in, and its text
//! view cannot say how tall it will be at a given width, which a row
//! of a list must. So this draws the text itself, with Pango, and
//! answers for its own height.

use std::cell::RefCell;

use gtk::glib;
use gtk::pango;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use works_core::mla::Citation;

/// How far the second and later lines are set in, in pixels.
const HANGING_INDENT: i32 = 28;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct CitationText {
        pub citation: RefCell<Citation>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CitationText {
        const NAME: &'static str = "WorksReadCitationText";
        type Type = super::CitationText;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for CitationText {}

    impl CitationText {
        /// The citation laid out at `width` pixels, or unwrapped if no
        /// width is given.
        pub fn layout(&self, width: Option<i32>) -> pango::Layout {
            let widget = self.obj();
            let citation = self.citation.borrow();
            let layout = widget.create_pango_layout(Some(&citation.plain()));
            // The italics, by where each italic stretch lies in the
            // text. The text itself is only ever text.
            let attributes = pango::AttrList::new();
            let mut at = 0u32;
            for span in citation.spans() {
                let end = at + u32::try_from(span.text.len()).unwrap_or(0);
                if span.italic {
                    let mut italic = pango::AttrInt::new_style(pango::Style::Italic);
                    italic.set_start_index(at);
                    italic.set_end_index(end);
                    attributes.insert(italic);
                }
                at = end;
            }
            layout.set_attributes(Some(&attributes));
            layout.set_wrap(pango::WrapMode::WordChar);
            layout.set_indent(-HANGING_INDENT * pango::SCALE);
            if let Some(width) = width {
                layout.set_width(width.max(1) * pango::SCALE);
            }
            layout
        }
    }

    impl WidgetImpl for CitationText {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Horizontal {
                // It can be squeezed to a few words' width, and would
                // like to be one line.
                let (natural, _) = self.layout(None).pixel_size();
                (HANGING_INDENT * 4, natural.max(HANGING_INDENT * 4), -1, -1)
            } else {
                let width = (for_size >= 0).then_some(for_size);
                let (_, height) = self.layout(width).pixel_size();
                (height, height, -1, -1)
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let layout = self.layout(Some(widget.width()));
            snapshot.append_layout(&layout, &widget.color());
        }
    }
}

glib::wrapper! {
    pub struct CitationText(ObjectSubclass<imp::CitationText>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for CitationText {
    fn default() -> Self {
        Self::new()
    }
}

impl CitationText {
    pub fn new() -> Self {
        let widget: Self = glib::Object::new();
        widget.set_hexpand(true);
        // So that the stylesheet can give citations a face of their own.
        widget.add_css_class("citation");
        widget.set_accessible_role(gtk::AccessibleRole::Paragraph);
        widget
    }

    /// Shows `citation`.
    pub fn set(&self, citation: &Citation) {
        self.imp().citation.replace(citation.clone());
        // What a screen reader says: the words, without the italics.
        self.update_property(&[gtk::accessible::Property::Label(&citation.plain())]);
        self.queue_resize();
    }
}
