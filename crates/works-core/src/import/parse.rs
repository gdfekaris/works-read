//! Reading one citation of the old document into fields.
//!
//! The reading is strict. An entry is cut into its elements, and each
//! element must be recognised for exactly what it is: a year, a
//! credit, a place and publisher, a medium. If every character of the
//! entry is accounted for that way, the entry is read. If anything is
//! left over, or could be two things, nothing is assumed: the entry is
//! handed back unread, to be kept word for word and put right by the
//! owner.
//!
//! The document follows the MLA Handbook with habits of its own, and
//! those are read too: marks after the makers of a comic ("(w)" for
//! the writer, "(a)" for the artist), a span of years for something
//! first published in parts, a note in brackets, and audiobooks cited
//! as "Narrated by …, publisher, year".

use std::collections::BTreeMap;

use super::odt::Paragraph;
use crate::model::{Contributor, PersonName, WorkDetails};
use crate::{FirstPublished, Format, Line, PartialDate, Prose, Role, WorkType, Year};

/// Why an entry was not read. Says what kind of thing stood in the
/// way, never what the entry says.
pub type Unread = &'static str;

/// One stretch of an entry: upright text, or an italic title.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Text(String),
    Italic(String),
}

/// An entry as stretches of upright and italic text, tidied the way a
/// reader's eye tidies it: runs of spaces are one space; italics that
/// run on over a space or a closing full stop or comma are drawn back
/// to the words; italic stretches with only a space between are one.
fn pieces(paragraph: &Paragraph) -> Vec<Piece> {
    let chars: Vec<char> = paragraph.text.as_str().chars().collect();
    let mut raw: Vec<(String, bool)> = Vec::new();
    let mut at = 0usize;
    for (start, end) in &paragraph.italic_runs {
        let (start, end) = (*start as usize, *end as usize);
        if start > at {
            raw.push((chars[at..start].iter().collect(), false));
        }
        raw.push((chars[start..end.min(chars.len())].iter().collect(), true));
        at = end;
    }
    if at < chars.len() {
        raw.push((chars[at..].iter().collect(), false));
    }

    // Everything that is not a word of the title leaves the italics.
    let mut flat: Vec<(String, bool)> = Vec::new();
    let push = |text: &str, italic: bool, flat: &mut Vec<(String, bool)>| {
        if text.is_empty() {
            return;
        }
        match flat.last_mut() {
            Some((last, was)) if *was == italic => last.push_str(text),
            _ => flat.push((text.to_owned(), italic)),
        }
    };
    for (text, italic) in raw {
        let text = text.replace(['\t', '\n', '\u{a0}'], " ");
        if !italic {
            push(&text, false, &mut flat);
            continue;
        }
        let lead = text.len() - text.trim_start().len();
        let body = text.trim();
        let core = body.trim_end_matches(['.', ',']).trim_end();
        push(&text[..lead], false, &mut flat);
        push(core, true, &mut flat);
        push(&text[lead + core.len()..], false, &mut flat);
    }
    // Italic, space, italic is one title set in two goes.
    let mut joined: Vec<(String, bool)> = Vec::new();
    for (text, italic) in flat {
        let n = joined.len();
        if italic && n >= 2 && joined[n - 2].1 && joined[n - 1].0.chars().all(|c| c == ' ') {
            let space = joined.pop().map(|(space, _)| space).unwrap_or_default();
            if let Some((title, _)) = joined.last_mut() {
                title.push_str(if space.is_empty() { "" } else { " " });
                title.push_str(&text);
            }
        } else {
            joined.push((text, italic));
        }
    }
    joined
        .into_iter()
        .map(|(text, italic)| {
            let mut single = String::new();
            for word in text.split(' ') {
                if !word.is_empty() || single.is_empty() || !single.ends_with(' ') {
                    if !single.is_empty() && !single.ends_with(' ') {
                        single.push(' ');
                    }
                    single.push_str(word);
                }
            }
            // Keep a space the stretch began or ended with.
            let mut text_out = String::new();
            if text.starts_with(' ') && !single.starts_with(' ') {
                text_out.push(' ');
            }
            text_out.push_str(single.trim());
            if text.ends_with(' ') && text.trim() != "" {
                text_out.push(' ');
            }
            if italic {
                Piece::Italic(text_out.trim().to_owned())
            } else {
                Piece::Text(text_out)
            }
        })
        .filter(|piece| !matches!(piece, Piece::Text(t) if t.is_empty()))
        .collect()
}

