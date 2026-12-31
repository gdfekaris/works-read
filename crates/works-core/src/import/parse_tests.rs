use super::layout::tests::paragraph;
use super::parse::{Known, Opening, known_names, marked, opening, read};
use crate::mla::{Style, cite};
use crate::{Format, Role, WorkType};

/// Reads a made-up entry and gives back the citation the app makes
/// from what was read.
fn round(entry: &str) -> String {
    let read = read(&paragraph(entry), None, None, &Known::new()).unwrap();
    cite(&read.work, Style::Mla7).marked()
}

fn refused(entry: &str) -> &'static str {
    read(&paragraph(entry), None, None, &Known::new()).unwrap_err()
}

#[test]
fn entries_in_the_handbooks_own_form_come_back_unchanged() {
    for entry in [
        "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.",
        "Okafor, Ada. *The Salt Road: A Novel*. Boston: Harbor, 2019. Print.",
        "Okafor, Ada, and Ben Reyes. *Maps of Small Places*. Boston: Harbor, 2019. Print.",
        "Okafor, Ada, Ben Reyes, and Cy Lund. *Maps of Small Places*. Boston: Harbor, 2019. Print.",
        "Hale, Tom, Jr. *Low Tide*. Boston: Harbor, 2019. Print.",
        "Okafor, Ada N. *Low Tide*. Boston: Harbor, 2019. Print.",
        "Tamsin. *Low Tide*. Boston: Harbor, 2019. Print.",
        "Lund, Cy, ed. *Voices of the Coast*. Boston: Harbor, 2019. Print.",
        "Lund, Cy, and Di Abbot, eds. *Voices of the Coast*. Boston: Harbor, 2019. Print.",
        "*A Guide to the Harbor*. Boston: Harbor, 2019. Print.",
        "Okafor, Ada. *Who Keeps the Light?* Boston: Harbor, 2019. Print.",
        "Varga, Ilse. *Winter Arithmetic*. Trans. Tom Hale. Boston: Harbor, 2019. Print.",
        "Varga, Ilse. *Winter Arithmetic*. Trans. Tom Hale and Cy Lund. Boston: Harbor, 2019. Print.",
        "Varga, Ilse. *Collected Letters*. Ed. Cy Lund. Trans. Tom Hale. Boston: Harbor, 2019. Print.",
        "Varga, Ilse. *Winter Arithmetic*. Trans. T. R. Hale. Boston: Harbor, 2019. Print.",
        "Varga, Ilse. *The Lighthouse Keeper*. 1813. Boston: Harbor, 2019. Print.",
        "Varga, Ilse. *The Lighthouse Keeper*. 1813. Trans. Tom Hale. Boston: Harbor, 2019. Print.",
        "Okafor, Ada. *Maps of Small Places*. 2nd ed. Boston: Harbor, 2019. Print.",
        "Reyes, Ben. *Low Tide*. Boston: Harbor, 2019. Print. Coastal Lives 12.",
        "Reyes, Ben. *Low Tide*. Boston: Harbor, 2019. Print. Coastal Lives Ser. 3.",
        "Reyes, Ben. *Low Tide*. Lakeland: U of Lakeland P, 2019. Print.",
        "Reyes, Ben. *Low Tide*. Boston: St. Aldan's Editions, 2019. Print.",
        "Reyes, Ben. *Low Tide*. Boston: Gull-Harbor, 2019. Print.",
        "Reyes, Ben. *Low Tide*. N.p.: Harbor, 2019. Print.",
        "Reyes, Ben. *Low Tide*. Boston: n.p., 2019. Print.",
        "Reyes, Ben. *Low Tide*. Boston: Harbor, n.d. Print.",
    ] {
        assert_eq!(round(entry), entry);
    }
}

