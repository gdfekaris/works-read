//! The list as the window shows it: entries under headings, in an
//! order, narrowed by a search or a year.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::export::type_heading;
use crate::mla::{alphabetical, letters, title_key};
use crate::model::{Entry, PersonName};
use crate::{Format, Rating, Role, WorkId, WorkType, Year};

/// What the headings of the list are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grouping {
    /// The year each was finished, newest first.
    #[default]
    Year,
    /// The kind of work: books, films, and so on.
    Kind,
    /// The owner's categories. An entry in two is under both.
    Category,
    /// No headings: one list.
    None,
}

/// The order of entries under a heading.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// The order they were finished in, earliest first within a year
    /// and the newest year first.
    #[default]
    AsRead,
    /// By author, then title, as a list of works cited is.
    Author,
    /// By title, passing over an opening "A", "An", or "The".
    Title,
    /// By date of publication, oldest first.
    Published,
    /// By when the entry was added to the list, newest first.
    Added,
}

/// Which entries to show by the rating of the reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rated {
    /// Rated this or higher.
    AtLeast(Rating),
    /// Not rated at all.
    Not,
}

/// What to show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub grouping: Grouping,
    pub order: Order,
    /// Words to look for. An entry is shown if every word is somewhere
    /// in it.
    pub search: String,
    /// Only entries finished in this year.
    pub year: Option<Year>,
    /// Only entries marked for review.
    pub review_only: bool,
    /// Only works of this kind.
    pub kind: Option<WorkType>,
    /// Only works in this format.
    pub format: Option<Format>,
    /// Only works in the category of this name, capitals aside.
    pub category: Option<String>,
    /// Only readings rated so.
    pub rating: Option<Rated>,
    /// Only works that have no description.
    pub no_description: bool,
    /// Only works in no category.
    pub no_categories: bool,
    /// Only works that credit this person, in any role.
    pub person: Option<PersonName>,
}

impl Options {
    /// How many filters are on. The search is not one.
    pub fn filters(&self) -> usize {
        [
            self.year.is_some(),
            self.review_only,
            self.kind.is_some(),
            self.format.is_some(),
            self.category.is_some(),
            self.rating.is_some(),
            self.no_description,
            self.no_categories,
            self.person.is_some(),
        ]
        .into_iter()
        .filter(|on| *on)
        .count()
    }

    /// Whether anything but the search narrows the list.
    pub fn filtered(&self) -> bool {
        self.filters() > 0
    }

    /// Takes every filter off. The search, the headings, and the order
    /// stay as they are.
    pub fn clear_filters(&mut self) {
        *self = Self {
            grouping: self.grouping,
            order: self.order,
            search: std::mem::take(&mut self.search),
            ..Self::default()
        };
    }

    /// Whether the filters let an entry through. The search is apart.
    fn lets_through(&self, entry: &Entry) -> bool {
        let work = &entry.work.details;
        let rating = entry.reading.details.rating;
        self.year
            .is_none_or(|year| entry.reading.details.year_read == year)
            && (!self.review_only || work.needs_review)
            && self.kind.is_none_or(|kind| work.work_type == kind)
            && self.format.is_none_or(|format| work.format == format)
            && self.category.as_ref().is_none_or(|wanted| {
                let wanted = wanted.to_lowercase();
                (work.categories.iter()).any(|category| category.as_str().to_lowercase() == wanted)
            })
            && self.rating.is_none_or(|rated| match rated {
                Rated::AtLeast(least) => rating.is_some_and(|rating| rating >= least),
                Rated::Not => rating.is_none(),
            })
            && (!self.no_description || work.description.is_none())
            && (!self.no_categories || work.categories.is_empty())
            && (self.person.as_ref())
                .is_none_or(|person| work.contributors.iter().any(|c| c.name == *person))
    }
}

/// One person's place on the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credited {
    /// How many works credit them. A work read twice is one.
    pub works: usize,
    /// The first and the last year a work of theirs was finished.
    pub years: (Year, Year),
    /// How many works credit them in each role, in the order roles
    /// are always listed.
    pub roles: Vec<(Role, usize)>,
}