/// The entry with its italics between asterisks: the form it takes as
/// a citation kept exactly as the owner wrote it.
pub fn marked(paragraph: &Paragraph) -> String {
    let mut out = String::new();
    for piece in pieces(paragraph) {
        match piece {
            Piece::Text(text) => out.push_str(&text),
            Piece::Italic(text) => {
                out.push('*');
                out.push_str(&text);
                out.push('*');
            }
        }
    }
    out.trim().to_owned()
}

/// What the entry opens with, before its title: the names as written,
/// without the full stop that closes them. Nothing if it opens with
/// its title.
pub fn opening(paragraph: &Paragraph) -> Option<String> {
    let pieces = pieces(paragraph);
    // The names end where the title begins. An entry with no italics
    // and no quotation marks does not show where that is.
    let titled = pieces.iter().any(|piece| match piece {
        Piece::Italic(_) => true,
        Piece::Text(text) => text.contains('“'),
    });
    match pieces.first() {
        Some(Piece::Text(text)) if titled => {
            let names = text.split(" “").next().unwrap_or(text).trim();
            Some(names.strip_suffix('.').unwrap_or(names).trim().to_owned())
        }
        _ => None,
    }
}

/// The people an entry opens with, each with what they did.
pub type Opening = Vec<(PersonName, Vec<Role>)>;

/// What reading an entry gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    pub work: WorkDetails,
    /// The people it opens with, for the entry below it if that one
    /// opens with three hyphens.
    pub opening: Opening,
}

/// Names seen written family name first, by how they read in the
/// usual order, so that "Tom Hale" after "Trans." is known to be the
/// Hale, Tom who wrote another entry.
pub type Known = BTreeMap<String, PersonName>;

fn line(text: &str) -> Result<Line, Unread> {
    Line::new(text).map_err(|_| "a part of it is too long or holds an odd character")
}

fn is_year(text: &str) -> bool {
    text.len() == 4 && text.bytes().all(|b| b.is_ascii_digit())
}

fn year(text: &str) -> Option<Year> {
    is_year(text)
        .then(|| text.parse().ok().and_then(|n| Year::new(n).ok()))
        .flatten()
}

/// Refuses text that cannot be a name: a year, a bracket, a colon.
/// These are what is left when a comma or a full stop is missing
/// between two names, or between a name and what follows it.
fn plainly_a_name(text: &str) -> Result<(), Unread> {
    if text.is_empty()
        || text
            .chars()
            .any(|c| c.is_ascii_digit() || "()[]:;“”\"".contains(c))
    {
        Err("something among the names that is not a name")
    } else {
        Ok(())
    }
}

/// A name written in the usual order, given names then family name.
/// Which word starts the family name cannot be told from the name
/// alone ("Ursula K. Le Guin"), so a name already seen written family
/// name first is taken from there, and otherwise the last word is the
/// family name.
fn natural(text: &str, known: &Known) -> Result<PersonName, Unread> {
    let text = text.trim();
    plainly_a_name(text)?;
    if let Some(name) = known.get(text) {
        return Ok(name.clone());
    }
    match text.rsplit_once(' ') {
        Some((given, family)) => Ok(PersonName::Personal {
            family: line(family)?,
            given: Some(line(given)?),
            suffix: None,
        }),
        None => Ok(PersonName::Literal(line(text)?)),
    }
}

/// How a name written family name first reads in the usual order.
fn in_usual_order(name: &PersonName) -> Option<String> {
    match name {
        PersonName::Personal {
            family,
            given: Some(given),
            suffix: None,
        } => Some(format!("{given} {family}")),
        _ => None,
    }
}

