//! The MLA Handbook for Writers of Research Papers, seventh edition
//! (2009), as fixed rules.
//!
//! An entry is a run of elements, each closed by a full stop: who made
//! the work, what it is called, who else worked on it, and where, by
//! whom, and when it was published, ending with the medium it was read
//! in. Which elements there are, and their order, depends on the kind
//! of work. Section numbers in the comments are the handbook's.

use super::spans::Citation;
use super::{dates, names, publisher};
use crate::model::{PersonName, WorkDetails};
use crate::{Format, Role, WorkType};

/// An entry under construction.
struct Entry {
    out: Citation,
}

impl Entry {
    fn new() -> Self {
        Self {
            out: Citation::new(),
        }
    }

    /// Adds one element and closes it with a full stop, unless it
    /// already ends in a mark that closes a sentence: a title that is
    /// a question keeps its question mark and gains nothing (3.6.1).
    fn element(&mut self, element: &Citation) {
        if element.is_empty() {
            return;
        }
        if !self.out.is_empty() {
            self.out.push(" ");
        }
        self.out.append(element);
        if !closes_a_sentence(element) {
            self.out.push(".");
        }
    }

    fn text(&mut self, text: &str) {
        let mut element = Citation::new();
        element.push(text);
        self.element(&element);
    }

    fn optional(&mut self, text: Option<String>) {
        if let Some(text) = text {
            self.text(&text);
        }
    }
}

/// Whether the text already ends as a sentence does, counting a closing
/// quotation mark after the full stop.
fn closes_a_sentence(element: &Citation) -> bool {
    let text = element.plain();
    let mut end = text.chars().rev();
    match end.next() {
        Some('.' | '?' | '!') => true,
        Some('"' | '”') => matches!(end.next(), Some('.' | '?' | '!')),
        _ => false,
    }
}

fn people(work: &WorkDetails, role: Role) -> Vec<&PersonName> {
    work.contributors
        .iter()
        .filter(|c| c.role == role)
        .map(|c| &c.name)
        .collect()
}

/// A title as stretches of text, each marked or not as the title of
/// a work published on its own that this title names (3.6.4). Such a
/// title is written between asterisks: `On the Weather of *Low Tide*`.
///
/// A pair of asterisks marks a title only where it wraps whole words:
/// the first has no letter or digit before it and no space after it,
/// and the second the reverse. Any other asterisk is an asterisk, so
/// a title that is spelled with them stays as it is.
fn title_parts(text: &str) -> Vec<(&str, bool)> {
    let opens = |at: usize| {
        let before = text[..at].chars().next_back();
        let after = text[at + 1..].chars().next();
        !before.is_some_and(char::is_alphanumeric)
            && after.is_some_and(|c| !c.is_whitespace() && c != '*')
    };
    let closes = |at: usize| {
        let before = text[..at].chars().next_back();
        let after = text[at + 1..].chars().next();
        before.is_some_and(|c| !c.is_whitespace() && c != '*')
            && !after.is_some_and(char::is_alphanumeric)
    };
    let stars: Vec<usize> = text.match_indices('*').map(|(at, _)| at).collect();
    let mut parts = Vec::new();
    let mut from = 0;
    let mut next = 0;
    while let Some(&open) = stars.get(next) {
        next += 1;
        if !opens(open) {
            continue;
        }
        let Some(found) = stars[next..].iter().position(|&at| closes(at)) else {
            break;
        };
        let close = stars[next + found];
        parts.push((&text[from..open], false));
        parts.push((&text[open + 1..close], true));
        from = close + 1;
        next += found + 1;
    }
    parts.push((&text[from..], false));
    parts.retain(|(part, _)| !part.is_empty());
    parts
}

/// A title without the asterisks that mark a title inside it.
fn unmarked(text: &str) -> String {
    title_parts(text)
        .into_iter()
        .map(|(part, _)| part)
        .collect()
}