/// What `entries` hold of `person`, or nothing if no work credits
/// them.
pub fn credited(entries: &[Entry], person: &PersonName) -> Option<Credited> {
    let mut works: BTreeMap<WorkId, &Entry> = BTreeMap::new();
    let mut years: Option<(Year, Year)> = None;
    for entry in entries {
        if (entry.work.details.contributors.iter()).any(|c| c.name == *person) {
            works.insert(entry.work.id, entry);
            let year = entry.reading.details.year_read;
            years = Some(years.map_or((year, year), |(first, last)| {
                (first.min(year), last.max(year))
            }));
        }
    }
    let roles = (Role::ALL.iter())
        .map(|role| {
            let held = |entry: &&&Entry| {
                (entry.work.details.contributors.iter())
                    .any(|c| c.name == *person && c.role == *role)
            };
            (*role, works.values().filter(held).count())
        })
        .filter(|(_, count)| *count > 0)
        .collect();
    Some(Credited {
        works: works.len(),
        years: years?,
        roles,
    })
}

/// What the filters can offer for a list: the kinds, formats, and
/// categories that occur in it, each with how many entries have it.
/// A choice that would find nothing is not offered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offered {
    /// Newest first.
    pub years: Vec<(Year, usize)>,
    /// In the order kinds are always listed.
    pub kinds: Vec<(WorkType, usize)>,
    pub formats: Vec<(Format, usize)>,
    /// In alphabetical order, capitals aside.
    pub categories: Vec<(String, usize)>,
}

/// What the filters offer for `entries`.
pub fn offered(entries: &[Entry]) -> Offered {
    let mut categories: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for entry in entries {
        for category in &entry.work.details.categories {
            categories
                .entry(category.as_str().to_lowercase())
                .or_insert_with(|| (category.to_string(), 0))
                .1 += 1;
        }
    }
    Offered {
        years: years(entries),
        kinds: (WorkType::ALL.iter())
            .map(|kind| {
                let found = |entry: &&Entry| entry.work.details.work_type == *kind;
                (*kind, entries.iter().filter(found).count())
            })
            .filter(|(_, count)| *count > 0)
            .collect(),
        formats: (Format::ALL.iter())
            .map(|format| {
                let found = |entry: &&Entry| entry.work.details.format == *format;
                (*format, entries.iter().filter(found).count())
            })
            .filter(|(_, count)| *count > 0)
            .collect(),
        categories: categories.into_values().collect(),
    }
}

/// A heading and the entries under it, each given by its place in the
/// list of entries the view was made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// Nothing when the list has no headings.
    pub heading: Option<String>,
    pub rows: Vec<usize>,
}

fn name_words(name: &PersonName, out: &mut String) {
    match name {
        PersonName::Personal {
            family,
            given,
            suffix,
        } => {
            for part in [Some(family), given.as_ref(), suffix.as_ref()]
                .into_iter()
                .flatten()
            {
                out.push_str(part.as_str());
                out.push(' ');
            }
        }
        PersonName::Literal(name) => {
            out.push_str(name.as_str());
            out.push(' ');
        }
    }
}

/// Everything about an entry that a search looks through, as words
/// reduced to plain lower-case letters: its titles, the people
/// credited, its publisher, series, description, notes, and its
/// citation if that
/// was typed by hand.
fn searchable(entry: &Entry) -> Vec<String> {
    let work = &entry.work.details;
    let mut text = String::new();
    let optional = [
        &work.subtitle,
        &work.container_title,
        &work.publisher,
        &work.publisher_short,
        &work.publication_city,
        &work.series,
        &work.citation_override,
    ];
    text.push_str(work.title.as_str());
    text.push(' ');
    for field in optional.into_iter().flatten() {
        text.push_str(field.as_str());
        text.push(' ');
    }
    for contributor in &work.contributors {
        name_words(&contributor.name, &mut text);
    }
    for category in &work.categories {
        text.push_str(category.as_str());
        text.push(' ');
    }
    for notes in [&work.description, &work.notes, &entry.reading.details.notes]
        .into_iter()
        .flatten()
    {
        text.push_str(notes.as_str());
        text.push(' ');
    }
    text.push_str(&entry.reading.details.year_read.to_string());
    text.split_whitespace()
        .map(letters)
        .filter(|word| !word.is_empty())
        .collect()
}

