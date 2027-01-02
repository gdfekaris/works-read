//! The filter panel: narrowing the list by what an entry is (its
//! year, kind, format, category, rating) and by what it lacks.
//!
//! The panel only reports what was chosen. The options themselves are
//! the app's, and after every change the app tells the panel to show
//! them again, so the two cannot drift apart.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use works_core::library::view::{Credited, Offered, Options, Rated};
use works_core::{Format, PersonName, Rating, WorkType, Year};

/// One change asked for in the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Filter {
    Year(Option<Year>),
    Kind(Option<WorkType>),
    Format(Option<Format>),
    Category(Option<String>),
    Rating(Option<Rated>),
    Review(bool),
    NoDescription(bool),
    NoCategories(bool),
    /// Only what credits this person. Chosen from an entry's page or
    /// the People page, not in the panel: there are too many names
    /// for a list to pick from.
    Person(Option<PersonName>),
    Clear,
}

impl Filter {
    /// Makes the change in `options`.
    pub fn apply(self, options: &mut Options) {
        match self {
            Self::Year(year) => options.year = year,
            Self::Kind(kind) => options.kind = kind,
            Self::Format(format) => options.format = format,
            Self::Category(category) => options.category = category,
            Self::Rating(rating) => options.rating = rating,
            Self::Review(only) => options.review_only = only,
            Self::NoDescription(only) => options.no_description = only,
            Self::NoCategories(only) => options.no_categories = only,
            Self::Person(person) => options.person = person,
            Self::Clear => options.clear_filters(),
        }
    }
}

/// The ratings offered, in order, after "Any rating".
pub const RATINGS: &[(&str, u8)] = &[
    ("5 stars", 5),
    ("4 stars or more", 4),
    ("3 stars or more", 3),
    ("2 stars or more", 2),
    ("Rated", 1),
    ("Not rated", 0),
];

pub fn rated(stars: u8) -> Option<Rated> {
    match stars {
        0 => Some(Rated::Not),
        stars => Rating::new(i64::from(stars)).ok().map(Rated::AtLeast),
    }
}

/// What a format is called in the panel.
pub fn format_name(format: Format) -> &'static str {
    match format {
        Format::Print => "Print",
        Format::Ebook => "E-book",
        Format::Audiobook => "Audiobook",
    }
}

/// What the panel's button says with `on` filters on.
pub fn button_label(on: usize) -> String {
    match on {
        0 => "Filters".to_owned(),
        on => format!("Filters ({on})"),
    }
}

/// One person's place on the list in a line: how much of theirs is
/// there, over which years, and in what parts.
pub fn credited_words(credited: &Credited) -> String {
    let works = match credited.works {
        1 => "1 work".to_owned(),
        works => format!("{works} works"),
    };
    let (first, last) = credited.years;
    let years = if first == last {
        format!("read {first}")
    } else {
        format!("read {first} to {last}")
    };
    let mut said = format!("{works}, {years}");
    // One part in everything needs no count: the number is above.
    match credited.roles.as_slice() {
        [(role, _)] => {
            said.push_str("  ·  ");
            said.push_str(crate::details::role_word(*role));
        }
        roles => {
            for (role, count) in roles {
                said.push_str(&format!(
                    "  ·  {} {count}",
                    crate::details::role_word(*role)
                ));
            }
        }
    }
    said
}

/// What the page that stands in for an empty list says.
pub fn nothing_found(options: &Options) -> &'static str {
    match (options.filtered(), options.search.trim().is_empty()) {
        (false, _) => "No entry matches what you searched for.",
        (true, true) => "No entry matches the filters that are on.",
        (true, false) => "No entry matches what you searched for with the filters that are on.",
    }
}