/// The title with its subtitle after a colon. A title that ends in a
/// question or exclamation mark takes no colon after it.
fn full_title(work: &WorkDetails) -> String {
    let title = work.title.as_str();
    match &work.subtitle {
        Some(subtitle) if unmarked(title).ends_with(['?', '!']) => format!("{title} {subtitle}"),
        Some(subtitle) => format!("{title}: {subtitle}"),
        None => title.to_owned(),
    }
}

/// A title of something published on its own, in italics (3.6.2). A
/// title it names is set apart by being left upright (3.6.4).
fn italic_title(text: &str) -> Citation {
    let mut title = Citation::new();
    for (part, named) in title_parts(text) {
        if named {
            title.push(part);
        } else {
            title.push_italic(part);
        }
    }
    title
}

/// A title of something published inside a larger work, in quotation
/// marks, with the closing full stop inside them (3.6.3). Quotation
/// marks within it become single ones, and a title it names is in
/// italics (3.6.4).
fn quoted_title(text: &str) -> Citation {
    let mut title = Citation::new();
    title.push("\"");
    for (part, named) in title_parts(text) {
        let inner: String = part
            .chars()
            .map(|c| match c {
                '"' => '\'',
                '“' => '‘',
                '”' => '’',
                other => other,
            })
            .collect();
        if named {
            title.push_italic(&inner);
        } else {
            title.push(&inner);
        }
    }
    if !unmarked(text).ends_with(['.', '?', '!']) {
        title.push(".");
    }
    title.push("\"");
    title
}

/// "Trans. Tom Hale", "Ed. Ann Lee and Cy Lund": a role and those who
/// held it, in reading order.
fn credit(label: &str, who: &[&PersonName]) -> Option<String> {
    if who.is_empty() {
        return None;
    }
    let listed: Vec<String> = who.iter().map(|name| names::natural(name)).collect();
    Some(format!("{label} {}", names::series(&listed)))
}

/// The same for those who wrote, edited, or translated a book: more than
/// three are given as the first "et al.", as at the head of an entry
/// (5.5.4). Performers are not cut short: which of them to name is
/// the owner's choice.
fn book_credit(label: &str, who: &[&PersonName]) -> Option<String> {
    match who {
        [first, _, _, _, ..] => Some(format!("{label} {} et al.", names::natural(first))),
        _ => credit(label, who),
    }
}

/// The roles credited after a title, each with its abbreviation.
const AFTER_TITLE: &[(Role, &str)] = &[
    (Role::Editor, "Ed."),
    (Role::Translator, "Trans."),
    (Role::Illustrator, "Illus."),
    (Role::Introduction, "Introd."),
    (Role::Foreword, "Fwd."),
    (Role::Afterword, "Afterword by"),
    (Role::Narrator, "Narr."),
    (Role::Director, "Dir."),
    (Role::Performer, "Perf."),
];

/// The credits for `roles`, in the order each role first appears on
/// the work, which is the order of its title page.
fn credits(entry: &mut Entry, work: &WorkDetails, roles: &[Role]) {
    let mut done: Vec<Role> = Vec::new();
    for contributor in &work.contributors {
        let role = contributor.role;
        if !roles.contains(&role) || done.contains(&role) {
            continue;
        }
        done.push(role);
        if let Some((_, label)) = AFTER_TITLE.iter().find(|(r, _)| *r == role) {
            let who = people(work, role);
            entry.optional(match role {
                Role::Editor | Role::Translator => book_credit(label, &who),
                _ => credit(label, &who),
            });
        }
    }
}

/// Who an entry is filed under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Filed<'a> {
    pub people: Vec<&'a PersonName>,
    /// Whether they are the editors of a collection with no author,
    /// and so are marked as editors and not credited again after the
    /// title.
    pub as_editors: bool,
    /// What the first of them did on a comic, when the entry is filed
    /// under one of its makers: "writer", "writer and artist".
    pub made: Option<String>,
}