/// The marks after a comic maker's name: "w", "a", "w & a".
fn roles(marks: &str) -> Result<Vec<Role>, Unread> {
    let mut found = Vec::new();
    for mark in marks.split('&').map(str::trim) {
        found.push(match mark {
            "w" => Role::Writer,
            "a" => Role::Artist,
            "p" => Role::Penciller,
            "i" => Role::Inker,
            "c" => Role::Colorist,
            "l" => Role::Letterer,
            _ => return Err("a mark after a name is not one of w, a, p, i, c, l"),
        });
    }
    Ok(found)
}

/// A name and the marks in brackets after it, if any.
fn with_marks(text: &str) -> Result<(&str, Option<Vec<Role>>), Unread> {
    let text = text.trim();
    match text.strip_suffix(')').and_then(|t| t.rsplit_once('(')) {
        Some((name, marks)) => Ok((name.trim(), Some(roles(marks)?))),
        None if text.contains(['(', ')']) => Err("brackets among the names"),
        None => Ok((text, None)),
    }
}

/// The names with the full stop of a closing initial put back. The
/// stop that ends "Okafor, Ada N." both closes the initial and ends
/// the names, and was taken off as the latter.
fn with_final_stop(names: &str) -> String {
    let last = names.rsplit(' ').next().unwrap_or(names);
    let initial = last.len() == 1 && last.chars().all(char::is_uppercase);
    if initial || ["Jr", "Sr"].contains(&last) {
        format!("{names}.")
    } else {
        names.to_owned()
    }
}

const SUFFIXES: &[&str] = &["Jr.", "Sr.", "Jr", "Sr", "II", "III", "IV"];

/// The names an entry opens with.
///
/// `above` is the opening of the entry above, which three hyphens
/// stand for.
fn read_opening(text: &str, above: Option<&Opening>, known: &Known) -> Result<Opening, Unread> {
    let text = with_final_stop(text);
    let mut parts: Vec<&str> = text.split(", ").collect();
    // A closing "ed." or "eds." makes editors of them all.
    let mut all = None;
    if let Some(last) = parts.last()
        && ["ed.", "eds.", "ed", "eds"].contains(last)
    {
        all = Some(Role::Editor);
        parts.pop();
    }
    let mut people: Vec<(PersonName, Option<Vec<Role>>)> = Vec::new();
    let mut rest = parts.as_slice();
    let (first, others) = rest.split_first().ok_or("no names before the title")?;
    if let Some(after) = first.strip_prefix("---") {
        // Three hyphens stand for whoever opened the entry above. With
        // marks or more names after them, they stand for the first of
        // those people only.
        let above = above.ok_or("three hyphens with no entry above to stand for")?;
        let (_, marks) = with_marks(&format!("x{after}"))?;
        if marks.is_none() && others.is_empty() {
            if !after.is_empty() {
                return Err("something odd after the three hyphens");
            }
            for (name, held) in above {
                // As editors, if the entry says so; otherwise as
                // whatever they were above.
                people.push((name.clone(), all.is_none().then(|| held.clone())));
            }
        } else {
            let (name, held) = above.first().ok_or("three hyphens with nobody above")?;
            people.push((name.clone(), Some(marks.unwrap_or_else(|| held.clone()))));
        }
        rest = others;
    } else if others.is_empty() {
        // One name with no comma: a single name or an organisation.
        let (name, marks) = with_marks(first)?;
        // A single name may hold a digit ("qntm2"), but not a bracket.
        if name.contains(['(', ')']) {
            return Err("something among the names that is not a name");
        }
        people.push((PersonName::Literal(line(name)?), marks));
        rest = others;
    } else if first.contains('(') {
        // No family name set first: every name is in the usual order.
    } else {
        let (given, marks) = with_marks(others[0])?;
        let mut rest_after = &others[1..];
        let suffix = match rest_after.first() {
            Some(next) if SUFFIXES.contains(next) => {
                rest_after = &rest_after[1..];
                Some(line(next)?)
            }
            _ => None,
        };
        plainly_a_name(first)?;
        plainly_a_name(given)?;
        let name = PersonName::Personal {
            family: line(first)?,
            given: Some(line(given)?),
            suffix,
        };
        people.push((name, marks));
        rest = rest_after;
    }
    for part in rest {
        let part = part.strip_prefix("and ").unwrap_or(part);
        if part.trim() == "et al." || part.trim() == "et al" {
            return Err("\"et al.\" stands for people the entry does not name");
        }
        // "A and B" or "A & B" within one stretch.
        for one in part.split(" & ").flat_map(|p| p.split(" and ")) {
            let (name, marks) = with_marks(one)?;
            people.push((natural(name, known)?, marks));
        }
    }

    let marked = people.iter().filter(|(_, marks)| marks.is_some()).count();
    if marked != 0 && marked != people.len() {
        return Err("some of the names have marks and some have none");
    }
    if marked != 0 && all.is_some() {
        return Err("marks on the names and an editor's mark as well");
    }
    let plain = all.unwrap_or(Role::Author);
    Ok(people
        .into_iter()
        .map(|(name, marks)| (name, marks.unwrap_or_else(|| vec![plain])))
        .collect())
}