/// Whether an entry answers a search: every word of the search begins
/// some word of the entry. Capitals, accents, and punctuation do not
/// count, so "capek" finds Čapek and "oconnor" finds O'Connor.
pub fn matches(entry: &Entry, search: &str) -> bool {
    let wanted: Vec<String> = search
        .split_whitespace()
        .map(letters)
        .filter(|word| !word.is_empty())
        .collect();
    if wanted.is_empty() {
        return true;
    }
    let words = searchable(entry);
    wanted
        .iter()
        .all(|want| words.iter().any(|word| word.starts_with(want.as_str())))
}

fn in_order(order: Order, a: &Entry, b: &Entry) -> Ordering {
    let (wa, wb) = (&a.work.details, &b.work.details);
    match order {
        // The entries come in the order finished; a stable sort keeps it.
        Order::AsRead => Ordering::Equal,
        Order::Author => alphabetical(wa, wb),
        Order::Title => title_key(wa).cmp(&title_key(wb)),
        Order::Published => {
            // Works with no date come last.
            let key = |date: Option<crate::PartialDate>| (date.is_none(), date);
            key(wa.publication_date)
                .cmp(&key(wb.publication_date))
                .then_with(|| alphabetical(wa, wb))
        }
        Order::Added => b.reading.created_at.cmp(&a.reading.created_at),
    }
}

/// The list to show: `entries`, which are in the order the database
/// gives them (newest year first, and as finished within a year),
/// narrowed, put under headings, and ordered.
pub fn view(entries: &[Entry], options: &Options) -> Vec<Section> {
    let shown: Vec<usize> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| options.lets_through(entry) && matches(entry, &options.search))
        .map(|(index, _)| index)
        .collect();
    let sorted = |mut rows: Vec<usize>| {
        rows.sort_by(|a, b| in_order(options.order, &entries[*a], &entries[*b]));
        rows
    };

    match options.grouping {
        Grouping::Year => {
            let mut years: BTreeMap<Year, Vec<usize>> = BTreeMap::new();
            for index in shown {
                years
                    .entry(entries[index].reading.details.year_read)
                    .or_default()
                    .push(index);
            }
            years
                .into_iter()
                .rev()
                .map(|(year, rows)| Section {
                    heading: Some(year.to_string()),
                    rows: sorted(rows),
                })
                .collect()
        }
        Grouping::Kind => WorkType::ALL
            .iter()
            .filter_map(|kind| {
                let rows: Vec<usize> = shown
                    .iter()
                    .copied()
                    .filter(|index| entries[*index].work.details.work_type == *kind)
                    .collect();
                (!rows.is_empty()).then(|| Section {
                    heading: Some(type_heading(*kind).to_owned()),
                    rows: sorted(rows),
                })
            })
            .collect(),
        Grouping::Category => {
            let mut filed: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
            let mut unfiled = Vec::new();
            for index in shown {
                let categories = &entries[index].work.details.categories;
                if categories.is_empty() {
                    unfiled.push(index);
                }
                for category in categories {
                    let key = (category.as_str().to_lowercase(), category.to_string());
                    filed.entry(key).or_default().push(index);
                }
            }
            let mut sections: Vec<Section> = filed
                .into_iter()
                .map(|((_, name), rows)| Section {
                    heading: Some(name),
                    rows: sorted(rows),
                })
                .collect();
            if !unfiled.is_empty() {
                sections.push(Section {
                    heading: Some("Uncategorized".to_owned()),
                    rows: sorted(unfiled),
                });
            }
            sections
        }
        Grouping::None => {
            if shown.is_empty() {
                Vec::new()
            } else {
                vec![Section {
                    heading: None,
                    rows: sorted(shown),
                }]
            }
        }
    }
}