/// The roles of a comic's makers, each with the word for the person
/// and the words that credit the work.
const MAKERS: &[(Role, &str, &str)] = &[
    (Role::Writer, "writer", "Written by"),
    (Role::Artist, "artist", "Art by"),
    (Role::Penciller, "penciller", "Pencils by"),
    (Role::Inker, "inker", "Inks by"),
    (Role::Colorist, "colorist", "Colors by"),
    (Role::Letterer, "letterer", "Letters by"),
];

/// The person a comic is filed under: whoever is credited first among
/// its makers, as the entry gives them (5.5.12).
fn first_maker(work: &WorkDetails) -> Option<&PersonName> {
    work.contributors
        .iter()
        .find(|c| MAKERS.iter().any(|(role, _, _)| *role == c.role))
        .map(|c| &c.name)
}

/// What one person did on a comic, in words: "writer and artist".
fn made_by(work: &WorkDetails, person: &PersonName) -> String {
    let did: Vec<String> = MAKERS
        .iter()
        .filter(|(role, _, _)| {
            work.contributors
                .iter()
                .any(|c| c.role == *role && &c.name == person)
        })
        .map(|(_, word, _)| (*word).to_owned())
        .collect();
    names::series(&did)
}

/// The credits of a comic's other makers, after its title: "Art by
/// Dean Haspiel." (5.5.12). The person the entry is filed under has
/// already been named with what they did.
fn makers(entry: &mut Entry, work: &WorkDetails) {
    if !people(work, Role::Author).is_empty() {
        return;
    }
    let Some(first) = first_maker(work) else {
        return;
    };
    for (role, _, by) in MAKERS {
        let others: Vec<&PersonName> = people(work, *role)
            .into_iter()
            .filter(|person| *person != first)
            .collect();
        entry.optional(credit(by, &others));
    }
}

/// The people an entry opens with (5.5.2, 5.5.4): its authors, or for
/// a book with no author its editors (5.5.3), or for a comic the
/// first of its makers (5.5.12). With none of these, and for a film,
/// a performance, or a broadcast always, the entry opens with its
/// title (5.5.9).
pub(super) fn filed_under(work: &WorkDetails) -> Option<Filed<'_>> {
    if matches!(
        work.work_type,
        WorkType::Film | WorkType::Performance | WorkType::Television
    ) {
        return None;
    }
    let authors = people(work, Role::Author);
    if !authors.is_empty() {
        return Some(Filed {
            people: authors,
            as_editors: false,
            made: None,
        });
    }
    if let Some(first) = first_maker(work) {
        // One person who made the whole comic is simply its author.
        let alone = work
            .contributors
            .iter()
            .filter(|c| MAKERS.iter().any(|(role, _, _)| *role == c.role))
            .all(|c| &c.name == first);
        return Some(Filed {
            people: vec![first],
            as_editors: false,
            made: (!alone).then(|| made_by(work, first)),
        });
    }
    let editors = people(work, Role::Editor);
    if work.work_type == WorkType::Book && !editors.is_empty() {
        return Some(Filed {
            people: editors,
            as_editors: true,
            made: None,
        });
    }
    None
}

/// Writes the element an entry opens with, and says whether it named
/// the editors. In a list, an entry by exactly the people of the entry
/// above it gives three hyphens in place of their names (5.3.4).
fn lead(entry: &mut Entry, work: &WorkDetails, repeated: bool) -> bool {
    let Some(filed) = filed_under(work) else {
        return false;
    };
    let who = if repeated {
        "---".to_owned()
    } else {
        names::leading(&filed.people, true)
    };
    if filed.as_editors {
        let mark = if filed.people.len() == 1 {
            "ed."
        } else {
            "eds."
        };
        entry.text(&format!("{who}, {mark}"));
    } else if let Some(made) = &filed.made {
        entry.text(&format!("{who}, {made}"));
    } else {
        entry.text(&who);
    }
    filed.as_editors
}