fn add_opening(work: &mut WorkDetails, opening: &Opening) {
    for (name, held) in opening {
        for role in held {
            work.contributors.push(Contributor {
                name: name.clone(),
                role: *role,
            });
        }
    }
}

/// A title and its subtitle, which follows the first colon.
fn title(work: &mut WorkDetails, text: &str) -> Result<(), Unread> {
    match text.split_once(": ") {
        Some((main, sub)) if !main.ends_with(['?', '!']) => {
            work.title = line(main)?;
            work.subtitle = Some(line(sub)?);
        }
        _ => work.title = line(text)?,
    }
    Ok(())
}

/// The names after "Trans." or "Ed.".
fn credited(text: &str, known: &Known) -> Result<Vec<PersonName>, Unread> {
    let mut names = Vec::new();
    for part in text.split(", ") {
        let part = part.strip_prefix("and ").unwrap_or(part);
        if part.contains("et al") {
            return Err("\"et al.\" stands for people the entry does not name");
        }
        for one in part.split(" & ").flat_map(|p| p.split(" and ")) {
            if one.contains(['(', ')', ':']) || one.trim().is_empty() {
                return Err("a credit that is not plainly names");
            }
            names.push(natural(one, known)?);
        }
    }
    Ok(names)
}

/// The labels that open a credit, and the role each gives.
const CREDITS: &[(&str, Role)] = &[
    ("Trans", Role::Translator),
    ("Ed", Role::Editor),
    ("Eds", Role::Editor),
    ("Illus", Role::Illustrator),
    ("Dir", Role::Director),
    ("Perf", Role::Performer),
    ("Narr", Role::Narrator),
];

/// The media the document names: the form each means for a book, the
/// medium to record when it is not the usual one, and the kind of work
/// it makes the entry when only one kind has that medium.
const MEDIA: &[(&str, Format, Option<&str>, Option<WorkType>)] = &[
    ("Print", Format::Print, None, None),
    ("Audiobook", Format::Audiobook, None, None),
    ("Film", Format::Print, None, Some(WorkType::Film)),
    ("DVD", Format::Print, Some("DVD"), Some(WorkType::Film)),
    // A typescript.
    ("TS", Format::Print, Some("TS"), None),
];

/// Whether an element is a page or a span of pages: "12", "245-326",
/// "xi-xx".
fn is_pages(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 14
        && text
            .chars()
            .any(|c| c.is_ascii_digit() || "ivxlc".contains(c))
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || c == '-' || c == '–' || "ivxlc".contains(c))
}

/// "Boston: Harbor, 2019": place, publisher, year.
fn imprint(work: &mut WorkDetails, text: &str) -> Result<(), Unread> {
    let (city, rest) = text.split_once(": ").ok_or("no place and publisher")?;
    let (publisher, when) = rest
        .rsplit_once(", ")
        .ok_or("a publisher with no year after it")?;
    // A comma in a place is followed by a short region ("Washington,
    // DC"); anything longer is two things run together.
    let region_too_long = city
        .rsplit_once(", ")
        .is_some_and(|(_, region)| region.chars().count() > 4);
    if city.chars().any(|c| c.is_ascii_digit()) || city.contains(['(', ')']) || region_too_long {
        return Err("a place of publication that is not plainly a place");
    }
    if city != "N.p." {
        work.publication_city = Some(line(city)?);
    }
    if publisher != "n.p." {
        work.publisher = Some(line(publisher)?);
    }
    if when != "n.d." && when != "n.d" {
        let year = year(when).ok_or("a year of publication that is not a year")?;
        work.publication_date = Some(PartialDate::in_year(year));
    }
    Ok(())
}