#[test]
fn the_fields_are_the_ones_the_entry_names() {
    let read = read(
        &paragraph("Varga, Ilse. *Winter Arithmetic: Notes*. 1987. Trans. Tom Hale. 2nd ed. Boston: Northlight, 2016. Print. Northern Voices 4."),
        None,
        None,
        &Known::new(),
    )
    .unwrap();
    let work = read.work;
    assert_eq!(work.work_type, WorkType::Book);
    assert_eq!(work.title.as_str(), "Winter Arithmetic");
    assert_eq!(work.subtitle.unwrap().as_str(), "Notes");
    assert_eq!(work.original_publication.unwrap().as_str(), "1987");
    assert_eq!(work.edition_statement.unwrap().as_str(), "2nd ed.");
    assert_eq!(work.publication_city.unwrap().as_str(), "Boston");
    // The name is kept as the old list prints it. The short form is
    // the owner's to record; until then the app shortens by rule.
    assert_eq!(work.publisher.unwrap().as_str(), "Northlight");
    assert_eq!(work.publisher_short, None);
    assert_eq!(work.publication_date.unwrap().to_string(), "2016");
    assert_eq!(work.format, Format::Print);
    assert_eq!(work.series.unwrap().as_str(), "Northern Voices 4");
    let roles: Vec<Role> = work.contributors.iter().map(|c| c.role).collect();
    assert_eq!(roles, [Role::Author, Role::Translator]);
    assert_eq!(read.opening.len(), 1);
}

#[test]
fn italics_that_run_over_are_drawn_back_to_the_title() {
    // The full stop, a space, or a comma set in italics with the title;
    // a title set in two stretches; runs of spaces.
    for untidy in [
        "Okafor, Ada. *The Salt Road.* Boston: Harbor, 2019. Print.",
        "Okafor, Ada. *The Salt Road. *Boston: Harbor, 2019. Print.",
        "Okafor, Ada. *The Salt* *Road*. Boston: Harbor, 2019. Print.",
        "Okafor, Ada.  *The Salt Road*.  Boston:  Harbor, 2019.  Print. ",
        "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print",
    ] {
        assert_eq!(
            round(untidy),
            "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.",
            "{untidy}"
        );
    }
    assert_eq!(
        marked(&paragraph(
            "Okafor, Ada.  *The Salt* *Road. *Boston:  Harbor, 2019. Print. "
        )),
        "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print."
    );
}

#[test]
fn the_makers_of_a_comic_are_read_from_their_marks() {
    let read = read(
        &paragraph("Okafor, Ada (w & a), Ben Reyes (c), Cy Lund (l). *Harbor Nights*. 2011-2013. Boston: Harbor, 2019. Print. Harbor Compact."),
        None,
        None,
        &Known::new(),
    )
    .unwrap();
    let credits: Vec<(String, Role)> = read
        .work
        .contributors
        .iter()
        .map(|c| (c.name.sort_key(), c.role))
        .collect();
    assert_eq!(
        credits,
        [
            ("okafor ada".to_owned(), Role::Writer),
            ("okafor ada".to_owned(), Role::Artist),
            ("reyes ben".to_owned(), Role::Colorist),
            ("lund cy".to_owned(), Role::Letterer),
        ]
    );
    assert_eq!(
        read.work.original_publication.unwrap().as_str(),
        "2011-2013"
    );
    assert_eq!(read.opening.len(), 3);
    assert_eq!(
        refused("Okafor, Ada (w), Ben Reyes. *Harbor Nights*. Boston: Harbor, 2019. Print."),
        "some of the names have marks and some have none"
    );
    assert!(
        refused("Okafor, Ada (z). *Harbor Nights*. Boston: Harbor, 2019. Print.").contains("mark")
    );
}

#[test]
fn a_note_in_brackets_is_kept_as_a_note() {
    let read = read(
        &paragraph("Okafor, Ada (w), Ben Reyes (a). *Harbor Nights*. 1999 (collects Harbor Nights #1-12 and the 1998 special). Boston: Harbor, 2019. Print."),
        None,
        None,
        &Known::new(),
    )
    .unwrap();
    assert_eq!(read.work.original_publication.unwrap().as_str(), "1999");
    assert_eq!(
        read.work.notes.unwrap().as_str(),
        "collects Harbor Nights #1-12 and the 1998 special"
    );
}