/// "2nd ed.", "Rev. ed." (5.5.13). What is stored may be the whole
/// statement, the statement as a title page words it ("Second
/// edition"), or only the number or word.
fn edition(work: &WorkDetails) -> Option<String> {
    let stated = work.edition_statement.as_ref()?.as_str();
    let lower = stated.to_lowercase();
    if lower.contains("ed.") {
        return Some(stated.to_owned());
    }
    // The word itself is dropped, by its length, which lowering the
    // letters of "edition" does not change.
    let kind = match lower.strip_suffix("edition") {
        Some(_) => stated[..stated.len() - "edition".len()].trim_end(),
        None => stated,
    };
    let short = match kind.to_lowercase().as_str() {
        "first" => "1st",
        "second" => "2nd",
        "third" => "3rd",
        "fourth" => "4th",
        "fifth" => "5th",
        "sixth" => "6th",
        "seventh" => "7th",
        "eighth" => "8th",
        "ninth" => "9th",
        "tenth" => "10th",
        "revised" => "Rev.",
        "abridged" => "Abr.",
        "enlarged" => "Enl.",
        _ => kind,
    };
    if short.is_empty() {
        return None;
    }
    Some(format!("{short} ed."))
}

/// "Vol. 2" (5.5.14).
fn volume(work: &WorkDetails) -> Option<String> {
    let stated = work.volume.as_ref()?.as_str();
    if stated.to_lowercase().starts_with("vol") {
        Some(stated.to_owned())
    } else {
        Some(format!("Vol. {stated}"))
    }
}

/// The publisher as cited: the short form the owner recorded, or the
/// printed name shortened as far as a rule can (7.5).
fn publisher_name(work: &WorkDetails) -> Option<String> {
    match (&work.publisher_short, &work.publisher) {
        (Some(short), _) => Some(short.to_string()),
        (None, Some(printed)) => Some(publisher::shorten(printed.as_str())),
        (None, None) => None,
    }
}

fn year(work: &WorkDetails) -> Option<String> {
    work.publication_date.map(|date| date.year().to_string())
}

/// "Boston: Harbor, 2019", with the handbook's stand-ins for whatever
/// the book does not say (5.5.24): "N.p." for no place, "n.p." for no
/// publisher, "n.d." for no date.
///
/// A book from before 1900 gives its city and year alone, with a comma
/// between them (5.5.23).
fn imprint(work: &WorkDetails) -> String {
    let city = work.publication_city.as_ref().map(ToString::to_string);
    if let Some(date) = work.publication_date
        && date.year().get() < 1900
    {
        return format!("{}, {}", city.as_deref().unwrap_or("N.p."), date.year());
    }
    format!(
        "{}: {}, {}",
        city.as_deref().unwrap_or("N.p."),
        publisher_name(work).as_deref().unwrap_or("n.p."),
        year(work).as_deref().unwrap_or("n.d.")
    )
}

/// "Harbor, 2019": who issued a film or a recording, and when. These
/// give no city (5.7.2, 5.7.3).
fn issuer(work: &WorkDetails) -> String {
    match (publisher_name(work), year(work)) {
        (Some(who), Some(when)) => format!("{who}, {when}"),
        (Some(who), None) => format!("{who}, n.d."),
        (None, Some(when)) => when,
        (None, None) => "n.d.".to_owned(),
    }
}

/// The medium of publication, which every entry names (5.5.1). What
/// the owner recorded comes first. Anything read on the web says so.
/// Otherwise it follows from the kind of work and the form it took.
fn medium(work: &WorkDetails) -> String {
    if let Some(recorded) = &work.medium {
        return recorded.to_string();
    }
    if work.accessed_on.is_some() {
        return "Web".to_owned();
    }
    match work.work_type {
        WorkType::Film => "Film",
        WorkType::Performance => "Performance",
        WorkType::Television => "Television",
        WorkType::Web => "Web",
        WorkType::Recording => "CD",
        _ => match work.format {
            Format::Print => "Print",
            // A file whose type is not known (5.7.18).
            Format::Ebook | Format::Audiobook => "Digital file",
        },
    }
    .to_owned()
}