/// "Harbor Audio, 2019": who issued it and when, with no place.
fn issuer(work: &mut WorkDetails, text: &str) -> Result<(), Unread> {
    match text.rsplit_once(", ") {
        Some((publisher, when)) => {
            let year = year(when).ok_or("a year of publication that is not a year")?;
            if publisher.contains(": ") {
                return Err("a publisher that reads like a place and publisher");
            }
            work.publisher = Some(line(publisher)?);
            work.publication_date = Some(PartialDate::in_year(year));
        }
        None => {
            let year = year(text).ok_or("neither a publisher and year nor a year")?;
            work.publication_date = Some(PartialDate::in_year(year));
        }
    }
    Ok(())
}

/// Takes a note in brackets out of an entry: "(Collects issues 1-6 of
/// the comic …)". A note opens with a bracket after a space, runs to
/// the bracket that closes it, brackets within it and all, and is of
/// some length. Brackets set against a word ("Harbortext(e)") and the
/// short marks after a name ("(w)") are not notes and stay.
///
/// Gives back the entry without the note, and the note.
fn lift_note(entry: &str) -> Result<(String, Option<String>), Unread> {
    let mut search = 0;
    while let Some(found) = entry[search..].find(" (") {
        let open = search + found + 1;
        let mut depth = 0usize;
        let mut close = None;
        for (at, c) in entry[open..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        close = Some(open + at);
                        break;
                    }
                }
                _ => {}
            }
        }
        let close = close.ok_or("a bracket that is never closed")?;
        let note = &entry[open + 1..close];
        // Brackets within a title are part of the title.
        let in_title = entry[..open].matches('*').count() % 2 == 1;
        if in_title || note.chars().count() < 12 {
            // A mark after a name, a year, or part of a title: not a
            // note. Look further.
            search = close;
            continue;
        }
        let after = &entry[close + 1..];
        if lift_note(after)?.1.is_some() {
            return Err("more than one note in brackets");
        }
        // The note may have stood before the full stop of the element
        // it follows, or have brought a stop of its own.
        let before = entry[..open].trim_end();
        let after = after.trim_start();
        let joined = match (before.ends_with('.'), after.strip_prefix('.')) {
            (true, Some(rest)) => format!("{before}{rest}"),
            (false, None) if !after.is_empty() => format!("{before}. {after}"),
            (_, Some(_)) => format!("{before}{after}"),
            _ => format!("{before} {after}"),
        };
        return Ok((joined.trim().to_owned(), Some(note.trim().to_owned())));
    }
    Ok((entry.to_owned(), None))
}

/// An entry marked with asterisks, cut back into its stretches.
fn from_marked(entry: &str) -> Vec<Piece> {
    entry
        .split('*')
        .enumerate()
        .filter(|(_, text)| !text.is_empty())
        .map(|(n, text)| {
            if n % 2 == 1 {
                Piece::Italic(text.to_owned())
            } else {
                Piece::Text(text.to_owned())
            }
        })
        .collect()
}

