//! The list as an OpenDocument text file, written by the app itself:
//! a zip archive of a few small XML parts. No office program is run.
//!
//! Citations are set with a hanging indent and titles in real italics,
//! so the file opens in a word processor looking as a list of works
//! cited should.

use std::io::Write;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::{Listing, heading_text, xml_text};
use crate::Error;
use crate::mla::Citation;

const MIMETYPE: &str = "application/vnd.oasis.opendocument.text";

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2">
 <manifest:file-entry manifest:full-path="/" manifest:version="1.2" manifest:media-type="application/vnd.oasis.opendocument.text"/>
 <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
 <manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/>
</manifest:manifest>
"#;

/// The paragraph style of a description under its citation, as the
/// file names it: a space in a style's name is written `_20_`.
pub const DESCRIPTION_STYLE: &str = "Works_20_Read_20_Description";

const NAMESPACES: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.2""#;

/// The styles every exported list uses: a serif body, a heading, a
/// citation with its second and later lines set in by half an inch,
/// an annotation set in as far, and italics.
///
/// The description's style carries the app's own name, because the
/// reader of documents knows a description by it and leaves it out: a
/// plainer name could be a style of the owner's in some other document.
fn styles() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles {NAMESPACES}>
<office:styles>
 <style:default-style style:family="paragraph">
  <style:paragraph-properties fo:line-height="200%"/>
  <style:text-properties style:font-name="Times New Roman" fo:font-family="'Times New Roman'" fo:font-size="12pt"/>
 </style:default-style>
 <style:style style:name="Standard" style:family="paragraph"/>
 <style:style style:name="Heading" style:family="paragraph" style:parent-style-name="Standard">
  <style:paragraph-properties fo:margin-top="0.17in" fo:keep-with-next="always"/>
  <style:text-properties fo:font-weight="bold"/>
 </style:style>
 <style:style style:name="Citation" style:family="paragraph" style:parent-style-name="Standard">
  <style:paragraph-properties fo:margin-left="0.5in" fo:text-indent="-0.5in"/>
 </style:style>
 <style:style style:name="{DESCRIPTION_STYLE}" style:display-name="Works Read Description" style:family="paragraph" style:parent-style-name="Standard">
  <style:paragraph-properties fo:margin-left="0.5in"/>
 </style:style>
 <style:style style:name="Italic" style:family="text">
  <style:text-properties fo:font-style="italic"/>
 </style:style>
</office:styles>
</office:document-styles>
"#
    )
}

fn citation(out: &mut String, citation: &Citation) {
    out.push_str("<text:p text:style-name=\"Citation\">");
    for span in citation.spans() {
        let text = xml_text(&span.text);
        if span.italic {
            out.push_str("<text:span text:style-name=\"Italic\">");
            out.push_str(&text);
            out.push_str("</text:span>");
        } else {
            out.push_str(&text);
        }
    }
    out.push_str("</text:p>\n");
}

fn content(listing: &Listing) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {NAMESPACES}>\n<office:body><office:text>\n"
    );
    for section in &listing.sections {
        if let Some(heading) = heading_text(section, listing.counts) {
            out.push_str("<text:p text:style-name=\"Heading\">");
            out.push_str(&xml_text(&heading));
            out.push_str("</text:p>\n");
        }
        for one in &section.entries {
            citation(&mut out, &one.citation);
            // Under its citation and in line with the citation's
            // later lines.
            if let Some(annotation) = &one.annotation {
                out.push_str("<text:p text:style-name=\"");
                out.push_str(DESCRIPTION_STYLE);
                out.push_str("\">");
                out.push_str(&xml_text(annotation));
                out.push_str("</text:p>\n");
            }
        }
    }
    out.push_str("</office:text></office:body>\n</office:document-content>\n");
    out
}

/// The bytes of the file.
pub fn write(listing: &Listing) -> Result<Vec<u8>, Error> {
    let failed = |_| Error::ExportFailed;
    let mut zip = ZipWriter::new(std::io::Cursor::new(Vec::new()));
    // The format asks for the type first and not compressed, so that
    // a program can tell what the file is from its first bytes.
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("mimetype", stored).map_err(failed)?;
    zip.write_all(MIMETYPE.as_bytes())
        .map_err(|_| Error::ExportFailed)?;
    for (name, text) in [
        ("META-INF/manifest.xml", MANIFEST.to_owned()),
        ("styles.xml", styles()),
        ("content.xml", content(listing)),
    ] {
        zip.start_file(name, packed).map_err(failed)?;
        zip.write_all(text.as_bytes())
            .map_err(|_| Error::ExportFailed)?;
    }
    Ok(zip.finish().map_err(failed)?.into_inner())
}