/// A labelled drop-down.
fn choice(label: &str, first: &str) -> (gtk::Box, gtk::DropDown) {
    let drop = gtk::DropDown::from_strings(&[first]);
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

pub struct Filters {
    pub button: gtk::MenuButton,
    years: gtk::DropDown,
    kinds: gtk::DropDown,
    formats: gtk::DropDown,
    categories: gtk::DropDown,
    ratings: gtk::DropDown,
    review: gtk::CheckButton,
    no_description: gtk::CheckButton,
    no_categories: gtk::CheckButton,
    clear: gtk::Button,
    /// What the drop-downs now offer, by which a place in one is read.
    offered: Rc<RefCell<Offered>>,
    /// Set while the panel is being made to show the options, when a
    /// change in it is the app's doing and not a choice to report.
    showing: Rc<Cell<bool>>,
}

impl Filters {
    /// The panel and its button. `tell` is given each change chosen.
    pub fn new(tell: impl Fn(Filter) + Clone + 'static) -> Self {
        let (year_row, years) = choice("Year", "All years");
        let (kind_row, kinds) = choice("Kind", "Any kind");
        let (format_row, formats) = choice("Format", "Any format");
        let (category_row, categories) = choice("Category", "Any category");
        let (rating_row, ratings) = choice("Rating", "Any rating");
        let mut names = vec!["Any rating"];
        names.extend(RATINGS.iter().map(|(name, _)| *name));
        ratings.set_model(Some(&gtk::StringList::new(&names)));
        let review = gtk::CheckButton::with_label("Only what needs review");
        let no_description = gtk::CheckButton::with_label("Without a description");
        let no_categories = gtk::CheckButton::with_label("Without categories");
        let clear = gtk::Button::builder()
            .label("Clear Filters")
            .sensitive(false)
            .margin_top(4)
            .build();
        let panel = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_top(10)
            .margin_bottom(10)
            .margin_start(10)
            .margin_end(10)
            .build();
        for row in [
            &year_row,
            &kind_row,
            &format_row,
            &category_row,
            &rating_row,
        ] {
            panel.append(row);
        }
        for check in [&review, &no_description, &no_categories] {
            panel.append(check);
        }
        panel.append(&clear);

        let offered = Rc::new(RefCell::new(Offered::default()));
        let showing = Rc::new(Cell::new(false));
        // The first place in a drop-down is "any"; the rest are what
        // is offered, in its order.
        let place = |drop: &gtk::DropDown| (drop.selected() as usize).checked_sub(1);
        let heard = |drop: &gtk::DropDown, read: fn(&Offered, Option<usize>) -> Filter| {
            let (offered, showing, tell) = (offered.clone(), showing.clone(), tell.clone());
            drop.connect_selected_notify(move |drop| {
                if !showing.get() {
                    tell(read(&offered.borrow(), place(drop)));
                }
            });
        };
        heard(&years, |offered, at| {
            Filter::Year(
                at.and_then(|at| offered.years.get(at))
                    .map(|(year, _)| *year),
            )
        });
        heard(&kinds, |offered, at| {
            Filter::Kind(
                at.and_then(|at| offered.kinds.get(at))
                    .map(|(kind, _)| *kind),
            )
        });
        heard(&formats, |offered, at| {
            Filter::Format(
                at.and_then(|at| offered.formats.get(at))
                    .map(|(format, _)| *format),
            )
        });
        heard(&categories, |offered, at| {
            Filter::Category(
                at.and_then(|at| offered.categories.get(at))
                    .map(|(name, _)| name.clone()),
            )
        });
        heard(&ratings, |_, at| {
            Filter::Rating(
                at.and_then(|at| RATINGS.get(at))
                    .and_then(|(_, stars)| rated(*stars)),
            )
        });
        let checked = |check: &gtk::CheckButton, filter: fn(bool) -> Filter| {
            let (showing, tell) = (showing.clone(), tell.clone());
            check.connect_toggled(move |check| {
                if !showing.get() {
                    tell(filter(check.is_active()));
                }
            });
        };
        checked(&review, Filter::Review);
        checked(&no_description, Filter::NoDescription);
        checked(&no_categories, Filter::NoCategories);
        clear.connect_clicked(move |_| tell(Filter::Clear));

        let button = gtk::MenuButton::builder()
            .label(button_label(0))
            .tooltip_text("Show Only Some Entries")
            .popover(&gtk::Popover::builder().child(&panel).build())
            .build();
        Self {
            button,
            years,
            kinds,
            formats,
            categories,
            ratings,
            review,
            no_description,
            no_categories,
            clear,
            offered,
            showing,
        }
    }

    /// Makes the panel show `options`, offering what the list now has.
    /// A choice the list no longer has anything for is taken off, in
    /// `options` too, since it could not be seen to be turned off.
    /// `review` is whether the choice of what needs review is worth
    /// offering.
    pub fn show(&self, offered: Offered, review: bool, options: &mut Options) {
        if let Some(year) = options.year
            && !offered.years.iter().any(|(y, _)| *y == year)
        {
            options.year = None;
        }
        if let Some(kind) = options.kind
            && !offered.kinds.iter().any(|(k, _)| *k == kind)
        {
            options.kind = None;
        }
        if let Some(format) = options.format
            && !offered.formats.iter().any(|(f, _)| *f == format)
        {
            options.format = None;
        }
        let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
        if let Some(category) = &options.category
            && !offered.categories.iter().any(|(c, _)| same(c, category))
        {
            options.category = None;
        }

        self.showing.set(true);
        // The lists are made again only when what they offer changed:
        // not under the hand that has just chosen from one.
        let changed = *self.offered.borrow() != offered;
        let fill = |drop: &gtk::DropDown, any: &str, names: Vec<String>, chosen: Option<usize>| {
            if changed {
                let mut all = vec![any.to_owned()];
                all.extend(names);
                let all: Vec<&str> = all.iter().map(String::as_str).collect();
                drop.set_model(Some(&gtk::StringList::new(&all)));
            }
            let place = chosen.and_then(|at| u32::try_from(at + 1).ok());
            drop.set_selected(place.unwrap_or(0));
        };
        fill(
            &self.years,
            "All years",
            (offered.years.iter())
                .map(|(year, count)| format!("{year} ({count})"))
                .collect(),
            (options.year).and_then(|year| offered.years.iter().position(|(y, _)| *y == year)),
        );
        fill(
            &self.kinds,
            "Any kind",
            (offered.kinds.iter())
                .map(|(kind, count)| {
                    format!("{} ({count})", works_core::export::type_heading(*kind))
                })
                .collect(),
            (options.kind).and_then(|kind| offered.kinds.iter().position(|(k, _)| *k == kind)),
        );
        fill(
            &self.formats,
            "Any format",
            (offered.formats.iter())
                .map(|(format, count)| format!("{} ({count})", format_name(*format)))
                .collect(),
            (options.format)
                .and_then(|format| offered.formats.iter().position(|(f, _)| *f == format)),
        );
        fill(
            &self.categories,
            "Any category",
            (offered.categories.iter())
                .map(|(name, count)| format!("{name} ({count})"))
                .collect(),
            (options.category.as_ref()).and_then(|category| {
                (offered.categories.iter()).position(|(c, _)| same(c, category))
            }),
        );
        let stars = options.rating.map(|rated| match rated {
            Rated::AtLeast(rating) => rating.get(),
            Rated::Not => 0,
        });
        let place = stars
            .and_then(|stars| RATINGS.iter().position(|(_, s)| *s == stars))
            .and_then(|at| u32::try_from(at + 1).ok());
        self.ratings.set_selected(place.unwrap_or(0));
        self.review.set_active(options.review_only);
        // With nothing to review, the choice would only be clutter.
        self.review.set_visible(review);
        self.no_description.set_active(options.no_description);
        self.no_categories.set_active(options.no_categories);
        *self.offered.borrow_mut() = offered;
        self.showing.set(false);

        let on = options.filters();
        self.button.set_label(&button_label(on));
        self.clear.set_sensitive(on > 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_made_in_the_options_and_clear_takes_them_all_off() {
        let mut options = Options {
            search: "tide".to_owned(),
            ..Options::default()
        };
        Filter::Kind(Some(WorkType::Film)).apply(&mut options);
        Filter::Format(Some(Format::Audiobook)).apply(&mut options);
        Filter::Category(Some("Travel".to_owned())).apply(&mut options);
        Filter::Rating(rated(0)).apply(&mut options);
        Filter::Review(true).apply(&mut options);
        Filter::NoDescription(true).apply(&mut options);
        Filter::NoCategories(true).apply(&mut options);
        Filter::Year(Year::new(2020).ok()).apply(&mut options);
        assert_eq!(options.filters(), 8);
        assert_eq!(options.rating, Some(Rated::Not));
        Filter::Kind(None).apply(&mut options);
        assert_eq!(options.filters(), 7);
        Filter::Clear.apply(&mut options);
        assert_eq!(options.filters(), 0);
        assert_eq!(options.search, "tide");
    }

    #[test]
    fn every_rating_offered_is_one_that_can_be_asked_for() {
        for (name, stars) in RATINGS {
            assert!(rated(*stars).is_some(), "{name}");
        }
        assert_eq!(rated(4), Some(Rated::AtLeast(Rating::new(4).unwrap())));
        assert_eq!(rated(9), None);
    }

    #[test]
    fn a_persons_place_on_the_list_is_said_in_a_line() {
        use works_core::Role;
        let year = |y| Year::new(y).unwrap();
        let mut credited = Credited {
            works: 14,
            years: (year(2017), year(2026)),
            roles: vec![(Role::Writer, 12), (Role::Artist, 2)],
        };
        assert_eq!(
            credited_words(&credited),
            "14 works, read 2017 to 2026  ·  Writer 12  ·  Artist 2"
        );
        credited = Credited {
            works: 1,
            years: (year(2020), year(2020)),
            roles: vec![(Role::Translator, 1)],
        };
        assert_eq!(
            credited_words(&credited),
            "1 work, read 2020  ·  Translator"
        );
        let mut options = Options::default();
        Filter::Person(works_core::library::form::name_from_text("Okafor, Ada").ok())
            .apply(&mut options);
        assert_eq!(options.filters(), 1);
        Filter::Clear.apply(&mut options);
        assert_eq!(options.person, None);
    }

    #[test]
    fn the_button_and_the_empty_page_say_when_filters_are_on() {
        assert_eq!(button_label(0), "Filters");
        assert_eq!(button_label(2), "Filters (2)");
        let mut options = Options {
            search: "x".to_owned(),
            ..Options::default()
        };
        assert!(nothing_found(&options).ends_with("searched for."));
        options.no_description = true;
        assert!(nothing_found(&options).contains("searched for with the filters"));
        options.search = " ".to_owned();
        assert_eq!(
            nothing_found(&options),
            "No entry matches the filters that are on."
        );
    }
}