/// The elements of an entry after its title, each recognised for what
/// it is and written to the work. Every element must be recognised.
fn elements(work: &mut WorkDetails, text: &str, known: &Known) -> Result<(), Unread> {
    // "N. pag." says there are no page numbers; written as one word
    // here so that its full stop does not cut it in two.
    let text = text.replace("N. pag", "Npag");
    let text = text.trim();
    let text = text.strip_prefix('.').unwrap_or(text).trim();
    let text = text.strip_suffix('.').unwrap_or(text);
    if text.is_empty() {
        return Ok(());
    }
    let parts: Vec<&str> = text.split(". ").map(str::trim).collect();

    // What kind of element a part opens, if it is plain on its face.
    let opens = |part: &str| -> bool {
        let bare = part.trim();
        CREDITS.iter().any(|(label, _)| *label == bare)
            || MEDIA.iter().any(|(word, _, _, _)| *word == bare)
            || FirstPublished::try_from(bare.to_owned()).is_ok()
            || bare.contains(": ")
            || bare.starts_with("Narrated by ")
            || bare.starts_with("Kindle ed")
            || bare.ends_with(" ed")
            || is_pages(bare)
    };

    let mut seen_medium = false;
    let mut placed = false;
    let mut no_place = false;
    let mut lone_publisher = true;
    let mut credits_begun = false;
    let mut at = 0;
    while at < parts.len() {
        let part = parts[at];
        at += 1;
        if part.is_empty() {
            continue;
        }

        if seen_medium {
            if no_place && !lone_publisher {
                return Err("a place and publisher run together with commas");
            }
            // Whatever follows the medium is the series, to the end.
            let mut series = part.to_owned();
            for more in &parts[at..] {
                series.push_str(". ");
                series.push_str(more);
            }
            work.series = Some(line(&series)?);
            return Ok(());
        }
        if let Some((_, format, medium, kind)) = MEDIA.iter().find(|(word, _, _, _)| *word == part)
        {
            work.format = *format;
            if let Some(medium) = medium {
                work.medium = Some(line(medium)?);
            }
            // A medium that only a film has makes the work a film.
            if let Some(kind) = kind {
                work.work_type = *kind;
            }
            seen_medium = true;
        } else if let Some((_, role)) = CREDITS.iter().find(|(label, _)| *label == part) {
            // The names run on, full stops of initials and all, until
            // the next element that is plainly something else.
            let mut names = String::new();
            // A full stop inside the names is the stop of an initial
            // ("T. R. Hale"), so only after a lone capital letter do
            // the names carry on into the next part.
            let after_initial = |names: &str| {
                names.rsplit(' ').next().is_some_and(|word| {
                    // "T", or run together as in "R.F.C".
                    word.chars().all(|c| c.is_uppercase() || c == '.')
                        && word.chars().last().is_some_and(char::is_uppercase)
                        && word.chars().filter(|c| c.is_uppercase()).count() <= 4
                })
            };
            while at < parts.len()
                && (names.is_empty() || (after_initial(&names) && !opens(parts[at])))
            {
                if !names.is_empty() {
                    names.push_str(". ");
                }
                names.push_str(parts[at]);
                at += 1;
            }
            for name in credited(&names, known)? {
                work.contributors.push(Contributor { name, role: *role });
            }
            credits_begun = true;
        } else if let Ok(first) = FirstPublished::try_from(part.to_owned()) {
            // A year after a credit is the year of the translation or
            // the edition, which the app has no field for.
            if placed || credits_begun || work.original_publication.is_some() {
                return Err("a year that is neither first publication nor this edition's");
            }
            work.original_publication = Some(first);
        } else if let Some(names) = part.strip_prefix("Narrated by ") {
            // "Narrated by A, Publisher, 2019", perhaps cut by the
            // full stop of an initial.
            let mut whole = names.to_owned();
            while !whole.rsplit_once(", ").is_some_and(|(_, y)| is_year(y)) && at < parts.len() {
                whole.push_str(". ");
                whole.push_str(parts[at]);
                at += 1;
            }
            let (narrator, rest) = whole
                .split_once(", ")
                .ok_or("a narrator with no publisher or year")?;
            // "Narrated by author": whoever the entry names as author.
            let narrators = if ["author", "the author"].contains(&narrator.to_lowercase().as_str())
            {
                let authors: Vec<PersonName> = work
                    .contributors
                    .iter()
                    .filter(|c| c.role == Role::Author)
                    .map(|c| c.name.clone())
                    .collect();
                if authors.is_empty() {
                    return Err("narrated by its author, but no author is named");
                }
                authors
            } else {
                credited(narrator, known)?
            };
            for name in narrators {
                work.contributors.push(Contributor {
                    name,
                    role: Role::Narrator,
                });
            }
            issuer(work, rest)?;
            placed = true;
        } else if let Some(rest) = part.strip_prefix("Kindle ed") {
            let mut whole = rest.to_owned();
            // The full stop of "ed." cut the element in two.
            if whole.is_empty() && at < parts.len() {
                whole = parts[at].to_owned();
                at += 1;
            }
            let rest = whole.trim_start_matches(['.', ',', ' ']);
            issuer(work, rest)?;
            work.format = Format::Ebook;
            work.medium = Some(line("Kindle file")?);
            if at < parts.len() {
                return Err("something after a Kindle edition's publisher and year");
            }
            return Ok(());
        } else if part.contains(": ") || part.ends_with(':') {
            // "City: Publisher, 2019", perhaps cut by a full stop in
            // the publisher's name.
            let mut whole = part.to_owned();
            while !whole
                .rsplit_once(", ")
                .is_some_and(|(_, y)| is_year(y) || y == "n.d")
                && at < parts.len()
                && !MEDIA.iter().any(|(word, _, _, _)| *word == parts[at])
            {
                whole.push_str(". ");
                whole.push_str(parts[at]);
                at += 1;
            }
            if placed {
                return Err("two places of publication");
            }
            imprint(work, &whole)?;
            placed = true;
        } else if !placed
            && !part.contains(": ")
            && part
                .rsplit_once(", ")
                .is_some_and(|(_, when)| is_year(when))
        {
            // "Publisher, 2019" with no place: the form of a recording
            // or a film, checked against the medium at the end.
            issuer(work, part)?;
            placed = true;
            no_place = true;
            // "Boston, Harbor, 2022" is a place and a publisher
            // with a comma for the colon, not a publisher's name.
            lone_publisher = !part
                .rsplit_once(", ")
                .is_some_and(|(who, _)| who.contains(", "));
        } else if part.ends_with(" ed") && part.chars().count() <= 30 {
            work.edition_statement = Some(line(&format!("{part}."))?);
        } else if part == "Npag" && placed {
            // No page numbers: nothing to record.
        } else if is_pages(part) && placed {
            work.location = Some(line(part)?);
        } else {
            return Err("an element that is none of the kinds the app reads");
        }
    }
    if !seen_medium {
        return Err("no medium at the end");
    }
    if no_place && !lone_publisher {
        return Err("a place and publisher run together with commas");
    }
    // A year and no publisher at all: the year it came out, not the
    // year of some earlier publication.
    if !placed
        && let Some(only) = &work.original_publication
        && let Some(year) = year(only.as_str())
    {
        work.publication_date = Some(PartialDate::in_year(year));
        work.original_publication = None;
    }
    Ok(())
}