#[test]
fn an_audiobook_in_the_old_lists_form() {
    let read = read(
        &paragraph(
            "Reyes, Ben. *Low Tide*. 1972. Narrated by Di Abbot, Harbor Audio, 2019. Audiobook.",
        ),
        None,
        None,
        &Known::new(),
    )
    .unwrap();
    assert_eq!(read.work.format, Format::Audiobook);
    assert_eq!(
        read.work.publisher.as_ref().unwrap().as_str(),
        "Harbor Audio"
    );
    assert_eq!(read.work.publication_city, None);
    // Cited the handbook's way from the same fields.
    assert_eq!(
        cite(&read.work, Style::Mla7).marked(),
        "Reyes, Ben. *Low Tide*. 1972. Narr. Di Abbot. Harbor Audio, 2019. Digital file."
    );
    // With an initial in the narrator's name, and with no narrator.
    assert!(
        round("Reyes, Ben. *Low Tide*. Narrated by D. R. Abbot, Harbor Audio, 2019. Audiobook.")
            .contains("Narr. D. R. Abbot. Harbor Audio, 2019.")
    );
    assert!(
        round("Reyes, Ben. *Low Tide*. Harbor Audio, 2019. Audiobook.")
            .ends_with("Harbor Audio, 2019. Digital file.")
    );
}

#[test]
fn an_e_book_in_the_old_lists_form() {
    let read = read(
        &paragraph("Reyes, Ben. *Low Tide*. 1974. Kindle ed., Harbor Books, 2011."),
        None,
        None,
        &Known::new(),
    )
    .unwrap();
    assert_eq!(read.work.format, Format::Ebook);
    assert_eq!(
        cite(&read.work, Style::Mla7).marked(),
        "Reyes, Ben. *Low Tide*. 1974. N.p.: Harbor, 2011. Kindle file."
    );
}

#[test]
fn a_work_inside_a_larger_one() {
    // A book-length work in a collected volume: both titles italic.
    let read = read(
        &paragraph("Varga, Ilse. *Three Winters. *1972. *Collected Works 1956-1987*. Ed. Cy Lund. Boston: Harbor, 2008. 245-326. Print. Harbor Library 187."),
        None,
        None,
        &Known::new(),
    )
    .unwrap();
    assert_eq!(read.work.work_type, WorkType::Book);
    assert_eq!(read.work.title.as_str(), "Three Winters");
    assert_eq!(
        read.work.container_title.as_ref().unwrap().as_str(),
        "Collected Works 1956-1987"
    );
    assert_eq!(read.work.location.as_ref().unwrap().as_str(), "245-326");
    // An essay, with its title in quotation marks.
    let entry = "Okafor, Ada. “On Fog.” *Voices of the Coast*. Ed. Cy Lund. Boston: Harbor, 2019. 45-67. Print.";
    let read = read_one(entry);
    assert_eq!(read.work.work_type, WorkType::Essay);
    assert!(read.work.needs_review);
    assert_eq!(
        cite(&read.work, Style::Mla7).marked(),
        "Okafor, Ada. \"On Fog.\" *Voices of the Coast*. Ed. Cy Lund. Boston: Harbor, 2019. 45-67. Print."
    );
}

fn read_one(entry: &str) -> super::parse::Read {
    read(&paragraph(entry), None, None, &Known::new()).unwrap()
}

