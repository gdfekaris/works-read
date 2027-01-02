//! The page for writing the list out as a file: which format, how it
//! is arranged, and what goes in. Where the file goes is asked by the
//! system's own save dialog, so the app needs no access to the
//! owner's folders.

use adw::prelude::*;
use relm4::ComponentSender;
use works_core::export::{Arrangement, Options};
use works_core::{WorkType, Year};

use crate::app::{App, Msg};

/// A kind of file the list can be written as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Odt,
    Docx,
    Pdf,
    /// The lossless data file, which holds everything and can be read
    /// back in.
    Data,
}

impl FileKind {
    pub const ALL: &[(&str, Self)] = &[
        ("OpenDocument text (.odt)", Self::Odt),
        ("Word (.docx)", Self::Docx),
        ("PDF", Self::Pdf),
        ("Data file, everything (.json)", Self::Data),
    ];

    /// The name the save dialog offers.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Odt => "reading-list.odt",
            Self::Docx => "reading-list.docx",
            Self::Pdf => "reading-list.pdf",
            Self::Data => "reading-list.json",
        }
    }
}

/// What the owner chose on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub kind: FileKind,
    pub options: Options,
}

const ARRANGEMENTS: &[(&str, Arrangement)] = &[
    ("By year, alphabetical", Arrangement::ByYear),
    ("By year, in the order read", Arrangement::ByYearAsRead),
    ("One alphabetical list", Arrangement::OneList),
    ("By kind of work", Arrangement::ByType),
    ("By category", Arrangement::ByCategory),
];

fn combo(title: &str, names: &[&str]) -> adw::ComboRow {
    adw::ComboRow::builder()
        .title(title)
        .model(&gtk::StringList::new(names))
        .build()
}

fn switch(title: &str, subtitle: &str, on: bool) -> adw::SwitchRow {
    adw::SwitchRow::builder()
        .title(title)
        .subtitle(subtitle)
        .active(on)
        .build()
}

/// Where each row of the page stands: which line of each menu is
/// chosen, and whether each switch is on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rows {
    pub kind: u32,
    pub arrangement: u32,
    pub first: u32,
    pub last: u32,
    pub work_type: u32,
    pub counts: bool,
    pub hyphens: bool,
    pub descriptions: bool,
}

/// What is chosen, from where the rows stand. `years` are the years
/// on offer, newest first.
pub fn chosen(rows: Rows, years: &[Year]) -> Choice {
    let Rows {
        kind,
        arrangement,
        first,
        last,
        work_type,
        counts,
        hyphens,
        descriptions,
    } = rows;
    let kind = FileKind::ALL
        .get(kind as usize)
        .map_or(FileKind::Odt, |(_, kind)| *kind);
    let arrangement = ARRANGEMENTS
        .get(arrangement as usize)
        .map_or(Arrangement::ByYear, |(_, arrangement)| *arrangement);
    // Position 0 is "the earliest" or "the latest"; the years follow.
    let pick = |position: u32| {
        (position as usize)
            .checked_sub(1)
            .and_then(|index| years.get(index))
            .copied()
    };
    let span = match (pick(first), pick(last), years.last(), years.first()) {
        (None, None, _, _) => None,
        (from, to, Some(earliest), Some(latest)) => {
            let (from, to) = (from.unwrap_or(*earliest), to.unwrap_or(*latest));
            // Chosen the wrong way round, they are put right.
            Some((from.min(to), from.max(to)))
        }
        _ => None,
    };
    let types = (work_type as usize)
        .checked_sub(1)
        .and_then(|index| WorkType::ALL.get(index))
        .map(|kind| vec![*kind])
        .unwrap_or_default();
    Choice {
        kind,
        options: Options {
            arrangement,
            years: span,
            types,
            counts,
            hyphens,
            descriptions,
        },
    }
}