/// Reads one entry. `section` is the label it stands under, if any;
/// `above` the opening of the entry above it.
pub fn read(
    paragraph: &Paragraph,
    section: Option<&str>,
    above: Option<&Opening>,
    known: &Known,
) -> Result<Read, Unread> {
    if paragraph.text.as_str().contains('*') {
        return Err("an asterisk, which the app uses to mark italics");
    }
    let (entry, note) = lift_note(&marked(paragraph))?;
    let pieces = from_marked(&entry);
    let films = section.is_some_and(|s| {
        let s = s.to_lowercase();
        s.contains("movie") || s.contains("film")
    });
    let mut work = WorkDetails::new(line("x")?);
    let mut opening = Opening::new();

    match pieces.as_slice() {
        // Title first: a film, or a book with no author.
        [Piece::Italic(name), Piece::Text(rest)] => {
            title(&mut work, name)?;
            if films {
                work.work_type = WorkType::Film;
            }
            elements(&mut work, rest, known)?;
            if films && work.format != Format::Print {
                return Err("a film in the form of a book");
            }
        }
        // Names, a title, and the rest: a book.
        [Piece::Text(names), Piece::Italic(name), rest @ ..] if !names.contains(['“', '"']) => {
            let names = names.trim();
            let names = names
                .strip_suffix('.')
                .ok_or("no full stop between the names and the title")?;
            opening = read_opening(names.trim(), above, known)?;
            add_opening(&mut work, &opening);
            title(&mut work, name)?;
            match rest {
                [] => return Err("nothing after the title"),
                [Piece::Text(rest)] => elements(&mut work, rest, known)?,
                // A work inside a larger one that is itself a book: its
                // own first year, then the larger work's title.
                [
                    Piece::Text(between),
                    Piece::Italic(whole),
                    Piece::Text(rest),
                ] => {
                    let between = between.trim().trim_matches('.').trim();
                    if !between.is_empty() {
                        let first = FirstPublished::try_from(between.to_owned())
                            .map_err(|_| "something other than a year between two titles")?;
                        work.original_publication = Some(first);
                    }
                    work.container_title = Some(line(whole)?);
                    elements(&mut work, rest, known)?;
                }
                _ => return Err("more italic stretches than a title and a larger work"),
            }
        }
        // Names, a title in quotation marks, the larger work in
        // italics, and the rest: an essay, a story, a poem.
        [Piece::Text(front), Piece::Italic(whole), Piece::Text(rest)] => {
            let (names, quoted) = front
                .split_once('“')
                .ok_or("straight quotation marks, which could open or close")?;
            let (inner, after) = quoted
                .rsplit_once('”')
                .ok_or("a quotation mark that is never closed")?;
            if inner.contains(['“', '”']) {
                return Err("quotation marks inside the title");
            }
            let names = names.trim();
            let names = names
                .strip_suffix('.')
                .ok_or("no full stop between the names and the title")?;
            opening = read_opening(names.trim(), above, known)?;
            add_opening(&mut work, &opening);
            let inner = inner.trim();
            title(&mut work, inner.strip_suffix('.').unwrap_or(inner))?;
            let after = after.trim().trim_matches('.').trim();
            if !after.is_empty() {
                let first = FirstPublished::try_from(after.to_owned())
                    .map_err(|_| "something other than a year between the two titles")?;
                work.original_publication = Some(first);
            }
            work.work_type = WorkType::Essay;
            // An essay, a story, and a poem are cited alike, so which
            // this is cannot be read from the entry.
            work.needs_review = true;
            work.container_title = Some(line(whole)?);
            elements(&mut work, rest, known)?;
        }
        [] => return Err("an empty entry"),
        [Piece::Text(_)] => return Err("no italic title"),
        _ => return Err("italics in places a citation does not have them"),
    }
    if let Some(note) = note {
        work.notes = Some(Prose::new(&note).map_err(|_| "a note that is too long or odd")?);
    }
    work.check()
        .map_err(|_| "the same person credited twice in one role")?;
    Ok(Read { work, opening })
}

