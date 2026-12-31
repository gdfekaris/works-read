//! Publishers' names as a citation prints them.
//!
//! MLA 7 shortens them hard (7.5), and part of that is a judgement no
//! rule can make: which of a firm's names is the surname to keep. So
//! the owner may record the short form, and it is printed as recorded.
//! When there is none, the parts a rule can apply are applied here:
//! articles, business words, and descriptive words ("Books", "Press",
//! "House") go, and a university press becomes "U" and "P".

/// Words that say what kind of company a publisher is, dropped from
/// the end of its name.
const BUSINESS_WORDS: &[&str] = &[
    "co.",
    "co",
    "company",
    "corp.",
    "corp",
    "corporation",
    "inc.",
    "inc",
    "incorporated",
    "ltd.",
    "ltd",
    "limited",
    "llc",
    "l.l.c.",
    "plc",
    "gmbh",
    "publishers",
    "publisher",
    "publishing",
];

/// Words that say only that a publisher publishes, dropped from the
/// end of its name once the business words are gone: "Penguin Books"
/// is "Penguin". A university press keeps its "Press", as "P".
const DESCRIPTIVE_WORDS: &[&str] = &["books", "press", "house"];

/// Words that join a business word to the name and go with it:
/// "Harbor & Co.", "Harbor and Company".
const JOINERS: &[&str] = &["&", "and"];

pub(super) fn shorten(name: &str) -> String {
    let mut words: Vec<&str> = name.split_whitespace().collect();
    if words.len() > 1
        && let Some(first) = words.first()
        && ["the", "a", "an"].contains(&first.to_lowercase().as_str())
    {
        words.remove(0);
    }
    // From the end, as long as something of the name is left.
    while words.len() > 1 {
        let Some(last) = words.last() else { break };
        let bare = last.trim_end_matches(',').to_lowercase();
        if BUSINESS_WORDS.contains(&bare.as_str()) {
            words.pop();
            if words.len() > 1
                && let Some(joiner) = words.last()
                && JOINERS.contains(&joiner.to_lowercase().as_str())
            {
                words.pop();
            }
        } else {
            break;
        }
    }
    // A comma that led to a dropped word goes with it.
    if let Some(last) = words.last_mut() {
        *last = last.trim_end_matches(',');
    }
    let university = words
        .iter()
        .any(|w| w.trim_end_matches(',') == "University");
    let press = university && words.last().is_some_and(|w| *w == "Press");
    if !press {
        while words.len() > 1 {
            let Some(last) = words.last() else { break };
            // "Review of Books" is a name, not a firm that sells
            // reviews: after a joining word the last word stays.
            let joined = words.len() >= 2
                && ["of", "for", "the", "and", "&"]
                    .contains(&words[words.len() - 2].to_lowercase().as_str());
            if joined || !DESCRIPTIVE_WORDS.contains(&last.to_lowercase().as_str()) {
                break;
            }
            words.pop();
            if let Some(last) = words.last_mut() {
                *last = last.trim_end_matches(',');
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    for (index, word) in words.iter().enumerate() {
        let last = index + 1 == words.len();
        let short = match *word {
            "University" if university && press => "U",
            "Press" if university && last => "P",
            other => other,
        };
        // "U" directly before "P" is written as one: "Oxford UP".
        match out.last_mut() {
            Some(previous) if previous == "U" && short == "P" => previous.push('P'),
            _ => out.push(short.to_owned()),
        }
    }
    out.join(" ").trim_end_matches(',').to_owned()
}

#[cfg(test)]
mod tests {
    use super::shorten;

    #[test]
    fn business_words_and_articles_go() {
        for (full, short) in [
            ("Northlight Books, Inc.", "Northlight"),
            ("The Harbor Press", "Harbor"),
            ("Tidewater House", "Tidewater"),
            ("Tidewater House Books", "Tidewater"),
            ("Gull Classics", "Gull Classics"),
            ("Lakeland Review of Books", "Lakeland Review of Books"),
            ("Harbor & House", "Harbor & House"),
            ("Harbor & Co.", "Harbor"),
            ("Harbor and Company", "Harbor"),
            ("Lakeland Publishing Company", "Lakeland"),
            ("Lakeland Publishers Ltd.", "Lakeland"),
            ("Tidewater, LLC", "Tidewater"),
            ("Harbor", "Harbor"),
            ("  Harbor   Editions ", "Harbor Editions"),
        ] {
            assert_eq!(shorten(full), short, "{full}");
        }
    }

    #[test]
    fn a_university_press_becomes_u_and_p() {
        for (full, short) in [
            ("Oxford University Press", "Oxford UP"),
            ("University of Lakeland Press", "U of Lakeland P"),
            ("The University of Lakeland Press", "U of Lakeland P"),
            ("Lakeland State University Press", "Lakeland State UP"),
            ("Harbor University Press, Inc.", "Harbor UP"),
            // Not a university press, and a university that is not a press.
            ("Harbor Press", "Harbor"),
            ("Lakeland University", "Lakeland University"),
        ] {
            assert_eq!(shorten(full), short, "{full}");
        }
    }

    #[test]
    fn something_of_the_name_is_always_left() {
        assert_eq!(shorten("The"), "The");
        assert_eq!(shorten("Company"), "Company");
        assert_eq!(shorten("Press"), "Press");
        assert_eq!(shorten("House Books"), "House");
        assert_eq!(shorten("Inc. Ltd."), "Inc.");
        assert_eq!(shorten("And Company"), "And");
        assert_eq!(shorten(""), "");
    }
}
