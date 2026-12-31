//! A list of works cited: its order, and the three hyphens that stand
//! for an author repeated from the entry above.
//!
//! These are properties of a list, not of any one citation, so they
//! are applied here, after each work's own entry is settled.

use std::cmp::Ordering;

use super::spans::Citation;
use super::{Style, mla7};
use crate::model::{PersonName, WorkDetails};

/// A letter without its accent, in lower case, for putting names in
/// order: "Ōe" files under O, "Čapek" under C. Covers the Latin
/// letters of European languages; anything else is kept as it is.
fn fold(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'þ' => "th",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    })
}

/// Text reduced to what alphabetical order goes by (5.3.3): letters
/// and digits only, in lower case, so that spaces, hyphens, and
/// apostrophes do not count.
pub fn letters(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        match fold(c) {
            Some(plain) => out.push_str(plain),
            None if c.is_alphanumeric() => out.push(c),
            None => {}
        }
    }
    out
}

/// A title as it is filed: without a leading "A", "An", or "The".
pub fn title_key(work: &WorkDetails) -> String {
    let title = work.title.as_str();
    let lower = title.to_lowercase();
    let rest = ["a ", "an ", "the "]
        .iter()
        .find(|article| lower.starts_with(**article))
        .map_or(title, |article| &title[article.len()..]);
    let mut key = letters(rest);
    if let Some(subtitle) = &work.subtitle {
        key.push(' ');
        key.push_str(&letters(subtitle.as_str()));
    }
    key
}

/// A name as it is filed: the family name, then the rest.
fn name_key(name: &PersonName) -> (String, String) {
    match name {
        PersonName::Personal {
            family,
            given,
            suffix,
        } => {
            let rest: Vec<&str> = [given, suffix]
                .into_iter()
                .flatten()
                .map(|part| part.as_str())
                .collect();
            (letters(family.as_str()), letters(&rest.join(" ")))
        }
        PersonName::Literal(name) => (letters(name.as_str()), String::new()),
    }
}

/// What an entry is filed by: the first person it opens with, then
/// anyone it shares the opening with, then its title. An entry that
/// opens with its title is filed by the title among the names.
///
/// One person's own works therefore come before those written with
/// others, and each group is in order of title.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct FiledBy {
    first: (String, String),
    others: Vec<(String, String)>,
    title: String,
}

fn filed_by(work: &WorkDetails) -> FiledBy {
    let title = title_key(work);
    // A citation typed by hand is filed by its own first words: it
    // opens with whatever the owner chose to open it with.
    if let Some(typed) = &work.citation_override {
        // Up to its first full stop it gives a name, family name
        // first, or a title; after that, the rest.
        let typed = typed.as_str();
        let (opening, rest) = typed.split_once(". ").unwrap_or((typed, ""));
        let (family, given) = opening.split_once(", ").unwrap_or((opening, ""));
        return FiledBy {
            first: (letters(family), letters(given)),
            others: Vec::new(),
            title: letters(rest),
        };
    }
    match mla7::filed_under(work)
        .as_ref()
        .map(|f| f.people.as_slice())
    {
        Some([first, others @ ..]) => FiledBy {
            first: name_key(first),
            others: others.iter().map(|name| name_key(name)).collect(),
            title,
        },
        _ => FiledBy {
            first: (title.clone(), String::new()),
            others: Vec::new(),
            title,
        },
    }
}

/// The order two works take in an alphabetical list.
pub fn alphabetical(a: &WorkDetails, b: &WorkDetails) -> Ordering {
    filed_by(a).cmp(&filed_by(b))
}