/// The medium, then for anything read on the web the day it was read
/// (5.6.1), then a series the work belongs to (5.5.15).
fn close(entry: &mut Entry, work: &WorkDetails) {
    entry.text(&medium(work));
    if let Some(day) = work.accessed_on {
        entry.text(&dates::full(day));
    }
    entry.optional(work.series.as_ref().map(ToString::to_string));
}

/// The year a work first appeared, when that is not the year of the
/// edition in hand.
fn first_year(work: &WorkDetails) -> Option<String> {
    work.original_publication
        .as_ref()
        .map(ToString::to_string)
        .filter(|first| Some(first) != year(work).as_ref())
}

/// A book (5.5).
fn book(work: &WorkDetails, repeated: bool) -> Citation {
    let mut entry = Entry::new();
    let editors_lead = lead(&mut entry, work, repeated);
    entry.element(&italic_title(&full_title(work)));
    // A book published again gives its first year after the title
    // (5.5.16).
    entry.optional(first_year(work));
    // A book-length work inside a larger volume, such as a novel in a
    // collected edition, keeps its italics, and the volume's title
    // follows (5.5.6).
    if let Some(volume) = &work.container_title {
        entry.element(&italic_title(volume.as_str()));
    }
    makers(&mut entry, work);
    let mut roles = vec![
        Role::Translator,
        Role::Illustrator,
        Role::Introduction,
        Role::Foreword,
        Role::Afterword,
        Role::Narrator,
        Role::Director,
        Role::Performer,
    ];
    if !editors_lead {
        roles.push(Role::Editor);
    }
    credits(&mut entry, work, &roles);
    entry.optional(edition(work));
    entry.optional(volume(work));
    if work.format == Format::Audiobook {
        // Cited as a sound recording (5.7.2), which gives no city.
        entry.text(&issuer(work));
    } else {
        entry.text(&imprint(work));
    }
    // The pages it takes up in the larger volume.
    if work.container_title.is_some() {
        entry.optional(work.location.as_ref().map(ToString::to_string));
    }
    close(&mut entry, work);
    entry.out
}

/// A work inside a book: an essay, a story, a poem in an anthology or
/// a collection (5.5.6). Its own translator follows its title; the
/// collection's editor follows the collection's.
fn in_collection(work: &WorkDetails, repeated: bool) -> Citation {
    let mut entry = Entry::new();
    lead(&mut entry, work, repeated);
    entry.element(&quoted_title(&full_title(work)));
    // The year the piece first appeared may follow its title (5.5.6).
    entry.optional(first_year(work));
    credits(&mut entry, work, &[Role::Translator]);
    if let Some(collection) = &work.container_title {
        entry.element(&italic_title(collection.as_str()));
        // A book by someone other than the piece's author names them
        // after its title, before whoever edited it (5.5.8).
        entry.optional(book_credit("By", &people(work, Role::BookAuthor)));
    }
    credits(
        &mut entry,
        work,
        &[
            Role::Editor,
            Role::Illustrator,
            Role::Introduction,
            Role::Foreword,
            Role::Afterword,
            Role::Narrator,
        ],
    );
    entry.optional(edition(work));
    entry.optional(volume(work));
    entry.text(&imprint(work));
    // The pages the work takes up; "N. pag." when it has none.
    let pages = work.location.as_ref().map(ToString::to_string);
    if work.format == Format::Print {
        entry.text(pages.as_deref().unwrap_or("N. pag."));
    } else {
        entry.optional(pages);
    }
    close(&mut entry, work);
    entry.out
}

