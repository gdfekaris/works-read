//! People's names as a citation prints them.

use crate::model::PersonName;

/// A name with the family name first, as the entry's first name is
/// given so that the list can be alphabetised: "Okafor, Ada" or
/// "King, Martin Luther, Jr." An organisation or a single name stands
/// as it is.
pub(super) fn inverted(name: &PersonName) -> String {
    match name {
        PersonName::Personal {
            family,
            given,
            suffix,
        } => {
            let mut text = family.to_string();
            for part in [given, suffix].into_iter().flatten() {
                text.push_str(", ");
                text.push_str(part.as_str());
            }
            text
        }
        PersonName::Literal(name) => name.to_string(),
    }
}

/// A name in reading order, as every name after the first is given:
/// "Ada Okafor" or "Martin Luther King, Jr."
pub(super) fn natural(name: &PersonName) -> String {
    match name {
        PersonName::Personal {
            family,
            given,
            suffix,
        } => {
            let mut text = match given {
                Some(given) => format!("{given} {family}"),
                None => family.to_string(),
            };
            if let Some(suffix) = suffix {
                text.push_str(", ");
                text.push_str(suffix.as_str());
            }
            text
        }
        PersonName::Literal(name) => name.to_string(),
    }
}

/// Names in a row: "A", "A and B", "A, B, and C".
pub(super) fn series(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

/// The names that open an entry: the first inverted, the rest in
/// reading order. With `shorten`, more than three become the first
/// "et al."
///
/// The comma before "and" is there even for two, because the first
/// name already holds a comma: "Okafor, Ada, and Ben Reyes".
pub(super) fn leading(names: &[&PersonName], shorten: bool) -> String {
    match names {
        [] => String::new(),
        [one] => inverted(one),
        [first, ..] if shorten && names.len() > 3 => format!("{}, et al.", inverted(first)),
        [first, middle @ .., last] => {
            let mut text = inverted(first);
            for name in middle {
                text.push_str(", ");
                text.push_str(&natural(name));
            }
            text.push_str(", and ");
            text.push_str(&natural(last));
            text
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{line, person};

    fn junior() -> PersonName {
        PersonName::Personal {
            family: line("King"),
            given: Some(line("Martin Luther")),
            suffix: Some(line("Jr.")),
        }
    }

    #[test]
    fn a_name_is_given_family_first_or_in_reading_order() {
        let ada = person("Okafor", "Ada");
        assert_eq!(inverted(&ada), "Okafor, Ada");
        assert_eq!(natural(&ada), "Ada Okafor");
        assert_eq!(inverted(&junior()), "King, Martin Luther, Jr.");
        assert_eq!(natural(&junior()), "Martin Luther King, Jr.");
        let society = PersonName::Literal(line("Harbor Historical Society"));
        assert_eq!(inverted(&society), "Harbor Historical Society");
        assert_eq!(natural(&society), "Harbor Historical Society");
        let mononym = PersonName::Personal {
            family: line("Voltaire"),
            given: None,
            suffix: None,
        };
        assert_eq!(inverted(&mononym), "Voltaire");
        assert_eq!(natural(&mononym), "Voltaire");
    }

    #[test]
    fn names_in_a_row_are_joined_by_their_number() {
        let names = ["A B", "C D", "E F"].map(String::from);
        assert_eq!(series(&names[..0]), "");
        assert_eq!(series(&names[..1]), "A B");
        assert_eq!(series(&names[..2]), "A B and C D");
        assert_eq!(series(&names), "A B, C D, and E F");
    }

    #[test]
    fn the_names_that_open_an_entry() {
        let people = [
            person("Okafor", "Ada"),
            person("Reyes", "Ben"),
            person("Lund", "Cy"),
            person("Abbot", "Di"),
        ];
        let first = |n: usize| people.iter().take(n).collect::<Vec<_>>();
        assert_eq!(leading(&first(0), true), "");
        assert_eq!(leading(&first(1), true), "Okafor, Ada");
        assert_eq!(leading(&first(2), true), "Okafor, Ada, and Ben Reyes");
        assert_eq!(
            leading(&first(3), true),
            "Okafor, Ada, Ben Reyes, and Cy Lund"
        );
        assert_eq!(leading(&first(4), true), "Okafor, Ada, et al.");
        assert_eq!(
            leading(&first(4), false),
            "Okafor, Ada, Ben Reyes, Cy Lund, and Di Abbot"
        );
    }
}