/// The years that have entries, newest first, each with its count:
/// what the year menu offers.
pub fn years(entries: &[Entry]) -> Vec<(Year, usize)> {
    let mut counts: BTreeMap<Year, usize> = BTreeMap::new();
    for entry in entries {
        *counts.entry(entry.reading.details.year_read).or_default() += 1;
    }
    counts.into_iter().rev().collect()
}

/// Whether the choice to show only what needs review is worth
/// offering: something needs review, or the choice is on and has to
/// stay in reach to be turned off.
pub fn review_offered(entries: &[Entry], options: &Options) -> bool {
    options.review_only || entries.iter().any(|entry| entry.work.details.needs_review)
}

/// The entries for the works chosen, in the order chosen. A work read
/// more than once is given once, and a work no longer on the list is
/// passed over.
pub fn chosen<'a>(entries: &'a [Entry], works: &[WorkId]) -> Vec<&'a Entry> {
    works
        .iter()
        .filter_map(|work| entries.iter().find(|entry| entry.work.id == *work))
        .collect()
}

/// The works chosen, put in the order of an alphabetical list of
/// works: by author, and by title where there is none.
pub fn chosen_alphabetically(entries: &[Entry], works: &[WorkId]) -> Vec<WorkId> {
    let mut found = chosen(entries, works);
    found.sort_by(|a, b| alphabetical(&a.work.details, &b.work.details));
    found.into_iter().map(|entry| entry.work.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mla::cases::Make;
    use crate::model::tests::line;
    use crate::storage::records_tests::year;
    use crate::{Database, Prose, ReadingDetails, Timestamp};

    /// A small made-up list. In the order added: Zebra (2020), Low
    /// Tide (2020), Salt Road (2020, and again in 2019), a film (2019).
    fn list() -> Vec<Entry> {
        let db = Database::open_in_memory().unwrap();
        let read = |y: i64, position: u32| ReadingDetails {
            position_in_year: Some(position),
            ..ReadingDetails::in_year(year(y))
        };
        let at = |n: i64| Timestamp::from_unix(1_798_639_509 + n).unwrap();
        let mut zebra = Make::book("Zebra Crossing")
            .author("Okafor, Ada")
            .date("2001")
            .done();
        zebra.categories = vec![line("Travel")];
        let mut salt = Make::book("The Salt Road")
            .subtitle("A Novel")
            .author("Okafor, Ada")
            .date("1999")
            .done();
        salt.categories = vec![line("Travel"), line("History")];
        salt.notes = Some(Prose::new("Borrowed from Cy.").unwrap());
        salt.description = Some(Prose::new("A caravan crosses the desert.").unwrap());
        let tide = Make::book("Low Tide")
            .author("Čapek, Ben")
            .by(crate::Role::Translator, "O'Connor, Di")
            .no_date()
            .done();
        let tide = crate::WorkDetails {
            format: Format::Audiobook,
            ..tide
        };
        let rated = |y: i64, position: u32, stars: i64| ReadingDetails {
            rating: Some(Rating::new(stars).unwrap()),
            ..read(y, position)
        };
        let mut film = Make::of(WorkType::Film, "Mornings")
            .short("Harbor Pictures")
            .date("2010")
            .done();
        film.needs_review = true;
        db.add_entry(&zebra, &rated(2020, 0, 5), at(0)).unwrap();
        db.add_entry(&tide, &read(2020, 1), at(1)).unwrap();
        let (salt_id, _) = db.add_entry(&salt, &rated(2020, 2, 4), at(2)).unwrap();
        db.add_entry(&film, &read(2019, 0), at(3)).unwrap();
        db.add_reading(salt_id, &read(2019, 1), at(4)).unwrap();
        db.entries().unwrap()
    }

    fn shown(entries: &[Entry], options: &Options) -> Vec<(Option<String>, Vec<String>)> {
        view(entries, options)
            .into_iter()
            .map(|section| {
                let titles = section
                    .rows
                    .iter()
                    .map(|row| entries[*row].work.details.title.to_string())
                    .collect();
                (section.heading, titles)
            })
            .collect()
    }

    fn titles(options: &Options) -> Vec<String> {
        shown(&list(), options)
            .into_iter()
            .flat_map(|(_, titles)| titles)
            .collect()
    }

    fn by(grouping: Grouping, order: Order) -> Options {
        Options {
            grouping,
            order,
            ..Options::default()
        }
    }

    #[test]
    fn by_default_the_list_is_by_year_in_the_order_finished() {
        let entries = list();
        assert_eq!(
            shown(&entries, &Options::default()),
            [
                (
                    Some("2020".to_owned()),
                    vec![
                        "Zebra Crossing".to_owned(),
                        "Low Tide".to_owned(),
                        "The Salt Road".to_owned()
                    ]
                ),
                (
                    Some("2019".to_owned()),
                    vec!["Mornings".to_owned(), "The Salt Road".to_owned()]
                ),
            ]
        );
        assert_eq!(years(&entries), [(year(2020), 3), (year(2019), 2)]);
    }

    #[test]
    fn a_year_can_be_put_in_other_orders() {
        let in_2020 = |order| {
            let entries = list();
            shown(&entries, &by(Grouping::Year, order))[0].1.clone()
        };
        assert_eq!(
            in_2020(Order::Author),
            ["Low Tide", "The Salt Road", "Zebra Crossing"]
        );
        assert_eq!(
            in_2020(Order::Title),
            ["Low Tide", "The Salt Road", "Zebra Crossing"]
        );
        // Oldest first, and a work with no date last.
        assert_eq!(
            in_2020(Order::Published),
            ["The Salt Road", "Zebra Crossing", "Low Tide"]
        );
        assert_eq!(
            in_2020(Order::Added),
            ["The Salt Road", "Low Tide", "Zebra Crossing"]
        );
    }

    #[test]
    fn the_list_can_be_under_kinds_categories_or_no_headings() {
        let entries = list();
        let kinds = shown(&entries, &by(Grouping::Kind, Order::Title));
        assert_eq!(kinds[0].0.as_deref(), Some("Books"));
        // Each reading is an entry, so a book read twice is there twice.
        assert_eq!(
            kinds[0].1,
            [
                "Low Tide",
                "The Salt Road",
                "The Salt Road",
                "Zebra Crossing"
            ]
        );
        assert_eq!(
            kinds[1],
            (Some("Films".to_owned()), vec!["Mornings".to_owned()])
        );

        let categories = shown(&entries, &by(Grouping::Category, Order::Title));
        let headings: Vec<_> = categories.iter().map(|(h, _)| h.clone().unwrap()).collect();
        assert_eq!(headings, ["History", "Travel", "Uncategorized"]);
        assert_eq!(
            categories[1].1,
            ["The Salt Road", "The Salt Road", "Zebra Crossing"]
        );
        assert_eq!(categories[2].1, ["Low Tide", "Mornings"]);

        let one = shown(&entries, &by(Grouping::None, Order::Title));
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].0, None);
        assert_eq!(one[0].1.len(), 5);
        // With no headings, "as read" is the whole list newest first.
        assert_eq!(
            titles(&by(Grouping::None, Order::AsRead)),
            [
                "Zebra Crossing",
                "Low Tide",
                "The Salt Road",
                "Mornings",
                "The Salt Road"
            ]
        );
    }

    #[test]
    fn a_search_finds_words_anywhere_in_an_entry() {
        let found = |search: &str| {
            titles(&Options {
                search: search.to_owned(),
                ..Options::default()
            })
        };
        assert_eq!(found("zebra"), ["Zebra Crossing"]);
        // The start of a word is enough; capitals and accents do not count.
        assert_eq!(found("ZEB cross"), ["Zebra Crossing"]);
        assert_eq!(found("capek"), ["Low Tide"]);
        assert_eq!(found("Čapek"), ["Low Tide"]);
        assert_eq!(found("oconnor"), ["Low Tide"]);
        // A subtitle, a publisher, a category, a note, a year.
        assert_eq!(found("novel"), ["The Salt Road", "The Salt Road"]);
        assert_eq!(found("pictures"), ["Mornings"]);
        assert_eq!(found("history"), ["The Salt Road", "The Salt Road"]);
        assert_eq!(found("borrowed"), ["The Salt Road", "The Salt Road"]);
        assert_eq!(found("caravan"), ["The Salt Road", "The Salt Road"]);
        assert_eq!(found("okafor 2019"), ["The Salt Road"]);
        // Every word must be found, and the middle of a word is not.
        assert!(found("zebra tide").is_empty());
        assert!(found("ebra").is_empty());
        // A search of nothing, or of punctuation alone, shows everything.
        assert_eq!(found("").len(), 5);
        assert_eq!(found("  -- ").len(), 5);
    }

    #[test]
    fn chosen_works_come_in_the_order_chosen_and_once_each() {
        let entries = list();
        let (first, last) = (entries[0].work.id, entries[entries.len() - 1].work.id);
        let gone = WorkId(i64::MAX);
        let found = chosen(&entries, &[last, gone, first]);
        let works: Vec<WorkId> = found.iter().map(|entry| entry.work.id).collect();
        assert_eq!(works, [last, first]);
        assert!(chosen(&entries, &[]).is_empty());
    }

    #[test]
    fn chosen_works_can_be_put_in_alphabetical_order() {
        let entries = list();
        let mut all: Vec<WorkId> = entries.iter().map(|entry| entry.work.id).collect();
        all.dedup();
        all.reverse();
        let sorted = chosen_alphabetically(&entries, &all);
        assert_eq!(sorted.len(), all.len());
        let found = chosen(&entries, &sorted);
        assert!(
            found
                .windows(2)
                .all(|pair| alphabetical(&pair[0].work.details, &pair[1].work.details).is_le())
        );
        // The order chosen was not alphabetical to begin with.
        assert_ne!(sorted, all);
    }

    #[test]
    fn review_is_offered_only_while_it_is_of_use() {
        let mut entries = list();
        assert!(review_offered(&entries, &Options::default()));
        for entry in &mut entries {
            entry.work.details.needs_review = false;
        }
        assert!(!review_offered(&entries, &Options::default()));
        // Left on, it stays in reach so that it can be turned off.
        let on = Options {
            review_only: true,
            ..Options::default()
        };
        assert!(review_offered(&entries, &on));
    }

    #[test]
    fn the_list_can_be_narrowed_to_a_year_or_to_what_needs_review() {
        let only = |options: Options| titles(&options);
        assert_eq!(
            only(Options {
                year: Some(year(2019)),
                ..Options::default()
            }),
            ["Mornings", "The Salt Road"]
        );
        assert_eq!(
            only(Options {
                review_only: true,
                ..Options::default()
            }),
            ["Mornings"]
        );
        // Narrowed to nothing, there are no headings either.
        let none = Options {
            search: "nothing like this".to_owned(),
            grouping: Grouping::None,
            ..Options::default()
        };
        assert!(view(&list(), &none).is_empty());
    }

    #[test]
    fn the_list_can_be_narrowed_by_what_an_entry_is_and_what_it_lacks() {
        let only = |options: Options| titles(&options);
        let all = Options::default;
        assert_eq!(
            only(Options {
                kind: Some(WorkType::Film),
                ..all()
            }),
            ["Mornings"]
        );
        assert_eq!(
            only(Options {
                format: Some(Format::Audiobook),
                ..all()
            }),
            ["Low Tide"]
        );
        // Whatever the capitals; and a work read twice is there twice.
        assert_eq!(
            only(Options {
                category: Some("HISTORY".to_owned()),
                ..all()
            }),
            ["The Salt Road", "The Salt Road"]
        );
        assert_eq!(
            only(Options {
                no_categories: true,
                ..all()
            }),
            ["Low Tide", "Mornings"]
        );
        assert_eq!(
            only(Options {
                no_description: true,
                ..all()
            }),
            ["Zebra Crossing", "Low Tide", "Mornings"]
        );
        // A rating is of a reading: the one of 2020 was given four.
        let rated = |rated| {
            only(Options {
                rating: Some(rated),
                ..all()
            })
        };
        let stars = |n| Rated::AtLeast(Rating::new(n).unwrap());
        assert_eq!(rated(stars(5)), ["Zebra Crossing"]);
        assert_eq!(rated(stars(4)), ["Zebra Crossing", "The Salt Road"]);
        assert_eq!(rated(stars(1)), ["Zebra Crossing", "The Salt Road"]);
        assert_eq!(rated(Rated::Not), ["Low Tide", "Mornings", "The Salt Road"]);
    }

    #[test]
    fn filters_add_to_each_other_and_to_the_search() {
        let mut options = Options {
            category: Some("Travel".to_owned()),
            year: Some(year(2020)),
            ..Options::default()
        };
        assert_eq!(titles(&options), ["Zebra Crossing", "The Salt Road"]);
        options.search = "salt".to_owned();
        assert_eq!(titles(&options), ["The Salt Road"]);
        options.no_description = true;
        assert!(titles(&options).is_empty());
        assert_eq!(options.filters(), 3);

        // Cleared, the filters go and the rest stays.
        options.grouping = Grouping::None;
        options.order = Order::Title;
        assert!(options.filtered());
        options.clear_filters();
        assert!(!options.filtered());
        assert_eq!(
            options,
            Options {
                grouping: Grouping::None,
                order: Order::Title,
                search: "salt".to_owned(),
                ..Options::default()
            }
        );
        // A search alone is not a filter.
        assert_eq!(titles(&options), ["The Salt Road", "The Salt Road"]);
        for filtered in [
            Options {
                review_only: true,
                ..Options::default()
            },
            Options {
                rating: Some(Rated::Not),
                ..Options::default()
            },
            Options {
                no_categories: true,
                ..Options::default()
            },
        ] {
            assert!(filtered.filtered());
        }
    }

    #[test]
    fn the_list_can_be_narrowed_to_one_person_whatever_their_part() {
        use crate::library::form::name_from_text;
        let person = |text: &str| name_from_text(text).unwrap();
        let only = |text: &str| {
            titles(&Options {
                person: Some(person(text)),
                ..Options::default()
            })
        };
        assert_eq!(
            only("Okafor, Ada"),
            ["Zebra Crossing", "The Salt Road", "The Salt Road"]
        );
        // A translator is credited too.
        assert_eq!(only("O'Connor, Di"), ["Low Tide"]);
        assert!(only("Nobody, At All").is_empty());
        let options = Options {
            person: Some(person("Okafor, Ada")),
            ..Options::default()
        };
        assert_eq!(options.filters(), 1);

        let entries = list();
        assert_eq!(
            credited(&entries, &person("Okafor, Ada")),
            Some(Credited {
                // Two works, one of them read twice.
                works: 2,
                years: (year(2019), year(2020)),
                roles: vec![(Role::Author, 2)],
            })
        );
        assert_eq!(
            credited(&entries, &person("O'Connor, Di")).unwrap().roles,
            [(Role::Translator, 1)]
        );
        assert_eq!(credited(&entries, &person("Nobody, At All")), None);
    }

    #[test]
    fn the_filters_offer_only_what_the_list_has_with_its_counts() {
        let found = offered(&list());
        assert_eq!(found.years, [(year(2020), 3), (year(2019), 2)]);
        assert_eq!(found.kinds, [(WorkType::Book, 4), (WorkType::Film, 1)]);
        assert_eq!(found.formats, [(Format::Print, 4), (Format::Audiobook, 1)]);
        assert_eq!(
            found.categories,
            [("History".to_owned(), 2), ("Travel".to_owned(), 3)]
        );
        assert_eq!(offered(&[]), Offered::default());
    }

    #[test]
    fn every_entry_is_in_the_view_exactly_as_often_as_it_should_be() {
        let entries = list();
        for grouping in [Grouping::Year, Grouping::Kind, Grouping::None] {
            for order in [
                Order::AsRead,
                Order::Author,
                Order::Title,
                Order::Published,
                Order::Added,
            ] {
                let mut rows: Vec<usize> = view(&entries, &by(grouping, order))
                    .into_iter()
                    .flat_map(|section| section.rows)
                    .collect();
                rows.sort_unstable();
                assert_eq!(rows, [0, 1, 2, 3, 4], "{grouping:?} {order:?}");
            }
        }
    }
}