/// The people an entry opens with, read on their own: for an entry
/// that could not be read whole but whose names the entry below it,
/// opening with three hyphens, still stands on.
pub fn opening_alone(
    paragraph: &Paragraph,
    above: Option<&Opening>,
    known: &Known,
) -> Option<Opening> {
    let names = opening(paragraph)?;
    read_opening(&names, above, known).ok()
}

/// The names the document writes family name first, by how each reads
/// in the usual order. Gathered before any entry is read, so that a
/// translator in one entry is known as the author of another.
pub fn known_names(paragraphs: &[&Paragraph]) -> Known {
    let mut known = Known::new();
    for paragraph in paragraphs {
        let Some(names) = opening(paragraph) else {
            continue;
        };
        let names = with_final_stop(&names);
        let mut parts = names.split(", ");
        let (Some(family), Some(given)) = (parts.next(), parts.next()) else {
            continue;
        };
        if family.starts_with("---") || family.contains('(') {
            continue;
        }
        let Ok((given, _)) = with_marks(given) else {
            continue;
        };
        if let (Ok(family), Ok(given)) = (Line::new(family), Line::new(given)) {
            let name = PersonName::Personal {
                family,
                given: Some(given),
                suffix: None,
            };
            if let Some(usual) = in_usual_order(&name) {
                known.entry(usual).or_insert(name);
            }
        }
    }
    known
}
