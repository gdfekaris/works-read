//! The list as a PDF: the same arranged listing the other document
//! formats are written from, laid out by Pango and written by Cairo.
//!
//! The pages are US Letter with one-inch margins, the text a serif at
//! twelve points, double spaced, each citation with its second and
//! later lines set in by half an inch: the look of a list of works
//! cited.

use gtk::pango;
use works_core::export::{Listing, Section};
use works_core::mla::Citation;

/// Sizes in points, of which there are 72 to the inch.
const PAGE_WIDTH: f64 = 612.0;
const PAGE_HEIGHT: f64 = 792.0;
const MARGIN: f64 = 72.0;
const HANGING_INDENT: i32 = 36;
const FONT: &str = "serif 12";

/// What a paragraph is, which decides how it is set.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Heading,
    /// Second and later lines set in.
    Citation,
    /// Every line set in as far, under its citation.
    Annotation,
}

/// A paragraph laid out to the width of the page's text.
fn layout(
    context: &cairo::Context,
    text: &str,
    italics: &[(u32, u32)],
    kind: Kind,
) -> pango::Layout {
    let layout = pangocairo::functions::create_layout(context);
    layout.set_font_description(Some(&pango::FontDescription::from_string(FONT)));
    layout.set_text(text);
    let set_in = if kind == Kind::Annotation {
        HANGING_INDENT
    } else {
        0
    };
    layout.set_width(((PAGE_WIDTH - 2.0 * MARGIN) as i32 - set_in) * pango::SCALE);
    layout.set_wrap(pango::WrapMode::WordChar);
    layout.set_line_spacing(2.0);
    let attributes = pango::AttrList::new();
    for (start, end) in italics {
        let mut italic = pango::AttrInt::new_style(pango::Style::Italic);
        italic.set_start_index(*start);
        italic.set_end_index(*end);
        attributes.insert(italic);
    }
    match kind {
        Kind::Heading => attributes.insert(pango::AttrInt::new_weight(pango::Weight::Bold)),
        Kind::Citation => layout.set_indent(-HANGING_INDENT * pango::SCALE),
        Kind::Annotation => {}
    }
    layout.set_attributes(Some(&attributes));
    layout
}

/// A citation's words, and where in them, counted in bytes, the
/// italic stretches lie.
fn words(citation: &Citation) -> (String, Vec<(u32, u32)>) {
    let mut text = String::new();
    let mut italics = Vec::new();
    for span in citation.spans() {
        let start = u32::try_from(text.len()).unwrap_or(u32::MAX);
        text.push_str(&span.text);
        let end = u32::try_from(text.len()).unwrap_or(u32::MAX);
        if span.italic {
            italics.push((start, end));
        }
    }
    (text, italics)
}

fn heading(section: &Section, counts: bool) -> Option<String> {
    let name = section.heading.as_ref()?;
    Some(if counts {
        format!("{name} ({})", section.entries.len())
    } else {
        name.clone()
    })
}

/// The bytes of the file, or in words why it could not be made.
pub fn write(listing: &Listing) -> Result<Vec<u8>, String> {
    let failed = |problem: cairo::Error| format!("The PDF could not be made: {problem}.");
    let surface =
        cairo::PdfSurface::for_stream(PAGE_WIDTH, PAGE_HEIGHT, Vec::<u8>::new()).map_err(failed)?;
    // The older, plainer version of the format: every reader opens
    // it, and its pages can be counted by looking at the file.
    surface.restrict(cairo::PdfVersion::_1_4).map_err(failed)?;
    let context = cairo::Context::new(&surface).map_err(failed)?;
    context.set_source_rgb(0.0, 0.0, 0.0);

    // Double spacing opens the lines within a paragraph but leaves
    // nothing after its last line, so the same gap, one line's height,
    // is put between paragraphs.
    let gap = f64::from(layout(&context, "X", &[], Kind::Citation).pixel_size().1);
    let bottom = PAGE_HEIGHT - MARGIN;
    let mut y = MARGIN;
    let mut place =
        |paragraph: &pango::Layout, set_in: f64, keep_with_next: f64| -> Result<(), String> {
            let height = f64::from(paragraph.pixel_size().1);
            // A paragraph that will not fit starts the next page, and a
            // heading is never left alone at the foot of one.
            if y > MARGIN && y + height + keep_with_next > bottom {
                context.show_page().map_err(failed)?;
                y = MARGIN;
            }
            context.move_to(MARGIN + set_in, y);
            pangocairo::functions::show_layout(&context, paragraph);
            y += height + gap;
            Ok(())
        };

    for section in &listing.sections {
        if let Some(text) = heading(section, listing.counts) {
            let paragraph = layout(&context, &text, &[], Kind::Heading);
            let line = f64::from(paragraph.pixel_size().1);
            place(&paragraph, 0.0, line * 2.0)?;
        }
        for entry in &section.entries {
            let (text, italics) = words(&entry.citation);
            place(&layout(&context, &text, &italics, Kind::Citation), 0.0, 0.0)?;
            if let Some(annotation) = &entry.annotation {
                let paragraph = layout(&context, annotation, &[], Kind::Annotation);
                place(&paragraph, f64::from(HANGING_INDENT), 0.0)?;
            }
        }
    }
    drop(context);
    let stream = surface
        .finish_output_stream()
        .map_err(|problem| format!("The PDF could not be made: {problem}."))?;
    stream
        .downcast::<Vec<u8>>()
        .map(|bytes| *bytes)
        .map_err(|_| "The PDF could not be made.".to_owned())
}