/// An article in a periodical (5.4). A scholarly journal is cited by
/// volume and issue with its year in parentheses (5.4.2); a magazine
/// or a newspaper by its date alone (5.4.5, 5.4.6). Which one this is
/// shows in whether a volume number was recorded.
fn article(work: &WorkDetails, repeated: bool) -> Citation {
    let mut entry = Entry::new();
    lead(&mut entry, work, repeated);
    entry.element(&quoted_title(&full_title(work)));
    credits(&mut entry, work, &[Role::Translator]);

    let mut issue = Citation::new();
    if let Some(periodical) = &work.container_title {
        // A periodical's name is given without its opening "The".
        let name = periodical.as_str();
        issue.push_italic(name.strip_prefix("The ").unwrap_or(name));
    }
    let date = work.publication_date;
    match &work.container_number {
        Some(number) => {
            let year = date.map_or("n.d.".to_owned(), |d| d.year().to_string());
            issue.push(&format!(" {number} ({year})"));
        }
        None => {
            let date = date.map_or("n.d.".to_owned(), dates::partial);
            issue.push(&format!(" {date}"));
        }
    }
    // Pages follow a colon; with none, "n. pag." takes their place.
    let pages = work.location.as_ref().map(ToString::to_string);
    issue.push(&format!(": {}", pages.as_deref().unwrap_or("n. pag.")));
    entry.element(&issue);
    close(&mut entry, work);
    entry.out
}

/// A page or a whole site on the web (5.6.2): the page in quotation
/// marks and the site in italics, or the site alone; then who
/// publishes the site and when the page was posted, with the
/// handbook's stand-ins for what the site does not say.
fn web(work: &WorkDetails, repeated: bool) -> Citation {
    let mut entry = Entry::new();
    lead(&mut entry, work, repeated);
    match &work.container_title {
        Some(site) => {
            entry.element(&quoted_title(&full_title(work)));
            entry.element(&italic_title(site.as_str()));
        }
        None => entry.element(&italic_title(&full_title(work))),
    }
    credits(&mut entry, work, &[Role::Editor, Role::Translator]);
    let sponsor = publisher_name(work);
    let posted = work.publication_date.map(dates::partial);
    entry.text(&format!(
        "{}, {}",
        sponsor.as_deref().unwrap_or("N.p."),
        posted.as_deref().unwrap_or("n.d.")
    ));
    close(&mut entry, work);
    entry.out
}

/// A film or a video recording (5.7.3): title first, then its
/// director and performers, its distributor, and its year.
fn film(work: &WorkDetails) -> Citation {
    let mut entry = Entry::new();
    entry.element(&italic_title(&full_title(work)));
    entry.optional(credit("Screenplay by", &people(work, Role::Author)));
    credits(
        &mut entry,
        work,
        &[Role::Director, Role::Performer, Role::Narrator],
    );
    // A film seen in a later release gives the year it first came out
    // before who released this one (5.7.3).
    entry.optional(first_year(work));
    entry.text(&issuer(work));
    close(&mut entry, work);
    entry.out
}

/// A live performance (5.7.4): title, who wrote, directed, and
/// performed it, then where and on what day it was seen.
fn performance(work: &WorkDetails) -> Citation {
    let mut entry = Entry::new();
    entry.element(&italic_title(&full_title(work)));
    entry.optional(credit("By", &people(work, Role::Author)));
    credits(&mut entry, work, &[Role::Director, Role::Performer]);
    let venue = work.location.as_ref().map(ToString::to_string);
    let city = work.publication_city.as_ref().map(ToString::to_string);
    let place: Vec<String> = [venue, city].into_iter().flatten().collect();
    if !place.is_empty() {
        entry.text(&place.join(", "));
    }
    entry.optional(work.publication_date.map(dates::partial));
    close(&mut entry, work);
    entry.out
}