#[test]
fn three_hyphens_stand_for_the_names_above() {
    let above: Opening =
        read_one("Okafor, Ada, and Ben Reyes. *Alpha*. Boston: Harbor, 2019. Print.").opening;
    let below = read(
        &paragraph("---. *Bravo*. Boston: Harbor, 2019. Print."),
        None,
        Some(&above),
        &Known::new(),
    )
    .unwrap();
    assert_eq!(below.opening, above);
    assert_eq!(
        cite(&below.work, Style::Mla7).marked(),
        "Okafor, Ada, and Ben Reyes. *Bravo*. Boston: Harbor, 2019. Print."
    );
    // As editor of the next.
    let edited = read(
        &paragraph("---, ed. *Charlie*. Boston: Harbor, 2019. Print."),
        None,
        Some(&above),
        &Known::new(),
    )
    .unwrap();
    assert!(
        edited
            .work
            .contributors
            .iter()
            .all(|c| c.role == Role::Editor)
    );
    // With marks and another name, they stand for the first person only.
    let comic: Opening =
        read_one("Okafor, Ada (w), Ben Reyes (a). *Delta*. Boston: Harbor, 2019. Print.").opening;
    let next = read(
        &paragraph("--- (w & a), and Cy Lund (c). *Echo*. Boston: Harbor, 2019. Print."),
        None,
        Some(&comic),
        &Known::new(),
    )
    .unwrap();
    let names: Vec<String> = next.opening.iter().map(|(n, _)| n.sort_key()).collect();
    assert_eq!(names, ["okafor ada", "lund cy"]);
    assert_eq!(next.opening[0].1, [Role::Writer, Role::Artist]);
    // With nothing above, they stand for nobody.
    assert!(
        read(
            &paragraph("---. *Bravo*. Boston: Harbor, 2019. Print."),
            None,
            None,
            &Known::new()
        )
        .is_err()
    );
}

#[test]
fn a_name_in_the_usual_order_is_matched_to_one_seen_family_name_first() {
    let author = paragraph("Le Guin, Ursula K. *Alpha*. Boston: Harbor, 2019. Print.");
    let translated =
        paragraph("Varga, Ilse. *Bravo*. Trans. Ursula K. Le Guin. Boston: Harbor, 2019. Print.");
    let known = known_names(&[&author, &translated]);
    let read = read(&translated, None, None, &known).unwrap();
    assert_eq!(
        read.work.contributors[1].name.sort_key(),
        "le guin ursula k."
    );
    // Unseen, the last word is taken for the family name.
    let read = super::parse::read(&translated, None, None, &Known::new()).unwrap();
    assert_eq!(
        read.work.contributors[1].name.sort_key(),
        "guin ursula k. le"
    );
}

#[test]
fn a_film_in_a_section_of_films() {
    let entry = paragraph(
        "*Low Tide*. Dir. Ben Reyes. Perf. Ada Okafor, Cy Lund. Harbor Pictures, 2010. DVD.",
    );
    let read = read(&entry, Some("Movies & Performances"), None, &Known::new()).unwrap();
    assert_eq!(read.work.work_type, WorkType::Film);
    assert_eq!(
        cite(&read.work, Style::Mla7).marked(),
        "*Low Tide*. Dir. Ben Reyes. Perf. Ada Okafor and Cy Lund. Harbor Pictures, 2010. DVD."
    );
}

#[test]
fn a_book_that_gives_no_place_is_read_as_having_none() {
    assert_eq!(
        round("Reyes, Ben. *Low Tide*. Harbor UP, 2010. Print."),
        "Reyes, Ben. *Low Tide*. N.p.: Harbor UP, 2010. Print."
    );
    // A place and a publisher with a comma where the colon should be
    // could be either, so it is left for the owner.
    assert!(
        refused("Reyes, Ben. *Low Tide*. Boston, Harbor, 2010. Print.").contains("run together")
    );
    // A year alone is the year it came out.
    let read = read_one("Reyes, Ben. *Low Tide*. 2016. TS.");
    assert_eq!(read.work.publication_date.unwrap().to_string(), "2016");
    assert_eq!(read.work.original_publication, None);
    assert_eq!(read.work.medium.unwrap().as_str(), "TS");
    assert_eq!(
        round("Reyes, Ben. *Low Tide*. N.p.: n.p., n.d. N. pag. Print."),
        "Reyes, Ben. *Low Tide*. N.p.: n.p., n.d. Print."
    );
}

