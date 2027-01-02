//! The list as a Word file, written by the app itself: a zip archive
//! of a few small XML parts. No office program is run.

use std::io::Write;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::{Listing, heading_text, xml_text};
use crate::Error;
use crate::mla::Citation;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
 <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
 <Default Extension="xml" ContentType="application/xml"/>
 <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>
"#;

const RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>
"#;

/// The properties of every run: a serif face at twelve points. Sizes
/// are in half-points.
const RUN: &str = r#"<w:rFonts w:ascii="Times New Roman" w:hAnsi="Times New Roman" w:cs="Times New Roman"/><w:sz w:val="24"/>"#;

fn run(out: &mut String, text: &str, extra: &str) {
    out.push_str("<w:r><w:rPr>");
    out.push_str(RUN);
    out.push_str(extra);
    out.push_str("</w:rPr><w:t xml:space=\"preserve\">");
    out.push_str(&xml_text(text));
    out.push_str("</w:t></w:r>");
}

fn citation(out: &mut String, citation: &Citation) {
    // Double spaced, with the second and later lines set in by half
    // an inch. Distances are in twentieths of a point.
    out.push_str(
        "<w:p><w:pPr><w:spacing w:line=\"480\" w:lineRule=\"auto\"/><w:ind w:left=\"720\" w:hanging=\"720\"/></w:pPr>",
    );
    for span in citation.spans() {
        run(out, &span.text, if span.italic { "<w:i/>" } else { "" });
    }
    out.push_str("</w:p>\n");
}

fn document(listing: &Listing) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\n<w:body>\n",
    );
    for section in &listing.sections {
        if let Some(heading) = heading_text(section, listing.counts) {
            out.push_str(
                "<w:p><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:line=\"480\" w:lineRule=\"auto\"/></w:pPr>",
            );
            run(&mut out, &heading, "<w:b/>");
            out.push_str("</w:p>\n");
        }
        for one in &section.entries {
            citation(&mut out, &one.citation);
            // Under its citation and in line with the citation's
            // later lines.
            if let Some(annotation) = &one.annotation {
                out.push_str(
                    "<w:p><w:pPr><w:spacing w:line=\"480\" w:lineRule=\"auto\"/><w:ind w:left=\"720\"/></w:pPr>",
                );
                run(&mut out, annotation, "");
                out.push_str("</w:p>\n");
            }
        }
    }
    // Letter paper with one-inch margins.
    out.push_str(
        "<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr>\n</w:body>\n</w:document>\n",
    );
    out
}

/// The bytes of the file.
pub fn write(listing: &Listing) -> Result<Vec<u8>, Error> {
    let failed = |_| Error::ExportFailed;
    let mut zip = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, text) in [
        ("[Content_Types].xml", CONTENT_TYPES.to_owned()),
        ("_rels/.rels", RELATIONSHIPS.to_owned()),
        ("word/document.xml", document(listing)),
    ] {
        zip.start_file(name, packed).map_err(failed)?;
        zip.write_all(text.as_bytes())
            .map_err(|_| Error::ExportFailed)?;
    }
    Ok(zip.finish().map_err(failed)?.into_inner())
}