/// A television or radio broadcast (5.7.1): the episode in quotation
/// marks, the programme in italics, the network, the local station
/// and its city if known, and the day it was broadcast.
fn broadcast(work: &WorkDetails) -> Citation {
    let mut entry = Entry::new();
    match &work.container_title {
        Some(programme) => {
            entry.element(&quoted_title(&full_title(work)));
            entry.element(&italic_title(programme.as_str()));
        }
        None => entry.element(&italic_title(&full_title(work))),
    }
    entry.optional(credit("By", &people(work, Role::Author)));
    credits(
        &mut entry,
        work,
        &[Role::Narrator, Role::Director, Role::Performer],
    );
    entry.optional(publisher_name(work));
    let station = work.location.as_ref().map(ToString::to_string);
    let city = work.publication_city.as_ref().map(ToString::to_string);
    let place: Vec<String> = [station, city].into_iter().flatten().collect();
    if !place.is_empty() {
        entry.text(&place.join(", "));
    }
    entry.optional(work.publication_date.map(dates::partial));
    close(&mut entry, work);
    entry.out
}

/// A plain shape for the kinds of work that have no rules of their
/// own here yet: whoever made it, its title, the larger work it was
/// part of, its other credits, who issued it and when, its medium.
fn generic(work: &WorkDetails, repeated: bool) -> Citation {
    let mut entry = Entry::new();
    lead(&mut entry, work, repeated);
    match &work.container_title {
        Some(whole) => {
            entry.element(&quoted_title(&full_title(work)));
            entry.element(&italic_title(whole.as_str()));
        }
        None => entry.element(&italic_title(&full_title(work))),
    }
    credits(
        &mut entry,
        work,
        &[
            Role::Editor,
            Role::Translator,
            Role::Narrator,
            Role::Director,
            Role::Performer,
        ],
    );
    let who = publisher_name(work);
    let when = work.publication_date.map(dates::partial);
    let issued: Vec<String> = [who, when].into_iter().flatten().collect();
    if !issued.is_empty() {
        entry.text(&issued.join(", "));
    } else if work
        .medium
        .as_ref()
        .is_some_and(|medium| ["MS", "TS"].contains(&medium.as_str()))
    {
        // A manuscript or a typescript gives its date, and says so
        // when it has none (5.7.12).
        entry.text("N.d.");
    }
    close(&mut entry, work);
    entry.out
}

/// The entry for one work. `repeated` says it stands in a list
/// directly below another entry by exactly the same people.
pub(super) fn cite(work: &WorkDetails, repeated: bool) -> Citation {
    match work.work_type {
        WorkType::Book => book(work, repeated),
        WorkType::Essay | WorkType::Story | WorkType::Poem => in_collection(work, repeated),
        WorkType::Article => article(work, repeated),
        WorkType::Web => web(work, repeated),
        WorkType::Film => film(work),
        WorkType::Performance => performance(work),
        WorkType::Television => broadcast(work),
        WorkType::Recording | WorkType::Other => generic(work, repeated),
    }
}

#[cfg(test)]
mod tests {
    use super::{title_parts, unmarked};

    #[test]
    fn asterisks_mark_a_title_only_around_whole_words() {
        for (title, parts) in [
            ("Low Tide", vec![("Low Tide", false)]),
            ("*Low Tide*", vec![("Low Tide", true)]),
            (
                "On *Low Tide*, Again",
                vec![("On ", false), ("Low Tide", true), (", Again", false)],
            ),
            (
                "*Low Tide* and *High Water*",
                vec![("Low Tide", true), (" and ", false), ("High Water", true)],
            ),
            (
                "Reyes's *Low Tide*?",
                vec![("Reyes's ", false), ("Low Tide", true), ("?", false)],
            ),
            // Asterisks inside a word, alone, doubled, or unpaired.
            ("S*T*A*R Charts", vec![("S*T*A*R Charts", false)]),
            ("Charts * and Tables", vec![("Charts * and Tables", false)]),
            ("Charts ** Tables", vec![("Charts ** Tables", false)]),
            ("On *Low Tide", vec![("On *Low Tide", false)]),
            ("Low Tide* Again", vec![("Low Tide* Again", false)]),
            ("*", vec![("*", false)]),
            ("", vec![]),
        ] {
            assert_eq!(title_parts(title), parts, "{title}");
        }
        assert_eq!(unmarked("On *Low Tide*, Again"), "On Low Tide, Again");
    }
}