#[test]
fn brackets_that_are_a_note_and_brackets_that_are_not() {
    // A note with a title and brackets of its own inside it, standing
    // where the first year would.
    let read = read_one(
        "Okafor, Ada (w), Ben Reyes (a). *Harbor Nights: Book One*. (Collects issues #1-6 of the comic *Harbor Nights* (1997-98)) Boston: Harbor, 2009. Print.",
    );
    assert_eq!(
        read.work.notes.unwrap().as_str(),
        "Collects issues #1-6 of the comic *Harbor Nights* (1997-98)"
    );
    assert_eq!(read.work.publication_city.unwrap().as_str(), "Boston");
    // After an edition, with a full stop of its own inside.
    let read = read_one(
        "Okafor, Ada (w & a). *Tide*. Deluxe ed. (This volume collects issues 1-6 of *Tide* published 1983-4.) Boston: Harbor, 2014. Print.",
    );
    assert_eq!(read.work.edition_statement.unwrap().as_str(), "Deluxe ed.");
    assert!(
        read.work
            .notes
            .unwrap()
            .as_str()
            .starts_with("This volume collects")
    );
    // At the very end.
    let read = read_one(
        "Okafor, Ada. *Tide*. Boston: Harbor, 2014. Print. (First printed in a book of photographs.)",
    );
    assert!(read.work.notes.is_some());
    assert_eq!(read.work.series, None);
    // Brackets inside a title are part of the title, however long.
    let read = read_one(
        "Okafor, Ada (w & a). *Tide (Omnibus Edition): Volume One*. 1986-92. Boston: Harbor, 2015. Print.",
    );
    assert_eq!(read.work.title.as_str(), "Tide (Omnibus Edition)");
    assert_eq!(read.work.subtitle.unwrap().as_str(), "Volume One");
    assert_eq!(read.work.notes, None);
    // Brackets set against a word are part of the word.
    assert_eq!(
        round("Varga, Ilse. *Thaw*. 2004. Trans. Tom Hale. Boston: Harbortext(e), 2016. Print."),
        "Varga, Ilse. *Thaw*. 2004. Trans. Tom Hale. Boston: Harbortext(e), 2016. Print."
    );
    assert!(refused("Okafor, Ada. *Tide*. (One note of some length.) Boston: Harbor, 2014. Print. (And a second note.)").contains("more than one note"));
    assert!(
        refused("Okafor, Ada. *Tide*. (A note never closed. Boston: Harbor, 2014. Print.")
            .contains("never closed")
    );
}

#[test]
fn initials_run_together_stay_with_their_name() {
    assert_eq!(
        round("Varga, Ilse. *The Self*. 1957. Trans. R.F.C. Hale. Boston: Harbor, 2006. Print."),
        "Varga, Ilse. *The Self*. 1957. Trans. R.F.C. Hale. Boston: Harbor, 2006. Print."
    );
    assert_eq!(
        round("Hale, S.E. *Outside*. 1967. Boston: Harbor, 2017. Print."),
        "Hale, S.E. *Outside*. 1967. Boston: Harbor, 2017. Print."
    );
}

#[test]
fn a_work_inside_a_larger_one_may_give_no_pages() {
    let read = read_one(
        "Okafor, Ada (w & a). *The Return*. 1986. *The Harbor Saga Deluxe Edition*. Boston: Harbor, 2015. Print.",
    );
    assert_eq!(
        read.work.container_title.unwrap().as_str(),
        "The Harbor Saga Deluxe Edition"
    );
    assert_eq!(read.work.location, None);
}

#[test]
fn whatever_is_not_plainly_read_is_left_unread() {
    for (entry, why) in [
        (
            "Okafor, Ada. The Salt Road. Boston: Harbor, 2019. Print.",
            "no italic title",
        ),
        (
            "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019.",
            "no medium at the end",
        ),
        (
            "Okafor, Ada. *The Salt Road*. Trans. Tom Hale. 1991. Boston: Harbor, 2019. Print.",
            "a year that is neither",
        ),
        (
            "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Boston: Harbor, 2020. Print.",
            "two places",
        ),
        (
            "Okafor, Ada. *The Salt Road*. Signed by the author. Boston: Harbor, 2019. Print.",
            "none of the kinds",
        ),
        (
            "Okafor, Ada, et al. *The Salt Road*. Boston: Harbor, 2019. Print.",
            "et al.",
        ),
        (
            "Okafor, Ada *The Salt Road*. Boston: Harbor, 2019. Print.",
            "no full stop between",
        ),
        (
            "Okafor, Ada. *The Salt Road*. Boston: Harbor, 20x9. Print.",
            "not a year",
        ),
        (
            "Okafor, Ada. *The Salt Road*. (short). Boston: Harbor, 2019. Print.",
            "none of the kinds",
        ),
        (
            "Okafor, Ada. *One*. *Two*. *Three*. Boston: Harbor, 2019. Print.",
            "more italic stretches",
        ),
        (
            "Okafor, Ada. \"On Fog.\" *Voices*. Boston: Harbor, 2019. 4-5. Print.",
            "straight quotation marks",
        ),
    ] {
        let said = refused(entry);
        assert!(said.contains(why), "{entry}\n  said: {said}");
    }
}