#[cfg(test)]
mod tests {
    use works_core::export::Listed;

    use super::*;

    fn listing(citations: usize) -> Listing {
        let one = Citation::from_marked(
            "Okafor, Ada. *The Salt Road: A Novel of the Northern Coast in Three Parts*. Trans. \
             Tom Hale. Boston: Harbor, 2019. Print.",
        );
        Listing {
            sections: vec![Section {
                heading: Some("2020".to_owned()),
                entries: vec![
                    Listed {
                        citation: one,
                        annotation: None,
                    };
                    citations
                ],
            }],
            counts: true,
        }
    }

    /// How many pages a PDF has, by the page objects in it.
    fn pages(pdf: &[u8]) -> usize {
        let text = String::from_utf8_lossy(pdf);
        // "/Type /Pages" is the one object that lists them all.
        text.matches("/Type /Page").count() - text.matches("/Type /Pages").count()
    }

    #[test]
    fn a_short_list_is_one_page_and_a_long_one_runs_on() {
        let short = write(&listing(3)).unwrap();
        assert!(short.starts_with(b"%PDF-"));
        assert_eq!(pages(&short), 1);
        // Each citation is two or three double-spaced lines.
        let long = write(&listing(40)).unwrap();
        let count = pages(&long);
        assert!((3..=8).contains(&count), "{count} pages");
        // For looking at by hand: WORKS_WRITE_PDF=/a/folder.
        if let Some(folder) = std::env::var_os("WORKS_WRITE_PDF") {
            std::fs::write(std::path::Path::new(&folder).join("example.pdf"), &long).unwrap();
        }
        assert!(long.len() > short.len());
    }

    #[test]
    fn descriptions_under_the_citations_make_the_list_longer() {
        let mut annotated = listing(40);
        for entry in &mut annotated.sections[0].entries {
            entry.annotation = Some(
                "A novel of a family of salt traders on a northern coast, told in three parts \
                 over forty years."
                    .to_owned(),
            );
        }
        let (plain, annotated) = (write(&listing(40)).unwrap(), write(&annotated).unwrap());
        assert!(pages(&annotated) > pages(&plain));
        if let Some(folder) = std::env::var_os("WORKS_WRITE_PDF") {
            let file = std::path::Path::new(&folder).join("annotated.pdf");
            std::fs::write(file, &annotated).unwrap();
        }
    }

    #[test]
    fn an_empty_list_is_still_a_file_that_opens() {
        let empty = write(&Listing {
            sections: Vec::new(),
            counts: false,
        })
        .unwrap();
        assert!(empty.starts_with(b"%PDF-"));
        assert!(String::from_utf8_lossy(&empty).contains("%%EOF"));
    }

    #[test]
    fn italics_are_counted_in_bytes_of_the_words() {
        let (text, italics) = words(&Citation::from_marked("Ōe, K. *個人的な体験*. Print."));
        assert_eq!(text, "Ōe, K. 個人的な体験. Print.");
        let (start, end) = italics[0];
        assert_eq!(&text[start as usize..end as usize], "個人的な体験");
        assert_eq!(italics.len(), 1);
    }

    #[test]
    fn text_that_looks_like_markup_or_pdf_syntax_is_only_text() {
        let hostile = Listing {
            sections: vec![Section {
                heading: Some("<b>2020</b> (x) Tj ET".to_owned()),
                entries: vec![Listed {
                    citation: Citation::from_marked(
                        "</i> & <span> ) Tj /F1 99 Tf (injected) *%PDF* endobj",
                    ),
                    annotation: Some("</i> ) Tj (injected) <b>%PDF</b> endobj".to_owned()),
                }],
            }],
            counts: false,
        };
        let pdf = write(&hostile).unwrap();
        assert_eq!(pages(&pdf), 1);
    }
}