/// The entries of a list of works cited: `works` in alphabetical
/// order, each with its citation.
///
/// With `hyphens`, an entry by exactly the same people as the one
/// above it gives three hyphens in place of their names. A citation
/// the owner typed by hand is left exactly as typed.
pub fn works_cited<'a>(
    works: &[&'a WorkDetails],
    style: Style,
    hyphens: bool,
) -> Vec<(&'a WorkDetails, Citation)> {
    let mut sorted: Vec<&WorkDetails> = works.to_vec();
    sorted.sort_by(|a, b| alphabetical(a, b));
    let mut entries = Vec::with_capacity(sorted.len());
    let mut above: Option<&WorkDetails> = None;
    for work in sorted {
        let filed = mla7::filed_under(work);
        let repeated = hyphens
            && filed.is_some()
            && above.is_some_and(|previous| {
                mla7::filed_under(previous).map(|f| f.people)
                    == filed.as_ref().map(|f| f.people.clone())
            });
        let citation = match (&work.citation_override, style) {
            (Some(_), _) => super::cite(work, style),
            (None, Style::Mla7) => mla7::cite(work, repeated),
        };
        entries.push((work, citation));
        above = Some(work);
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mla::cases::Make;
    use crate::{Role, WorkType};

    fn listed(works: &[WorkDetails], hyphens: bool) -> Vec<String> {
        let refs: Vec<&WorkDetails> = works.iter().collect();
        works_cited(&refs, Style::Mla7, hyphens)
            .into_iter()
            .map(|(_, citation)| citation.marked())
            .collect()
    }

    fn titles(works: &[WorkDetails]) -> Vec<String> {
        let refs: Vec<&WorkDetails> = works.iter().collect();
        works_cited(&refs, Style::Mla7, false)
            .into_iter()
            .map(|(work, _)| work.title.to_string())
            .collect()
    }

    #[test]
    fn order_goes_by_letters_alone() {
        assert_eq!(letters("De Sica, Vittorio"), "desicavittorio");
        assert_eq!(letters("O'Brien"), "obrien");
        assert_eq!(letters("Saint-Exupéry"), "saintexupery");
        assert_eq!(letters("Ōe"), "oe");
        assert_eq!(letters("Čapek, Karel"), "capekkarel");
        assert_eq!(letters("Æsop & Søn"), "aesopson");
        assert_eq!(letters("1984"), "1984");
        // Another script is kept, and sorts after the Latin letters.
        assert_eq!(letters("Толстой"), "толстой");
    }

    #[test]
    fn a_list_is_in_order_of_author_then_title() {
        let works = [
            Make::book("Zebra Crossing").author("Okafor, Ada").done(),
            Make::book("The Apple Year").author("Reyes, Ben").done(),
            Make::book("An Early Frost").author("Okafor, Ada").done(),
            Make::book("Low Tide").author("Abbot, Di").done(),
            Make::book("A Dry Season").author("Okafor, Ada").done(),
        ];
        assert_eq!(
            titles(&works),
            [
                "Low Tide",
                "A Dry Season",
                "An Early Frost",
                "Zebra Crossing",
                "The Apple Year"
            ]
        );
    }

    #[test]
    fn names_are_compared_family_name_first_and_letter_by_letter() {
        let by = |name: &str| Make::book(name).author(name).done();
        let works = [
            by("MacDonald, Ann"),
            by("De Sica, Vittorio"),
            by("Descartes, Rene"),
            by("McDonald, Ann"),
            by("Okafor, Ben"),
            by("Okafor, Ada"),
            by("Ōe, Ken"),
            by("St. Clair, Jo"),
            by("Saint Clair, Jo"),
        ];
        // The family name is compared whole before the given name, so
        // "Descartes" comes before "De Sica" only if its letters do.
        assert_eq!(
            titles(&works),
            [
                "Descartes, Rene",
                "De Sica, Vittorio",
                "MacDonald, Ann",
                "McDonald, Ann",
                "Ōe, Ken",
                "Okafor, Ada",
                "Okafor, Ben",
                "Saint Clair, Jo",
                "St. Clair, Jo",
            ]
        );
    }

    #[test]
    fn a_work_with_no_author_is_filed_by_its_title() {
        let works = [
            Make::book("Reading the Coast").author("Okafor, Ada").done(),
            Make::book("The Pilot's Handbook").done(),
            Make::of(WorkType::Film, "Low Tide")
                .by(Role::Director, "Zimmer, Al")
                .done(),
            Make::book("Annual Report")
                .author("Harbor Historical Society")
                .done(),
        ];
        assert_eq!(
            titles(&works),
            [
                "Annual Report",
                "Low Tide",
                "Reading the Coast",
                "The Pilot's Handbook"
            ]
        );
    }

    #[test]
    fn one_persons_own_works_come_before_those_written_with_others() {
        let works = [
            Make::book("Alpha")
                .author("Okafor, Ada")
                .author("Reyes, Ben")
                .done(),
            Make::book("Zulu").author("Okafor, Ada").done(),
            Make::book("Beta")
                .author("Okafor, Ada")
                .author("Lund, Cy")
                .done(),
            Make::book("Mike").author("Okafor, Ada").done(),
        ];
        assert_eq!(titles(&works), ["Mike", "Zulu", "Beta", "Alpha"]);
    }

    #[test]
    fn a_repeated_author_becomes_three_hyphens() {
        let works = [
            Make::book("Zebra Crossing").author("Okafor, Ada").done(),
            Make::book("A Dry Season")
                .author("Okafor, Ada")
                .by(Role::Translator, "Hale, Tom")
                .done(),
            Make::book("Low Tide").author("Reyes, Ben").done(),
        ];
        assert_eq!(
            listed(&works, true),
            [
                "Okafor, Ada. *A Dry Season*. Trans. Tom Hale. Boston: Harbor, 2019. Print.",
                "---. *Zebra Crossing*. Boston: Harbor, 2019. Print.",
                "Reyes, Ben. *Low Tide*. Boston: Harbor, 2019. Print.",
            ]
        );
        // Without the option every name is printed.
        assert!(listed(&works, false).iter().all(|c| !c.starts_with("---")));
    }

    #[test]
    fn hyphens_stand_only_for_exactly_the_same_people() {
        let works = [
            Make::book("Alpha").author("Okafor, Ada").done(),
            Make::book("Bravo")
                .author("Okafor, Ada")
                .author("Reyes, Ben")
                .done(),
            Make::book("Charlie")
                .author("Okafor, Ada")
                .author("Reyes, Ben")
                .done(),
            Make::book("Delta")
                .author("Okafor, Ada")
                .author("Lund, Cy")
                .done(),
            Make::book("Echo").author("Okafor, Ada N.").done(),
        ];
        let starts: Vec<String> = listed(&works, true)
            .iter()
            .map(|c| c.split(". *").next().unwrap().to_owned())
            .collect();
        assert_eq!(
            starts,
            [
                "Okafor, Ada",
                "Okafor, Ada, and Cy Lund",
                "Okafor, Ada, and Ben Reyes",
                "---",
                "Okafor, Ada N",
            ]
        );
    }

    #[test]
    fn hyphens_keep_the_mark_of_an_editor() {
        let works = [
            Make::book("Alpha").author("Lund, Cy").done(),
            Make::book("Bravo").by(Role::Editor, "Lund, Cy").done(),
            Make::of(WorkType::Essay, "Charlie")
                .author("Lund, Cy")
                .within("Voices")
                .city("Boston")
                .short("Harbor")
                .date("2019")
                .at("1-2")
                .done(),
        ];
        assert_eq!(
            listed(&works, true),
            [
                "Lund, Cy. *Alpha*. Boston: Harbor, 2019. Print.",
                "---, ed. *Bravo*. Boston: Harbor, 2019. Print.",
                "---. \"Charlie.\" *Voices*. Boston: Harbor, 2019. 1-2. Print.",
            ]
        );
    }

    #[test]
    fn hyphens_never_stand_for_a_title_or_cross_a_work_with_no_author() {
        let works = [
            Make::book("Alpha").author("Lund, Cy").done(),
            Make::of(WorkType::Film, "Lune")
                .by(Role::Director, "Reyes, Ben")
                .short("Harbor")
                .date("2010")
                .done(),
            Make::of(WorkType::Film, "Lune")
                .by(Role::Director, "Reyes, Ben")
                .short("Harbor")
                .date("2011")
                .done(),
            Make::book("Zulu").author("Lund, Cy").done(),
        ];
        let listed = listed(&works, true);
        assert_eq!(listed.iter().filter(|c| c.starts_with("---")).count(), 1);
        assert!(listed[1].starts_with("---. *Zulu*"), "{listed:?}");
    }

    #[test]
    fn a_hand_typed_citation_is_filed_by_its_own_first_words() {
        let works = [
            Make::book("Zulu").author("Reyes, Ben").done(),
            // Its fields would file it under "Okafor" and "Alpha".
            Make::book("Alpha")
                .author("Okafor, Ada")
                .typed("Varga, Ilse. *Mike*. Typed.")
                .done(),
            Make::book("Kilo")
                .typed("Abbot, Di (w), Cy Lund (a). *Kilo*. Typed.")
                .done(),
            Make::book("Tango").author("Lund, Cy").done(),
        ];
        assert_eq!(titles(&works), ["Kilo", "Tango", "Zulu", "Alpha"]);
    }

    #[test]
    fn a_hand_typed_citation_is_left_as_typed() {
        let works = [
            Make::book("Alpha").author("Lund, Cy").done(),
            Make::book("Bravo")
                .author("Lund, Cy")
                .typed("Lund, Cy. *Bravo*. Typed by hand.")
                .done(),
            Make::book("Charlie").author("Lund, Cy").done(),
        ];
        assert_eq!(
            listed(&works, true),
            [
                "Lund, Cy. *Alpha*. Boston: Harbor, 2019. Print.",
                "Lund, Cy. *Bravo*. Typed by hand.",
                "---. *Charlie*. Boston: Harbor, 2019. Print.",
            ]
        );
    }
}
