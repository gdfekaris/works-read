//! The golden cases: made-up works and the exact citation each must
//! give, one for every rule and every combination likely to occur.
//!
//! Expected citations are written with asterisks around italics. Each
//! case names the section of the MLA Handbook, seventh edition, that
//! its rule comes from. The same table makes the page of examples the
//! command line writes for reading through.

use crate::model::tests::{line, person};
use crate::model::{Contributor, PersonName, WorkDetails};
use crate::{Format, Role, WorkType};

/// One golden case.
pub(crate) struct Case {
    pub name: &'static str,
    /// The handbook section the rule comes from.
    pub section: &'static str,
    pub work: WorkDetails,
    pub expected: &'static str,
}

/// A work under construction, for writing cases briefly.
pub(crate) struct Make(WorkDetails);

impl Make {
    pub(crate) fn of(kind: WorkType, title: &str) -> Self {
        let mut work = WorkDetails::new(line(title));
        work.work_type = kind;
        Self(work)
    }

    /// A printed book from Boston's made-up Harbor press, 2019.
    pub(crate) fn book(title: &str) -> Self {
        Self::of(WorkType::Book, title)
            .city("Boston")
            .short("Harbor")
            .date("2019")
    }

    fn with(mut self, change: impl FnOnce(&mut WorkDetails)) -> Self {
        change(&mut self.0);
        self
    }

    fn credit(self, role: Role, name: PersonName) -> Self {
        self.with(|w| w.contributors.push(Contributor { name, role }))
    }

    /// A person in `role`, given as "Family, Given" or, with no comma,
    /// as a name that stands as it is.
    pub(crate) fn by(self, role: Role, name: &str) -> Self {
        let name = match name.split_once(", ") {
            Some((family, given)) => person(family, given),
            None => PersonName::Literal(line(name)),
        };
        self.credit(role, name)
    }

    pub(crate) fn author(self, name: &str) -> Self {
        self.by(Role::Author, name)
    }

    pub(crate) fn suffixed(self, family: &str, given: &str, suffix: &str) -> Self {
        self.credit(
            Role::Author,
            PersonName::Personal {
                family: line(family),
                given: Some(line(given)),
                suffix: Some(line(suffix)),
            },
        )
    }

    pub(crate) fn subtitle(self, text: &str) -> Self {
        self.with(|w| w.subtitle = Some(line(text)))
    }
    pub(crate) fn within(self, text: &str) -> Self {
        self.with(|w| w.container_title = Some(line(text)))
    }
    pub(crate) fn number(self, text: &str) -> Self {
        self.with(|w| w.container_number = Some(line(text)))
    }
    pub(crate) fn at(self, text: &str) -> Self {
        self.with(|w| w.location = Some(line(text)))
    }
    pub(crate) fn city(self, text: &str) -> Self {
        self.with(|w| w.publication_city = Some(line(text)))
    }
    pub(crate) fn no_city(self) -> Self {
        self.with(|w| w.publication_city = None)
    }
    pub(crate) fn publisher(self, text: &str) -> Self {
        self.with(|w| {
            w.publisher = Some(line(text));
            w.publisher_short = None;
        })
    }
    pub(crate) fn short(self, text: &str) -> Self {
        self.with(|w| w.publisher_short = Some(line(text)))
    }
    pub(crate) fn no_publisher(self) -> Self {
        self.with(|w| {
            w.publisher = None;
            w.publisher_short = None;
        })
    }
    pub(crate) fn date(self, text: &str) -> Self {
        self.with(|w| w.publication_date = Some(text.parse().unwrap()))
    }
    pub(crate) fn no_date(self) -> Self {
        self.with(|w| w.publication_date = None)
    }
    pub(crate) fn first_published(self, year: i64) -> Self {
        self.with(|w| w.original_publication = Some(year.to_string().parse().unwrap()))
    }
    pub(crate) fn first_published_in(self, years: &str) -> Self {
        self.with(|w| w.original_publication = Some(years.parse().unwrap()))
    }
    pub(crate) fn accessed(self, text: &str) -> Self {
        self.with(|w| w.accessed_on = Some(text.parse().unwrap()))
    }
    pub(crate) fn edition(self, text: &str) -> Self {
        self.with(|w| w.edition_statement = Some(line(text)))
    }
    pub(crate) fn volume(self, text: &str) -> Self {
        self.with(|w| w.volume = Some(line(text)))
    }
    pub(crate) fn series(self, text: &str) -> Self {
        self.with(|w| w.series = Some(line(text)))
    }
    pub(crate) fn format(self, format: Format) -> Self {
        self.with(|w| w.format = format)
    }
    pub(crate) fn medium(self, text: &str) -> Self {
        self.with(|w| w.medium = Some(line(text)))
    }
    pub(crate) fn typed(self, text: &str) -> Self {
        self.with(|w| w.citation_override = Some(line(text)))
    }

    pub(crate) fn done(self) -> WorkDetails {
        self.0.check().unwrap();
        self.0
    }
}

/// Sections whose rules were checked against at least one published
/// guide to the seventh edition that was read directly. The others
/// are numbered from memory of the handbook.
pub(crate) const SECTIONS_CHECKED: &[&str] = &[
    "5.3.3", "5.3.4", "5.3.5", "5.4.2", "5.4.5", "5.4.6", "5.5.2", "5.5.3", "5.5.4", "5.5.5",
    "5.5.6", "5.5.9", "5.5.11", "5.5.12", "5.5.14", "5.5.23", "5.6.2", "5.7.1", "5.7.2", "5.7.3",
    "5.7.4", "5.7.12", "5.7.18",
];