/// The page. `years` are the years that have entries, newest first.
pub fn page(years: &[Year], sender: &ComponentSender<App>) -> gtk::Widget {
    let kinds: Vec<&str> = FileKind::ALL.iter().map(|(name, _)| *name).collect();
    let arrangements: Vec<&str> = ARRANGEMENTS.iter().map(|(name, _)| *name).collect();
    let year_names: Vec<String> = years.iter().map(ToString::to_string).collect();
    let mut from_names = vec!["The earliest"];
    from_names.extend(year_names.iter().map(String::as_str));
    let mut to_names = vec!["The latest"];
    to_names.extend(year_names.iter().map(String::as_str));
    let mut type_names = vec!["Every kind"];
    type_names.extend(
        WorkType::ALL
            .iter()
            .map(|kind| works_core::export::type_heading(*kind)),
    );

    let file = adw::PreferencesGroup::builder().title("File").build();
    let kind = combo("Format", &kinds);
    file.add(&kind);

    let layout = adw::PreferencesGroup::builder()
        .title("The List")
        .description(
            "These apply to the three document formats. The data file always holds everything.",
        )
        .build();
    let arrangement = combo("Arrangement", &arrangements);
    let first = combo("From the year", &from_names);
    let last = combo("To the year", &to_names);
    let work_type = combo("Kinds of work", &type_names);
    let counts = switch(
        "Counts",
        "Each heading says how many entries are under it",
        true,
    );
    let hyphens = switch(
        "Three hyphens for a repeated author",
        "As a list of works cited has them, where the order is alphabetical",
        true,
    );
    for row in [&arrangement, &first, &last, &work_type] {
        layout.add(row);
    }
    let descriptions = switch(
        "Descriptions under each citation",
        "An annotated list: each work's description follows its citation, where it has one",
        false,
    );
    layout.add(&counts);
    layout.add(&hyphens);
    layout.add(&descriptions);

    let save = gtk::Button::builder()
        .label("Save As…")
        .halign(gtk::Align::Start)
        .css_classes(["suggested-action", "pill"])
        .build();
    {
        let (sender, years) = (sender.clone(), years.to_vec());
        save.connect_clicked(move |_| {
            let rows = Rows {
                kind: kind.selected(),
                arrangement: arrangement.selected(),
                first: first.selected(),
                last: last.selected(),
                work_type: work_type.selected(),
                counts: counts.is_active(),
                hyphens: hyphens.is_active(),
                descriptions: descriptions.is_active(),
            };
            sender.input(Msg::ExportChosen(chosen(rows, &years)));
        });
    }

    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_top(18)
        .margin_bottom(24)
        .margin_start(18)
        .margin_end(18)
        .build();
    column.append(&file);
    column.append(&layout);
    column.append(&save);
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
    use super::*;

    fn rows(
        kind: u32,
        arrangement: u32,
        first: u32,
        last: u32,
        work_type: u32,
        counts: bool,
        hyphens: bool,
    ) -> Rows {
        Rows {
            kind,
            arrangement,
            first,
            last,
            work_type,
            counts,
            hyphens,
            descriptions: false,
        }
    }

    fn years() -> Vec<Year> {
        [2026, 2025, 2024].map(|y| Year::new(y).unwrap()).to_vec()
    }

    #[test]
    fn nothing_changed_is_the_whole_list_by_year() {
        let choice = chosen(rows(0, 0, 0, 0, 0, true, true), &years());
        assert_eq!(choice.kind, FileKind::Odt);
        assert_eq!(choice.options, Options::default());
    }

    #[test]
    fn a_span_of_years_and_a_kind_can_be_chosen() {
        let year = |y| Year::new(y).unwrap();
        // From 2025 (position 2) to the latest.
        let choice = chosen(rows(2, 2, 2, 0, 1, false, false), &years());
        assert_eq!(choice.kind, FileKind::Pdf);
        assert_eq!(choice.options.arrangement, Arrangement::OneList);
        assert_eq!(choice.options.years, Some((year(2025), year(2026))));
        assert_eq!(choice.options.types, [WorkType::Book]);
        assert!(!choice.options.counts && !choice.options.hyphens);
        // To 2025 only, from the earliest.
        assert_eq!(
            chosen(rows(0, 0, 0, 2, 0, true, true), &years())
                .options
                .years,
            Some((year(2024), year(2025)))
        );
        // The wrong way round is put right.
        assert_eq!(
            chosen(rows(0, 0, 1, 3, 0, true, true), &years())
                .options
                .years,
            Some((year(2024), year(2026)))
        );
        // With no years on the list there is nothing to span.
        assert_eq!(
            chosen(rows(0, 0, 1, 1, 0, true, true), &[]).options.years,
            None
        );
    }

    #[test]
    fn descriptions_are_given_only_when_switched_on() {
        let asked = Rows {
            descriptions: true,
            ..rows(0, 0, 0, 0, 0, true, true)
        };
        assert!(chosen(asked, &years()).options.descriptions);
        assert!(
            !chosen(rows(1, 3, 0, 0, 0, false, false), &years())
                .options
                .descriptions
        );
    }

    #[test]
    fn every_format_and_arrangement_is_offered() {
        assert_eq!(FileKind::ALL.len(), 4);
        assert_eq!(ARRANGEMENTS.len(), Arrangement::NAMES.len());
        for (_, kind) in FileKind::ALL {
            assert!(kind.file_name().starts_with("reading-list."));
        }
    }
}