#[test]
fn the_opening_of_an_entry_is_its_names_as_written() {
    assert_eq!(
        opening(&paragraph("Okafor, Ada (w), Ben Reyes (a). *X*. Print.")).as_deref(),
        Some("Okafor, Ada (w), Ben Reyes (a)")
    );
    assert_eq!(
        opening(&paragraph("Okafor, Ada. “On Fog.” *Voices*. Print.")).as_deref(),
        Some("Okafor, Ada")
    );
    assert_eq!(opening(&paragraph("*Low Tide*. Dir. Ben Reyes.")), None);
    // With nothing to show where the title begins, there is no telling.
    assert_eq!(
        opening(&paragraph(
            "Okafor, Ada. A Title. Boston: Harbor, 2019. Print."
        )),
        None
    );
}

#[test]
fn a_publishers_name_is_kept_as_printed_and_cited_shortened() {
    let read = read_one("Reyes, Ben. *Low Tide*. Boston: Harbor House Books, Inc., 2019. Print.");
    assert_eq!(
        read.work.publisher.as_ref().unwrap().as_str(),
        "Harbor House Books, Inc."
    );
    assert_eq!(
        cite(&read.work, Style::Mla7).marked(),
        "Reyes, Ben. *Low Tide*. Boston: Harbor, 2019. Print."
    );
    assert_eq!(
        round("Reyes, Ben. *Low Tide*. Lakeland: Lakeland University Press, 2019. Print."),
        "Reyes, Ben. *Low Tide*. Lakeland: Lakeland UP, 2019. Print."
    );
}

#[test]
fn an_audiobook_narrated_by_its_author() {
    assert_eq!(
        round("Reyes, Ben. *Low Tide*. Narrated by author, Harbor Audio, 2019. Audiobook."),
        "Reyes, Ben. *Low Tide*. Narr. Ben Reyes. Harbor Audio, 2019. Digital file."
    );
    assert!(
        refused("*Low Tide*. Narrated by Author, Harbor Audio, 2019. Audiobook.")
            .contains("no author is named")
    );
}

#[test]
fn a_missing_comma_or_stop_among_the_names_is_not_read_past() {
    for entry in [
        // No comma between two makers, and a stop where a comma belongs.
        "Okafor, Ada (w) Ben Reyes (a). *Tide*. Boston: Harbor, 2019. Print.",
        "Okafor, Ada (w). Ben Reyes (a). *Tide*. Boston: Harbor, 2019. Print.",
        // A year run on to a translator's name.
        "Varga, Ilse. *Tide*. Trans. T.R. Hale, 1974. Boston: Harbor, 2019. Print.",
        "Varga, Ilse 1950. *Tide*. Boston: Harbor, 2019. Print.",
    ] {
        let said = refused(entry);
        assert!(
            said.contains("not a name") || said.contains("marks"),
            "{entry}\n  said: {said}"
        );
    }
    // An edition run on to the place.
    assert!(
        refused("Okafor, Ada. *Tide*. Deluxe ed., Boston: Harbor, 2019. Print.")
            .contains("not plainly a place")
    );
    // A region after the place is part of the place.
    assert_eq!(
        round("Okafor, Ada. *Tide*. Lakeland, DC: Harbor, 2019. Print."),
        "Okafor, Ada. *Tide*. Lakeland, DC: Harbor, 2019. Print."
    );
}