/// Cases whose form no guide showed, whatever their section: they
/// follow from the rules or from memory, and want checking against
/// the handbook itself.
pub(crate) const FORMS_UNCHECKED: &[&str] = &[
    "A foreword by someone else",
    "A translator who also introduces, and an afterword by another",
    "A title that is a question",
    "A title that ends in an exclamation mark, with a subtitle",
    "A title that ends in a full stop",
    "A comic with a colorist and a letterer",
    "A comic by one person",
    "A comic whose writer also drew it, with others",
    "A comic first published in parts, pencilled and inked",
    "A novel inside a collected volume",
    "An illustrator",
    "An introduction by someone else",
    "Nothing known of its publication",
    "A journal article read on the web",
    "Something of no listed kind, plainly",
    "A music recording, plainly",
    "An essay first published earlier, in an anthology",
    "A translated story first published earlier, in an anthology",
    "An anthology with more than three editors",
    "An essay whose title names a book",
    "An essay whose whole title is a book's, in a book whose title names it",
    "A book whose title names another book",
    "A title with asterisks that mark nothing",
    "An older film watched on disc",
    "An essay in a book by someone else",
    "An essay in an edited edition of someone else's book",
    "A book's author recorded on a book is left out",
    "An audiobook",
    "An audiobook on disc",
    "A translated audiobook",
    "A television episode seen on a local station",
];

/// What to say beside a case about how far it has been checked.
pub(crate) fn standing(case: &Case) -> &'static str {
    if FORMS_UNCHECKED.contains(&case.name) {
        " <b>form not seen in a published guide</b>"
    } else if SECTIONS_CHECKED.contains(&case.section) {
        ""
    } else {
        " (form seen in a published guide; section number from memory)"
    }
}

fn case(name: &'static str, section: &'static str, work: Make, expected: &'static str) -> Case {
    Case {
        name,
        section,
        work: work.done(),
        expected,
    }
}

/// Every golden case, grouped as the handbook groups its rules.
pub(crate) fn all() -> Vec<Case> {
    use Role::{
        Afterword, Artist, BookAuthor, Colorist, Director, Editor, Foreword, Illustrator, Inker,
        Introduction, Letterer, Narrator, Penciller, Performer, Translator, Writer,
    };
    use WorkType::{
        Article, Essay, Film, Other, Performance, Poem, Recording, Story, Television, Web,
    };
    let book = Make::book;
    vec![
        // Who wrote it.
        case(
            "A book by one author",
            "5.5.2",
            book("The Salt Road").author("Okafor, Ada"),
            "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "Two authors",
            "5.5.4",
            book("Maps of Small Places")
                .author("Okafor, Ada")
                .author("Reyes, Ben"),
            "Okafor, Ada, and Ben Reyes. *Maps of Small Places*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "Three authors",
            "5.5.4",
            book("Maps of Small Places")
                .author("Okafor, Ada")
                .author("Reyes, Ben")
                .author("Lund, Cy"),
            "Okafor, Ada, Ben Reyes, and Cy Lund. *Maps of Small Places*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "More than three authors",
            "5.5.4",
            book("Maps of Small Places")
                .author("Okafor, Ada")
                .author("Reyes, Ben")
                .author("Lund, Cy")
                .author("Abbot, Di"),
            "Okafor, Ada, et al. *Maps of Small Places*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An author whose name ends in an initial",
            "5.5.2",
            book("Low Tide").author("Okafor, Ada N."),
            "Okafor, Ada N. *Low Tide*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An author with a suffix",
            "5.5.2",
            book("Low Tide").suffixed("Hale", "Tom", "Jr."),
            "Hale, Tom, Jr. *Low Tide*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An author known by one name",
            "5.5.2",
            book("Low Tide").author("Tamsin"),
            "Tamsin. *Low Tide*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An organisation as author",
            "5.5.5",
            book("Annual Report").author("Harbor Historical Society"),
            "Harbor Historical Society. *Annual Report*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "No author",
            "5.5.9",
            book("A Guide to the Harbor"),
            "*A Guide to the Harbor*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An editor in the author's place",
            "5.5.3",
            book("Voices of the Coast").by(Editor, "Lund, Cy"),
            "Lund, Cy, ed. *Voices of the Coast*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "Two editors in the author's place",
            "5.5.3",
            book("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .by(Editor, "Abbot, Di"),
            "Lund, Cy, and Di Abbot, eds. *Voices of the Coast*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "More than three editors in the author's place",
            "5.5.3",
            book("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .by(Editor, "Abbot, Di")
                .by(Editor, "Okafor, Ada")
                .by(Editor, "Reyes, Ben"),
            "Lund, Cy, et al., eds. *Voices of the Coast*. Boston: Harbor, 2019. Print.",
        ),
        // What it is called.
        case(
            "A subtitle",
            "3.6.1",
            book("The Salt Road")
                .subtitle("A Novel")
                .author("Okafor, Ada"),
            "Okafor, Ada. *The Salt Road: A Novel*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A title that is a question",
            "3.6.1",
            book("Who Keeps the Light?").author("Okafor, Ada"),
            "Okafor, Ada. *Who Keeps the Light?* Boston: Harbor, 2019. Print.",
        ),
        case(
            "A title that ends in an exclamation mark, with a subtitle",
            "3.6.1",
            book("Ashore!").subtitle("A Memoir").author("Okafor, Ada"),
            "Okafor, Ada. *Ashore! A Memoir*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A title that ends in a full stop",
            "3.6.1",
            book("Harbor Light, Inc.").author("Okafor, Ada"),
            "Okafor, Ada. *Harbor Light, Inc.* Boston: Harbor, 2019. Print.",
        ),
        // Who else worked on it.
        case(
            "A translator",
            "5.5.11",
            book("Winter Arithmetic")
                .author("Varga, Ilse")
                .by(Translator, "Hale, Tom"),
            "Varga, Ilse. *Winter Arithmetic*. Trans. Tom Hale. Boston: Harbor, 2019. Print.",
        ),
        case(
            "Two translators",
            "5.5.11",
            book("Winter Arithmetic")
                .author("Varga, Ilse")
                .by(Translator, "Hale, Tom")
                .by(Translator, "Lund, Cy"),
            "Varga, Ilse. *Winter Arithmetic*. Trans. Tom Hale and Cy Lund. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An author and an editor",
            "5.5.10",
            book("Collected Letters")
                .author("Varga, Ilse")
                .by(Editor, "Lund, Cy"),
            "Varga, Ilse. *Collected Letters*. Ed. Cy Lund. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A translator and an editor, in the order on the title page",
            "5.5.11",
            book("Collected Letters")
                .author("Varga, Ilse")
                .by(Translator, "Hale, Tom")
                .by(Editor, "Lund, Cy"),
            "Varga, Ilse. *Collected Letters*. Trans. Tom Hale. Ed. Cy Lund. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An editor and a translator, the other way round",
            "5.5.11",
            book("Collected Letters")
                .author("Varga, Ilse")
                .by(Editor, "Lund, Cy")
                .by(Translator, "Hale, Tom"),
            "Varga, Ilse. *Collected Letters*. Ed. Cy Lund. Trans. Tom Hale. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An illustrator",
            "5.5.12",
            book("The Tide Table")
                .author("Okafor, Ada")
                .by(Illustrator, "Abbot, Di"),
            "Okafor, Ada. *The Tide Table*. Illus. Di Abbot. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An introduction by someone else",
            "5.5.8",
            book("The Tide Table")
                .author("Okafor, Ada")
                .by(Introduction, "Abbot, Di"),
            "Okafor, Ada. *The Tide Table*. Introd. Di Abbot. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A foreword by someone else",
            "5.5.8",
            book("The Tide Table")
                .author("Okafor, Ada")
                .by(Foreword, "Abbot, Di"),
            "Okafor, Ada. *The Tide Table*. Fwd. Di Abbot. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A translator who also introduces, and an afterword by another",
            "5.5.8",
            book("The Tide Table")
                .by(Translator, "Okafor, Ada")
                .by(Introduction, "Okafor, Ada")
                .by(Afterword, "Abbot, Di"),
            "*The Tide Table*. Trans. Ada Okafor. Introd. Ada Okafor. Afterword by Di Abbot. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An anthology's editor and a translator",
            "5.5.3",
            book("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .by(Translator, "Hale, Tom"),
            "Lund, Cy, ed. *Voices of the Coast*. Trans. Tom Hale. Boston: Harbor, 2019. Print.",
        ),
        // Edition, volume, and a book published again.
        case(
            "A numbered edition",
            "5.5.13",
            book("Maps of Small Places")
                .author("Okafor, Ada")
                .edition("2nd ed."),
            "Okafor, Ada. *Maps of Small Places*. 2nd ed. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An edition recorded as a number alone",
            "5.5.13",
            book("Maps of Small Places")
                .author("Okafor, Ada")
                .edition("3rd"),
            "Okafor, Ada. *Maps of Small Places*. 3rd ed. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A revised edition",
            "5.5.13",
            book("Maps of Small Places")
                .author("Okafor, Ada")
                .edition("Revised"),
            "Okafor, Ada. *Maps of Small Places*. Rev. ed. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An edition written out in words",
            "5.5.13",
            book("Maps of Small Places")
                .author("Okafor, Ada")
                .edition("Second edition"),
            "Okafor, Ada. *Maps of Small Places*. 2nd ed. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A revised edition written out in words",
            "5.5.13",
            book("Maps of Small Places")
                .author("Okafor, Ada")
                .edition("Revised Edition"),
            "Okafor, Ada. *Maps of Small Places*. Rev. ed. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An edition of another kind, written out",
            "5.5.13",
            book("Maps of Small Places")
                .author("Okafor, Ada")
                .edition("Anniversary edition"),
            "Okafor, Ada. *Maps of Small Places*. Anniversary ed. Boston: Harbor, 2019. Print.",
        ),
        case(
            "One volume of several",
            "5.5.14",
            book("A History of the Coast")
                .author("Reyes, Ben")
                .volume("2"),
            "Reyes, Ben. *A History of the Coast*. Vol. 2. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A translator, an edition, and a volume",
            "5.5.14",
            book("A History of the Coast")
                .author("Reyes, Ben")
                .by(Translator, "Hale, Tom")
                .edition("2nd")
                .volume("2"),
            "Reyes, Ben. *A History of the Coast*. Trans. Tom Hale. 2nd ed. Vol. 2. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A book published again",
            "5.5.16",
            book("The Lighthouse Keeper")
                .author("Varga, Ilse")
                .first_published(1813),
            "Varga, Ilse. *The Lighthouse Keeper*. 1813. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A republished translation",
            "5.5.16",
            book("The Lighthouse Keeper")
                .author("Varga, Ilse")
                .by(Translator, "Hale, Tom")
                .first_published(1813),
            "Varga, Ilse. *The Lighthouse Keeper*. 1813. Trans. Tom Hale. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A first year that is the same year is not repeated",
            "5.5.16",
            book("The Lighthouse Keeper")
                .author("Varga, Ilse")
                .first_published(2019),
            "Varga, Ilse. *The Lighthouse Keeper*. Boston: Harbor, 2019. Print.",
        ),
        // Where, by whom, and when it was published.
        case(
            "A publisher's name shortened by rule",
            "7.5",
            book("Low Tide")
                .author("Reyes, Ben")
                .publisher("The Northlight Publishing Company, Inc."),
            "Reyes, Ben. *Low Tide*. Boston: Northlight, 2019. Print.",
        ),
        case(
            "A university press",
            "7.5",
            book("Low Tide")
                .author("Reyes, Ben")
                .city("Lakeland")
                .publisher("University of Lakeland Press"),
            "Reyes, Ben. *Low Tide*. Lakeland: U of Lakeland P, 2019. Print.",
        ),
        case(
            "The short form the owner recorded is used as it stands",
            "7.5",
            book("Low Tide")
                .author("Reyes, Ben")
                .publisher("Tidewater House Books")
                .short("Tidewater"),
            "Reyes, Ben. *Low Tide*. Boston: Tidewater, 2019. Print.",
        ),
        case(
            "An imprint and its publisher",
            "5.5.17",
            book("Low Tide").author("Reyes, Ben").short("Gull-Harbor"),
            "Reyes, Ben. *Low Tide*. Boston: Gull-Harbor, 2019. Print.",
        ),
        case(
            "No place of publication",
            "5.5.24",
            book("Low Tide").author("Reyes, Ben").no_city(),
            "Reyes, Ben. *Low Tide*. N.p.: Harbor, 2019. Print.",
        ),
        case(
            "No publisher",
            "5.5.24",
            book("Low Tide").author("Reyes, Ben").no_publisher(),
            "Reyes, Ben. *Low Tide*. Boston: n.p., 2019. Print.",
        ),
        case(
            "No date",
            "5.5.24",
            book("Low Tide").author("Reyes, Ben").no_date(),
            "Reyes, Ben. *Low Tide*. Boston: Harbor, n.d. Print.",
        ),
        case(
            "Nothing known of its publication",
            "5.5.24",
            book("Low Tide")
                .author("Reyes, Ben")
                .no_city()
                .no_publisher()
                .no_date(),
            "Reyes, Ben. *Low Tide*. N.p.: n.p., n.d. Print.",
        ),
        case(
            "A book from before 1900 gives no publisher",
            "5.5.23",
            book("Low Tide").author("Reyes, Ben").date("1899"),
            "Reyes, Ben. *Low Tide*. Boston, 1899. Print.",
        ),
        case(
            "A book in a series",
            "5.5.15",
            book("Low Tide")
                .author("Reyes, Ben")
                .series("Coastal Lives 12"),
            "Reyes, Ben. *Low Tide*. Boston: Harbor, 2019. Print. Coastal Lives 12.",
        ),
        // Comics, and a book inside a larger volume.
        case(
            "A comic by a writer and an artist",
            "5.5.12",
            book("Harbor Nights")
                .by(Writer, "Okafor, Ada")
                .by(Artist, "Reyes, Ben"),
            "Okafor, Ada, writer. *Harbor Nights*. Art by Ben Reyes. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A comic with a colorist and a letterer",
            "5.5.12",
            book("Harbor Nights")
                .by(Writer, "Okafor, Ada")
                .by(Artist, "Reyes, Ben")
                .by(Colorist, "Lund, Cy")
                .by(Letterer, "Abbot, Di"),
            "Okafor, Ada, writer. *Harbor Nights*. Art by Ben Reyes. Colors by Cy Lund. Letters by Di Abbot. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A comic by one person",
            "5.5.12",
            book("Harbor Nights")
                .by(Writer, "Okafor, Ada")
                .by(Artist, "Okafor, Ada"),
            "Okafor, Ada. *Harbor Nights*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A comic whose writer also drew it, with others",
            "5.5.12",
            book("Harbor Nights")
                .by(Writer, "Okafor, Ada")
                .by(Artist, "Okafor, Ada")
                .by(Writer, "Reyes, Ben")
                .by(Colorist, "Lund, Cy"),
            "Okafor, Ada, writer and artist. *Harbor Nights*. Written by Ben Reyes. Colors by Cy Lund. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A comic first published in parts, pencilled and inked",
            "5.5.12",
            book("Harbor Nights")
                .by(Writer, "Okafor, Ada")
                .by(Penciller, "Reyes, Ben")
                .by(Inker, "Lund, Cy")
                .first_published_in("1964-66"),
            "Okafor, Ada, writer. *Harbor Nights*. 1964-66. Pencils by Ben Reyes. Inks by Cy Lund. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A novel inside a collected volume",
            "5.5.6",
            book("Three Winters")
                .author("Varga, Ilse")
                .first_published(1972)
                .within("Collected Novels")
                .by(Editor, "Lund, Cy")
                .at("245-326")
                .series("Harbor Library 187"),
            "Varga, Ilse. *Three Winters*. 1972. *Collected Novels*. Ed. Cy Lund. Boston: Harbor, 2019. 245-326. Print. Harbor Library 187.",
        ),
        // The form it was read in.
        case(
            "An e-book",
            "5.7.18",
            book("Low Tide").author("Reyes, Ben").format(Format::Ebook),
            "Reyes, Ben. *Low Tide*. Boston: Harbor, 2019. Digital file.",
        ),
        case(
            "An e-book of a named file type",
            "5.7.18",
            book("Low Tide")
                .author("Reyes, Ben")
                .format(Format::Ebook)
                .medium("Kindle file"),
            "Reyes, Ben. *Low Tide*. Boston: Harbor, 2019. Kindle file.",
        ),
        case(
            "An audiobook",
            "5.7.2",
            book("Low Tide")
                .author("Reyes, Ben")
                .by(Narrator, "Abbot, Di")
                .format(Format::Audiobook)
                .short("Harbor Audio"),
            "Reyes, Ben. *Low Tide*. Narr. Di Abbot. Harbor Audio, 2019. Digital file.",
        ),
        case(
            "An audiobook on disc",
            "5.7.2",
            book("Low Tide")
                .author("Reyes, Ben")
                .by(Narrator, "Abbot, Di")
                .format(Format::Audiobook)
                .short("Harbor Audio")
                .medium("CD"),
            "Reyes, Ben. *Low Tide*. Narr. Di Abbot. Harbor Audio, 2019. CD.",
        ),
        case(
            "A translated audiobook",
            "5.7.2",
            book("Winter Arithmetic")
                .author("Varga, Ilse")
                .by(Translator, "Hale, Tom")
                .by(Narrator, "Abbot, Di")
                .format(Format::Audiobook)
                .short("Harbor Audio"),
            "Varga, Ilse. *Winter Arithmetic*. Trans. Tom Hale. Narr. Di Abbot. Harbor Audio, 2019. Digital file.",
        ),
        // A work inside a book.
        case(
            "An essay in an anthology",
            "5.5.6",
            Make::of(Essay, "On Fog")
                .author("Okafor, Ada")
                .within("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("45-67"),
            "Okafor, Ada. \"On Fog.\" *Voices of the Coast*. Ed. Cy Lund. Boston: Harbor, 2019. 45-67. Print.",
        ),
        case(
            "An essay first published earlier, in an anthology",
            "5.5.6",
            Make::of(Essay, "On Fog")
                .author("Okafor, Ada")
                .first_published(1988)
                .within("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("45-67"),
            "Okafor, Ada. \"On Fog.\" 1988. *Voices of the Coast*. Ed. Cy Lund. Boston: Harbor, 2019. 45-67. Print.",
        ),
        case(
            "A translated story first published earlier, in an anthology",
            "5.5.6",
            Make::of(Story, "The Ferry")
                .author("Varga, Ilse")
                .first_published(1958)
                .by(Translator, "Hale, Tom")
                .within("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("83-88"),
            "Varga, Ilse. \"The Ferry.\" 1958. Trans. Tom Hale. *Voices of the Coast*. Ed. Cy Lund. Boston: Harbor, 2019. 83-88. Print.",
        ),
        case(
            "An anthology with more than three editors",
            "5.5.4",
            Make::of(Essay, "On Fog")
                .author("Okafor, Ada")
                .within("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .by(Editor, "Reyes, Ben")
                .by(Editor, "Abbot, Di")
                .by(Editor, "Hale, Tom")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("45-67"),
            "Okafor, Ada. \"On Fog.\" *Voices of the Coast*. Ed. Cy Lund et al. Boston: Harbor, 2019. 45-67. Print.",
        ),
        case(
            "An essay whose title names a book",
            "3.6.4",
            Make::of(Essay, "On the Weather of *Low Tide*")
                .author("Okafor, Ada")
                .within("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("45-67"),
            "Okafor, Ada. \"On the Weather of *Low Tide*.\" *Voices of the Coast*. Ed. Cy Lund. Boston: Harbor, 2019. 45-67. Print.",
        ),
        case(
            "An essay whose whole title is a book's, in a book whose title names it",
            "3.6.4",
            Make::of(Essay, "*Low Tide*")
                .author("Okafor, Ada")
                .within("Readings of Ben Reyes's *Low Tide*, New Edition")
                .by(Editor, "Lund, Cy")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("5-22"),
            "Okafor, Ada. \"*Low Tide*.\" *Readings of Ben Reyes's* Low Tide*, New Edition*. Ed. Cy Lund. Boston: Harbor, 2019. 5-22. Print.",
        ),
        case(
            "A book whose title names another book",
            "3.6.4",
            book("A Reader's Guide to *Low Tide*").author("Okafor, Ada"),
            "Okafor, Ada. *A Reader's Guide to* Low Tide. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A title with asterisks that mark nothing",
            "3.6.4",
            book("S*T*A*R Charts * and Tables").author("Okafor, Ada"),
            "Okafor, Ada. *S*T*A*R Charts * and Tables*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "An essay in a book by someone else",
            "5.5.8",
            Make::of(Essay, "On Fog")
                .author("Okafor, Ada")
                .within("Low Tide")
                .by(BookAuthor, "Reyes, Ben")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("201-14"),
            "Okafor, Ada. \"On Fog.\" *Low Tide*. By Ben Reyes. Boston: Harbor, 2019. 201-14. Print.",
        ),
        case(
            "An essay in an edited edition of someone else's book",
            "5.5.8",
            Make::of(Essay, "Reading *Low Tide*")
                .author("Okafor, Ada")
                .first_published(1987)
                .within("Low Tide")
                .by(Editor, "Lund, Cy")
                .by(BookAuthor, "Reyes, Ben")
                .edition("2nd ed.")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("173-82")
                .series("Harbor Critical Edition"),
            "Okafor, Ada. \"Reading *Low Tide*.\" 1987. *Low Tide*. By Ben Reyes. Ed. Cy Lund. 2nd ed. Boston: Harbor, 2019. 173-82. Print. Harbor Critical Edition.",
        ),
        case(
            "A book's author recorded on a book is left out",
            "5.5.8",
            book("Low Tide")
                .author("Okafor, Ada")
                .by(BookAuthor, "Reyes, Ben"),
            "Okafor, Ada. *Low Tide*. Boston: Harbor, 2019. Print.",
        ),
        case(
            "A translated story in an anthology",
            "5.5.6",
            Make::of(Story, "The Ferry")
                .author("Varga, Ilse")
                .by(Translator, "Hale, Tom")
                .within("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("83-88"),
            "Varga, Ilse. \"The Ferry.\" Trans. Tom Hale. *Voices of the Coast*. Ed. Cy Lund. Boston: Harbor, 2019. 83-88. Print.",
        ),
        case(
            "A poem in the poet's own collection",
            "5.5.6",
            Make::of(Poem, "Low Water")
                .author("Okafor, Ada")
                .within("Tide Tables")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("12"),
            "Okafor, Ada. \"Low Water.\" *Tide Tables*. Boston: Harbor, 2019. 12. Print.",
        ),
        case(
            "A story whose title is a question",
            "5.5.6",
            Make::of(Story, "Who Goes There?")
                .author("Okafor, Ada")
                .within("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("5-9"),
            "Okafor, Ada. \"Who Goes There?\" *Voices of the Coast*. Ed. Cy Lund. Boston: Harbor, 2019. 5-9. Print.",
        ),
        case(
            "A title with a quotation inside it",
            "3.6.4",
            Make::of(Essay, "Reading \"Low Tide\" Again")
                .author("Okafor, Ada")
                .within("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("70-75"),
            "Okafor, Ada. \"Reading 'Low Tide' Again.\" *Voices of the Coast*. Ed. Cy Lund. Boston: Harbor, 2019. 70-75. Print.",
        ),
        case(
            "An essay with no page numbers",
            "5.5.6",
            Make::of(Essay, "On Fog")
                .author("Okafor, Ada")
                .within("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .city("Boston")
                .short("Harbor")
                .date("2019"),
            "Okafor, Ada. \"On Fog.\" *Voices of the Coast*. Ed. Cy Lund. Boston: Harbor, 2019. N. pag. Print.",
        ),
        case(
            "An essay in one volume of an anthology",
            "5.5.14",
            Make::of(Essay, "On Fog")
                .author("Okafor, Ada")
                .within("Voices of the Coast")
                .by(Editor, "Lund, Cy")
                .edition("2nd")
                .volume("1")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("45-67"),
            "Okafor, Ada. \"On Fog.\" *Voices of the Coast*. Ed. Cy Lund. 2nd ed. Vol. 1. Boston: Harbor, 2019. 45-67. Print.",
        ),
        // Periodicals.
        case(
            "An article in a scholarly journal",
            "5.4.2",
            Make::of(Article, "Fog Signals of the North Coast")
                .author("Reyes, Ben")
                .within("Journal of Coastal History")
                .number("12.3")
                .date("2010")
                .at("45-67"),
            "Reyes, Ben. \"Fog Signals of the North Coast.\" *Journal of Coastal History* 12.3 (2010): 45-67. Print.",
        ),
        case(
            "A journal that numbers only its issues",
            "5.4.3",
            Make::of(Article, "Fog Signals of the North Coast")
                .author("Reyes, Ben")
                .within("Coastal Notes")
                .number("41")
                .date("2010")
                .at("45-67"),
            "Reyes, Ben. \"Fog Signals of the North Coast.\" *Coastal Notes* 41 (2010): 45-67. Print.",
        ),
        case(
            "An article in a monthly magazine",
            "5.4.6",
            Make::of(Article, "The Last Keeper")
                .author("Okafor, Ada")
                .within("Harbor Monthly")
                .date("2014-09")
                .at("20-24"),
            "Okafor, Ada. \"The Last Keeper.\" *Harbor Monthly* Sept. 2014: 20-24. Print.",
        ),
        case(
            "An article in a newspaper",
            "5.4.5",
            Make::of(Article, "Ferry Service to End")
                .author("Lund, Cy")
                .within("Harbor Courier")
                .date("2015-05-05")
                .at("A1+"),
            "Lund, Cy. \"Ferry Service to End.\" *Harbor Courier* 5 May 2015: A1+. Print.",
        ),
        case(
            "A periodical's name drops its opening The",
            "5.4.5",
            Make::of(Article, "Ferry Service to End")
                .author("Lund, Cy")
                .within("The Harbor Courier")
                .date("2015-05-05")
                .at("A1+"),
            "Lund, Cy. \"Ferry Service to End.\" *Harbor Courier* 5 May 2015: A1+. Print.",
        ),
        case(
            "An unsigned article",
            "5.4.9",
            Make::of(Article, "Ferry Service to End")
                .within("Harbor Courier")
                .date("2015-05-05")
                .at("B3"),
            "\"Ferry Service to End.\" *Harbor Courier* 5 May 2015: B3. Print.",
        ),
        case(
            "An article with no page numbers",
            "5.4.2",
            Make::of(Article, "The Last Keeper")
                .author("Okafor, Ada")
                .within("Harbor Monthly")
                .date("2014-09"),
            "Okafor, Ada. \"The Last Keeper.\" *Harbor Monthly* Sept. 2014: n. pag. Print.",
        ),
        case(
            "A journal article read on the web",
            "5.6.3",
            Make::of(Article, "Fog Signals of the North Coast")
                .author("Reyes, Ben")
                .within("Journal of Coastal History")
                .number("12.3")
                .date("2010")
                .at("45-67")
                .accessed("2015-05-06"),
            "Reyes, Ben. \"Fog Signals of the North Coast.\" *Journal of Coastal History* 12.3 (2010): 45-67. Web. 6 May 2015.",
        ),
        // The web.
        case(
            "A page on a web site",
            "5.6.2",
            Make::of(Web, "How Fog Forms")
                .author("Abbot, Di")
                .within("Coast Watch")
                .short("Harbor Historical Society")
                .date("2015-05-05")
                .accessed("2015-05-06"),
            "Abbot, Di. \"How Fog Forms.\" *Coast Watch*. Harbor Historical Society, 5 May 2015. Web. 6 May 2015.",
        ),
        case(
            "A page with no author, publisher, or date",
            "5.6.2",
            Make::of(Web, "How Fog Forms")
                .within("Coast Watch")
                .accessed("2015-05-06"),
            "\"How Fog Forms.\" *Coast Watch*. N.p., n.d. Web. 6 May 2015.",
        ),
        case(
            "A whole web site",
            "5.6.2",
            Make::of(Web, "Coast Watch")
                .short("Harbor Historical Society")
                .date("2015")
                .accessed("2015-05-06"),
            "*Coast Watch*. Harbor Historical Society, 2015. Web. 6 May 2015.",
        ),
        // Films and performances.
        case(
            "A film",
            "5.7.3",
            Make::of(Film, "Low Tide")
                .by(Director, "Reyes, Ben")
                .short("Harbor Pictures")
                .date("2010"),
            "*Low Tide*. Dir. Ben Reyes. Harbor Pictures, 2010. Film.",
        ),
        case(
            "A film with its performers",
            "5.7.3",
            Make::of(Film, "Low Tide")
                .by(Director, "Reyes, Ben")
                .by(Performer, "Okafor, Ada")
                .by(Performer, "Lund, Cy")
                .by(Performer, "Abbot, Di")
                .short("Harbor Pictures")
                .date("2010"),
            "*Low Tide*. Dir. Ben Reyes. Perf. Ada Okafor, Cy Lund, and Di Abbot. Harbor Pictures, 2010. Film.",
        ),
        case(
            "A film watched on disc",
            "5.7.3",
            Make::of(Film, "Low Tide")
                .by(Director, "Reyes, Ben")
                .short("Harbor Pictures")
                .date("2010")
                .medium("DVD"),
            "*Low Tide*. Dir. Ben Reyes. Harbor Pictures, 2010. DVD.",
        ),
        case(
            "An older film watched on disc",
            "5.7.3",
            Make::of(Film, "Low Tide")
                .by(Director, "Reyes, Ben")
                .by(Performer, "Okafor, Ada")
                .first_published(1951)
                .short("Harbor Pictures")
                .date("2010")
                .medium("DVD"),
            "*Low Tide*. Dir. Ben Reyes. Perf. Ada Okafor. 1951. Harbor Pictures, 2010. DVD.",
        ),
        case(
            "A play seen on stage",
            "5.7.4",
            Make::of(Performance, "The Ferry")
                .author("Varga, Ilse")
                .by(Director, "Reyes, Ben")
                .by(Performer, "Okafor, Ada")
                .at("Harbor Playhouse")
                .city("Boston")
                .date("2015-05-05"),
            "*The Ferry*. By Ilse Varga. Dir. Ben Reyes. Perf. Ada Okafor. Harbor Playhouse, Boston. 5 May 2015. Performance.",
        ),
        case(
            "A concert",
            "5.7.4",
            Make::of(Performance, "Songs of the Coast")
                .by(Performer, "Lakeland Chamber Players")
                .at("Lakeland Hall")
                .city("Lakeland")
                .date("2016-11-12"),
            "*Songs of the Coast*. Perf. Lakeland Chamber Players. Lakeland Hall, Lakeland. 12 Nov. 2016. Performance.",
        ),
        // Kinds with only a plain shape so far.
        case(
            "A television episode",
            "5.7.1",
            Make::of(Television, "The Storm")
                .within("Harbor Lives")
                .by(Narrator, "Abbot, Di")
                .short("Coast Network")
                .date("2015-05-05"),
            "\"The Storm.\" *Harbor Lives*. Narr. Di Abbot. Coast Network. 5 May 2015. Television.",
        ),
        case(
            "A television episode seen on a local station",
            "5.7.1",
            Make::of(Television, "The Storm")
                .within("Harbor Lives")
                .short("Coast Network")
                .at("WHBR")
                .city("Boston")
                .date("2015-05-05"),
            "\"The Storm.\" *Harbor Lives*. Coast Network. WHBR, Boston. 5 May 2015. Television.",
        ),
        case(
            "A music recording, plainly",
            "5.7.2",
            Make::of(Recording, "Songs of the Coast")
                .author("Lakeland Chamber Players")
                .short("Harbor Records")
                .date("2012"),
            "Lakeland Chamber Players. *Songs of the Coast*. Harbor Records, 2012. CD.",
        ),
        case(
            "Something of no listed kind, plainly",
            "5.7",
            Make::of(Other, "Harbor Chart No. 4")
                .author("Harbor Historical Society")
                .date("1890")
                .medium("Map"),
            "Harbor Historical Society. *Harbor Chart No. 4*. 1890. Map.",
        ),
        case(
            "An unpublished typescript with no date",
            "5.7.12",
            Make::of(Other, "Notes on the Harbor")
                .author("Reyes, Ben")
                .medium("TS"),
            "Reyes, Ben. *Notes on the Harbor*. N.d. TS.",
        ),
        case(
            "An unpublished manuscript",
            "5.7.12",
            Make::of(Other, "Notes on the Harbor")
                .author("Reyes, Ben")
                .date("1890")
                .medium("MS"),
            "Reyes, Ben. *Notes on the Harbor*. 1890. MS.",
        ),
        // A citation typed by hand.
        case(
            "A hand-typed citation takes the place of the made one",
            "",
            book("Low Tide").author("Reyes, Ben").typed(
                "Reyes, Ben. *Low Tide*. Privately printed for the author's friends, 2019. Print.",
            ),
            "Reyes, Ben. *Low Tide*. Privately printed for the author's friends, 2019. Print.",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mla::{Citation, Style, cite};

    #[test]
    fn every_case_gives_its_citation() {
        let mut wrong = Vec::new();
        for case in all() {
            let made = cite(&case.work, Style::Mla7).marked();
            if made != case.expected {
                wrong.push(format!(
                    "{}\n  made:     {made}\n  expected: {}",
                    case.name, case.expected
                ));
            }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    /// Writes every case to a page for reading through, when asked:
    /// `WORKS_WRITE_EXAMPLES=/a/folder cargo test -p works-core
    /// examples`. The page is made by the HTML renderer itself, so it
    /// shows what the app will show.
    #[test]
    fn examples_page() {
        let mut page = String::from(
            "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n\
             <title>works-read: MLA 7 examples</title>\n<style>\n\
             body { font: 17px/1.5 Georgia, serif; max-width: 46em; margin: 2em auto; padding: 0 1em; }\n\
             h1 { font-size: 1.4em; }\n\
             .case { margin: 1.2em 0; }\n\
             .name { font: 13px/1.4 sans-serif; color: #555; }\n\
             .cite { margin: 0.2em 0 0; padding-left: 2em; text-indent: -2em; }\n\
             </style></head><body>\n<h1>MLA 7 examples</h1>\n\
             <p>Every work here is made up. Each entry shows the rule it tests, the section of the \
             MLA Handbook (7th ed.) the rule comes from, and the citation the app makes. \
             Entries marked in bold were not seen in any published guide to the seventh edition: \
             they are the ones to check against the handbook itself.</p>\n",
        );
        for (number, case) in all().iter().enumerate() {
            let section = if case.section.is_empty() {
                String::new()
            } else {
                format!(" (MLA 7 section {}){}", case.section, standing(case))
            };
            page.push_str(&format!(
                "<div class=\"case\"><div class=\"name\">{}. {}{}</div><p class=\"cite\">{}</p></div>\n",
                number + 1,
                Citation::from_marked(&case.name.replace('*', "")).html(),
                section,
                cite(&case.work, Style::Mla7).html()
            ));
        }
        page.push_str("</body></html>\n");
        // The page holds only what the renderer wrote and the fixed
        // frame above.
        assert_eq!(page.matches("<p class=\"cite\">").count(), all().len());
        if let Some(folder) = std::env::var_os("WORKS_WRITE_EXAMPLES") {
            let path = std::path::Path::new(&folder).join("mla7-examples.html");
            std::fs::write(&path, &page).unwrap();
        }
    }

    #[test]
    fn every_case_is_named_once_and_cites_the_handbook() {
        let cases = all();
        let mut names: Vec<&str> = cases.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), cases.len(), "two cases share a name");
        for case in &cases {
            // Only a hand-typed citation follows no rule.
            let typed = case.work.citation_override.is_some();
            assert_eq!(case.section.is_empty(), typed, "{}", case.name);
            assert!(
                case.section.chars().all(|c| c.is_ascii_digit() || c == '.'),
                "{}",
                case.name
            );
        }
        assert!(cases.len() >= 60);
    }

    #[test]
    fn the_unchecked_cases_are_real_cases() {
        let cases = all();
        for name in FORMS_UNCHECKED {
            assert!(cases.iter().any(|c| c.name == *name), "{name}");
        }
        // The sections on a list's order are tested with the list.
        for section in SECTIONS_CHECKED {
            assert!(
                cases.iter().any(|c| c.section == *section) || section.starts_with("5.3"),
                "{section}"
            );
        }
    }

    #[test]
    fn every_kind_of_work_has_a_case() {
        let cases = all();
        for kind in WorkType::ALL {
            assert!(cases.iter().any(|c| c.work.work_type == *kind), "{kind}");
        }
    }

    #[test]
    fn every_citation_ends_its_sentences() {
        for case in all() {
            let made = cite(&case.work, Style::Mla7).plain();
            assert!(made.ends_with('.'), "{}: {made}", case.name);
            assert!(!made.contains(".."), "{}: {made}", case.name);
            assert!(!made.contains("  "), "{}: {made}", case.name);
            assert!(!made.contains(" ."), "{}: {made}", case.name);
        }
    }
}
