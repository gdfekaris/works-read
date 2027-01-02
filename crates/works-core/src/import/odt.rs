//! Reading the paragraphs of an OpenDocument text file, and which
//! stretches of each are italic.
//!
//! The file is someone's document and is read as untrusted: it may be
//! damaged, enormous once unpacked, or built to exhaust whatever opens
//! it. So every size is capped while reading, not after; nothing is
//! unpacked to disk; no name inside the archive is used as a path; and
//! XML that declares a document type, the way in for entity tricks,
//! is refused outright.
//!
//! In an MLA citation the italic stretch is the title, which makes the
//! italics the most reliable thing the document says about its
//! entries. They are set three ways, all followed here: on a span, on
//! the whole paragraph (with spans switching it back off), and through
//! a named style inherited from a parent.
//!
//! One kind of paragraph is left out: a description the app itself
//! wrote under a citation when it exported a list. It is told by its
//! paragraph style, which a word processor keeps (as the style, or as
//! the parent of the one it makes up) when the document is saved again.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use roxmltree::{Document as Xml, Node, ParsingOptions};
use sha2::{Digest, Sha256};

use crate::Error;
use crate::export::odt::DESCRIPTION_STYLE;
use crate::model::Verbatim;

/// The largest document file read.
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
/// The most members an archive may have. A text document has a dozen
/// or two.
pub const MAX_MEMBERS: usize = 200;
/// The most that is unpacked from any one member.
pub const MAX_MEMBER_BYTES: u64 = 32 * 1024 * 1024;
/// The most XML nodes read from any one member.
pub const MAX_NODES: u32 = 2_000_000;
/// The most paragraphs a document may hold.
pub const MAX_PARAGRAPHS: usize = 100_000;
/// How far a style's chain of parents is followed.
const MAX_STYLE_DEPTH: usize = 32;

const MIMETYPE: &str = "application/vnd.oasis.opendocument.text";
const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const STYLE: &str = "urn:oasis:names:tc:opendocument:xmlns:style:1.0";
const FO: &str = "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0";

/// Why a document was refused. None of these repeats anything the
/// document says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentProblem {
    TooLarge,
    /// Not a zip archive, or one too damaged to open.
    NotAnArchive,
    /// An archive, but not an OpenDocument text file.
    NotATextDocument,
    TooManyMembers,
    /// A part of the document unpacks to more than is allowed.
    PartTooLarge,
    /// A part is not well-formed XML, or is too intricate to read.
    BadXml,
    /// A part declares a document type, which no word processor writes
    /// and the app does not read.
    DeclaresDocumentType,
    TooManyParagraphs,
    /// One paragraph is longer than the app keeps.
    ParagraphTooLong,
}

impl std::fmt::Display for DocumentProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "The document is larger than any reading list could be.",
            Self::NotAnArchive => "That file is not an OpenDocument file, or it is damaged.",
            Self::NotATextDocument => "That file is not an OpenDocument text document (.odt).",
            Self::TooManyMembers => "The document holds far more parts than a text document has.",
            Self::PartTooLarge => "A part of the document unpacks to more than the app will read.",
            Self::BadXml => "The document's contents are damaged and cannot be read.",
            Self::DeclaresDocumentType => {
                "The document is built in a way no word processor writes, so the app will not read it."
            }
            Self::TooManyParagraphs => "The document has more paragraphs than the app will read.",
            Self::ParagraphTooLong => "A paragraph of the document is longer than the app keeps.",
        })
    }
}

fn refused(problem: DocumentProblem) -> Error {
    Error::Document(problem)
}

/// One paragraph of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paragraph {
    /// The text exactly as it stands, spaces and all.
    pub text: Verbatim,
    /// The italic stretches, each from a start to an end counted in
    /// characters, in order and not touching.
    pub italic_runs: Vec<(u32, u32)>,
}

impl Paragraph {
    /// The text of the italic stretch number `index`.
    pub fn italic(&self, index: usize) -> Option<String> {
        let (start, end) = *self.italic_runs.get(index)?;
        Some(
            self.text
                .as_str()
                .chars()
                .skip(start as usize)
                .take((end - start) as usize)
                .collect(),
        )
    }
}

/// What was read from a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// Every paragraph that holds anything, in order.
    pub paragraphs: Vec<Paragraph>,
    /// How many paragraphs were empty and so left out.
    pub empty_paragraphs: usize,
    /// How many paragraphs were descriptions the app's own export put
    /// under citations, and so left out.
    pub description_paragraphs: usize,
    /// The SHA-256 of the file, in hexadecimal: the document's name
    /// for itself, whatever it is called on disk.
    pub hash: String,
}

/// Reads the document at `path`.
pub fn read_file(path: &Path) -> Result<Document, Error> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        // One byte past the limit is enough to know it was passed.
        .and_then(|file| file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| Error::file("read the document", path, e))?;
    read(&bytes)
}

/// Reads a document from the bytes of its file.
pub fn read(bytes: &[u8]) -> Result<Document, Error> {
    if u64::try_from(bytes.len()).map_or(true, |n| n > MAX_FILE_BYTES) {
        return Err(refused(DocumentProblem::TooLarge));
    }
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| refused(DocumentProblem::NotAnArchive))?;
    if archive.len() > MAX_MEMBERS {
        return Err(refused(DocumentProblem::TooManyMembers));
    }
    if member(&mut archive, "mimetype")?.as_deref() != Some(MIMETYPE) {
        return Err(refused(DocumentProblem::NotATextDocument));
    }
    let content =
        member(&mut archive, "content.xml")?.ok_or(refused(DocumentProblem::NotATextDocument))?;
    // Styles shared by the whole document live in a part of their own,
    // which a document may do without.
    let shared = member(&mut archive, "styles.xml")?;

    let content = parse(&content)?;
    let mut styles = Styles::default();
    if let Some(shared) = &shared {
        styles.collect(&parse(shared)?);
    }
    styles.collect(&content);

    let mut document = Document {
        paragraphs: Vec::new(),
        empty_paragraphs: 0,
        description_paragraphs: 0,
        hash: Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    };
    let body = content
        .root_element()
        .children()
        .find(|n| n.has_tag_name((OFFICE, "body")))
        .and_then(|body| body.children().find(|n| n.has_tag_name((OFFICE, "text"))))
        .ok_or(refused(DocumentProblem::NotATextDocument))?;
    paragraphs(body, &styles, &mut document)?;
    Ok(document)
}

/// The text of one member of the archive, or nothing if it has none
/// by that name. Reading stops at the limit however large the member
/// claims, or turns out, to be.
fn member(
    archive: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>,
    name: &str,
) -> Result<Option<String>, Error> {
    let file = match archive.by_name(name) {
        Ok(file) => file,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(_) => return Err(refused(DocumentProblem::NotAnArchive)),
    };
    let mut unpacked = Vec::new();
    file.take(MAX_MEMBER_BYTES + 1)
        .read_to_end(&mut unpacked)
        .map_err(|_| refused(DocumentProblem::NotAnArchive))?;
    if u64::try_from(unpacked.len()).map_or(true, |n| n > MAX_MEMBER_BYTES) {
        return Err(refused(DocumentProblem::PartTooLarge));
    }
    String::from_utf8(unpacked)
        .map(Some)
        .map_err(|_| refused(DocumentProblem::BadXml))
}

fn parse(text: &str) -> Result<Xml<'_>, Error> {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_NODES,
        entity_resolver: None,
    };
    Xml::parse_with_options(text, options).map_err(|e| {
        refused(match e {
            roxmltree::Error::DtdDetected => DocumentProblem::DeclaresDocumentType,
            _ => DocumentProblem::BadXml,
        })
    })
}

/// What one named style says about italics, and the style it takes
/// the rest from.
#[derive(Clone, Debug, Default)]
struct StyleEntry {
    italic: Option<bool>,
    parent: Option<String>,
}

/// The document's named styles, by family ("paragraph", "text") and
/// name.
#[derive(Default)]
struct Styles(BTreeMap<(String, String), StyleEntry>);

impl Styles {
    fn collect(&mut self, xml: &Xml<'_>) {
        for style in xml
            .descendants()
            .filter(|n| n.has_tag_name((STYLE, "style")))
        {
            let (Some(name), Some(family)) = (
                style.attribute((STYLE, "name")),
                style.attribute((STYLE, "family")),
            ) else {
                continue;
            };
            let italic = style
                .children()
                .find(|n| n.has_tag_name((STYLE, "text-properties")))
                .and_then(|properties| properties.attribute((FO, "font-style")))
                .map(|slant| slant == "italic" || slant == "oblique");
            let entry = StyleEntry {
                italic,
                parent: style
                    .attribute((STYLE, "parent-style-name"))
                    .map(str::to_owned),
            };
            self.0.insert((family.to_owned(), name.to_owned()), entry);
        }
    }

    /// Whether the style, or the nearest parent that says, is italic.
    /// Nothing if none of them says.
    fn italic(&self, family: &str, name: Option<&str>) -> Option<bool> {
        let mut name = name?.to_owned();
        // A chain of parents that loops is followed only so far.
        for _ in 0..MAX_STYLE_DEPTH {
            let entry = self.0.get(&(family.to_owned(), name))?;
            if entry.italic.is_some() {
                return entry.italic;
            }
            name = entry.parent.clone()?;
        }
        None
    }

    /// Whether a paragraph style is the one the app's export gives a
    /// description, or takes after it.
    fn is_description(&self, name: Option<&str>) -> bool {
        let Some(mut name) = name.map(str::to_owned) else {
            return false;
        };
        for _ in 0..MAX_STYLE_DEPTH {
            if name == DESCRIPTION_STYLE {
                return true;
            }
            let parent = self
                .0
                .get(&("paragraph".to_owned(), name))
                .and_then(|entry| entry.parent.clone());
            match parent {
                Some(parent) => name = parent,
                None => return false,
            }
        }
        false
    }
}

/// A paragraph being put together.
#[derive(Default)]
struct Building {
    text: String,
    chars: u32,
    runs: Vec<(u32, u32)>,
}

impl Building {
    fn push(&mut self, text: &str, italic: bool) -> Result<(), Error> {
        let added = u32::try_from(text.chars().count())
            .map_err(|_| refused(DocumentProblem::ParagraphTooLong))?;
        let end = self
            .chars
            .checked_add(added)
            .filter(|end| *end as usize <= Verbatim::MAX_CHARS)
            .ok_or(refused(DocumentProblem::ParagraphTooLong))?;
        if italic && added > 0 {
            match self.runs.last_mut() {
                // Two italic spans side by side are one stretch.
                Some(last) if last.1 == self.chars => last.1 = end,
                _ => self.runs.push((self.chars, end)),
            }
        }
        self.text.push_str(text);
        self.chars = end;
        Ok(())
    }
}

/// Finds every paragraph and heading beneath `node`, wherever it sits:
/// in the body, a section, a list, a table.
fn paragraphs(node: Node<'_, '_>, styles: &Styles, document: &mut Document) -> Result<(), Error> {
    for child in node.children().filter(Node::is_element) {
        if child.has_tag_name((TEXT, "p")) || child.has_tag_name((TEXT, "h")) {
            let italic = styles
                .italic("paragraph", child.attribute((TEXT, "style-name")))
                .unwrap_or(false);
            let mut building = Building::default();
            inline(child, italic, styles, &mut building)?;
            if building.text.trim().is_empty() {
                document.empty_paragraphs += 1;
                continue;
            }
            if styles.is_description(child.attribute((TEXT, "style-name"))) {
                document.description_paragraphs += 1;
                continue;
            }
            if document.paragraphs.len() >= MAX_PARAGRAPHS {
                return Err(refused(DocumentProblem::TooManyParagraphs));
            }
            let text = Verbatim::new(&building.text)
                .map_err(|_| refused(DocumentProblem::ParagraphTooLong))?;
            document.paragraphs.push(Paragraph {
                text,
                italic_runs: building.runs,
            });
        } else if !child.has_tag_name((TEXT, "tracked-changes")) {
            // Text that was deleted with changes tracked is kept in
            // the file but is no longer part of the document.
            paragraphs(child, styles, document)?;
        }
    }
    Ok(())
}

/// Gathers the text inside a paragraph or a span. Only what is part
/// of the running text is followed: spans, links, and the elements
/// that stand for spaces, tabs, and line breaks. Notes, comments,
/// frames, and the like are not the paragraph's own words.
fn inline(
    node: Node<'_, '_>,
    italic: bool,
    styles: &Styles,
    building: &mut Building,
) -> Result<(), Error> {
    for child in node.children() {
        if child.is_text() {
            building.push(child.text().unwrap_or(""), italic)?;
        } else if child.has_tag_name((TEXT, "span")) {
            let own = styles.italic("text", child.attribute((TEXT, "style-name")));
            inline(child, own.unwrap_or(italic), styles, building)?;
        } else if child.has_tag_name((TEXT, "a")) {
            inline(child, italic, styles, building)?;
        } else if child.has_tag_name((TEXT, "s")) {
            // A run of spaces, written as a count.
            let count = child
                .attribute((TEXT, "c"))
                .and_then(|c| c.parse::<usize>().ok())
                .unwrap_or(1)
                .min(Verbatim::MAX_CHARS + 1);
            building.push(&" ".repeat(count), italic)?;
        } else if child.has_tag_name((TEXT, "tab")) {
            building.push("\t", italic)?;
        } else if child.has_tag_name((TEXT, "line-break")) {
            building.push("\n", italic)?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    /// An archive of the given members, in order.
    pub(crate) fn archive(members: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, bytes) in members {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    const OPEN: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
<office:automatic-styles>
  <style:style style:name="P1" style:family="paragraph" style:parent-style-name="Standard"/>
  <style:style style:name="P2" style:family="paragraph" style:parent-style-name="Standard">
    <style:text-properties fo:font-style="italic"/>
  </style:style>
  <style:style style:name="T1" style:family="text"/>
  <style:style style:name="T2" style:family="text">
    <style:text-properties fo:font-style="italic"/>
  </style:style>
  <style:style style:name="T3" style:family="text">
    <style:text-properties fo:font-style="normal"/>
  </style:style>
  <style:style style:name="T4" style:family="text" style:parent-style-name="Emphasis"/>
  <style:style style:name="T5" style:family="text">
    <style:text-properties fo:font-weight="bold"/>
  </style:style>
  <style:style style:name="Loop" style:family="text" style:parent-style-name="Loop"/>
  <style:style style:name="P1" style:family="text">
    <style:text-properties fo:font-style="italic"/>
  </style:style>
</office:automatic-styles>
<office:body><office:text>"#;
    const CLOSE: &str = "</office:text></office:body></office:document-content>";

    const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles
  xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
  xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
  xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
<office:styles>
  <style:style style:name="Standard" style:family="paragraph"/>
  <style:style style:name="Emphasis" style:family="text">
    <style:text-properties fo:font-style="italic"/>
  </style:style>
</office:styles>
</office:document-styles>"#;

    /// A made-up document whose body is `body`.
    pub(crate) fn odt(body: &str) -> Vec<u8> {
        let content = format!("{OPEN}{body}{CLOSE}");
        archive(&[
            ("mimetype", MIMETYPE.as_bytes()),
            ("styles.xml", STYLES.as_bytes()),
            ("content.xml", content.as_bytes()),
        ])
    }

    fn read_body(body: &str) -> Document {
        read(&odt(body)).unwrap()
    }

    /// Each paragraph with its italic stretches marked by asterisks.
    fn marked(document: &Document) -> Vec<String> {
        document
            .paragraphs
            .iter()
            .map(|p| {
                let mut out = String::new();
                for (i, c) in p.text.as_str().chars().enumerate() {
                    let i = u32::try_from(i).unwrap();
                    if p.italic_runs.iter().any(|(s, e)| *s == i || *e == i) {
                        out.push('*');
                    }
                    out.push(c);
                }
                let end = u32::try_from(p.text.as_str().chars().count()).unwrap();
                if p.italic_runs.iter().any(|(_, e)| *e == end) {
                    out.push('*');
                }
                out
            })
            .collect()
    }

    fn problem(bytes: &[u8]) -> DocumentProblem {
        match read(bytes) {
            Err(Error::Document(problem)) => problem,
            other => panic!("not refused as a document: {other:?}"),
        }
    }

    #[test]
    fn paragraphs_come_out_in_order_with_their_italics() {
        let document = read_body(
            r#"<text:p text:style-name="P1">2019</text:p>
<text:p text:style-name="P1">Okafor, Ada. <text:span text:style-name="T2">The Salt Road</text:span>. Boston: Harbor, 2019. Print.</text:p>
<text:p text:style-name="P1"><text:span text:style-name="T1">Reyes, Ben. </text:span><text:span text:style-name="T2">Low </text:span><text:span text:style-name="T2">Tide</text:span><text:span text:style-name="T1">. Print.</text:span></text:p>"#,
        );
        assert_eq!(
            marked(&document),
            [
                "2019",
                "Okafor, Ada. *The Salt Road*. Boston: Harbor, 2019. Print.",
                "Reyes, Ben. *Low Tide*. Print.",
            ]
        );
        assert_eq!(
            document.paragraphs[1].italic(0).as_deref(),
            Some("The Salt Road")
        );
        assert_eq!(document.paragraphs[1].italic(1), None);
        assert_eq!(document.empty_paragraphs, 0);
        assert_eq!(document.hash.len(), 64);
    }

    #[test]
    fn italics_set_on_the_paragraph_and_switched_off_by_spans() {
        let document = read_body(
            r#"<text:p text:style-name="P2"><text:span text:style-name="T3">Varga, Ilse. </text:span>Winter Arithmetic<text:span text:style-name="T3">. Print.</text:span></text:p>"#,
        );
        assert_eq!(
            marked(&document),
            ["Varga, Ilse. *Winter Arithmetic*. Print."]
        );
    }

    #[test]
    fn italics_inherited_from_a_named_style() {
        let document = read_body(
            r#"<text:p>Lund, Cy. <text:span text:style-name="T4">Voices</text:span>. <text:span text:style-name="Emphasis">Again</text:span>.</text:p>"#,
        );
        assert_eq!(marked(&document), ["Lund, Cy. *Voices*. *Again*."]);
    }

    #[test]
    fn a_span_that_says_nothing_of_italics_takes_what_surrounds_it() {
        let document = read_body(
            r#"<text:p>A <text:span text:style-name="T2">b <text:span text:style-name="T5">c</text:span> <text:span text:style-name="T3">d</text:span> e</text:span> f <text:span text:style-name="Unknown">g</text:span> <text:span text:style-name="Loop">h</text:span></text:p>"#,
        );
        assert_eq!(marked(&document), ["A *b c *d* e* f g h"]);
    }

    #[test]
    fn a_text_style_and_a_paragraph_style_of_one_name_are_told_apart() {
        // "P1" as a paragraph style is upright; as a text style, italic.
        let document = read_body(
            r#"<text:p text:style-name="P1">a <text:span text:style-name="P1">b</text:span></text:p>"#,
        );
        assert_eq!(marked(&document), ["a *b*"]);
    }

    #[test]
    fn spaces_tabs_and_breaks_are_kept_exactly() {
        let document = read_body(
            r#"<text:p> Lead<text:s/>one<text:s text:c="3"/>three<text:tab/>tab<text:line-break/>break  </text:p>"#,
        );
        assert_eq!(
            document.paragraphs[0].text.as_str(),
            " Lead one   three\ttab\nbreak  "
        );
    }

    #[test]
    fn what_is_not_the_running_text_is_left_out() {
        let document = read_body(
            r#"<text:p>Kept<text:note><text:note-body><text:p>A footnote.</text:p></text:note-body></text:note><text:bookmark text:name="b"/><text:soft-page-break/> <text:a>linked</text:a>.</text:p>
<text:tracked-changes><text:changed-region><text:deletion><text:p>Deleted long ago.</text:p></text:deletion></text:changed-region></text:tracked-changes>"#,
        );
        assert_eq!(marked(&document), ["Kept linked."]);
    }

    #[test]
    fn paragraphs_inside_lists_tables_and_sections_are_found() {
        let document = read_body(
            r#"<text:h>Heading</text:h>
<text:section><text:p>In a section.</text:p></text:section>
<text:list><text:list-item><text:p>In a list.</text:p></text:list-item></text:list>
<text:p></text:p><text:p>  </text:p><text:p><text:span text:style-name="T2"> </text:span></text:p>
<text:p>Last.</text:p>"#,
        );
        assert_eq!(
            marked(&document),
            ["Heading", "In a section.", "In a list.", "Last."]
        );
        assert_eq!(document.empty_paragraphs, 3);
    }

    #[test]
    fn text_in_any_script_is_counted_in_characters() {
        let document = read_body(
            r#"<text:p>Ōe, K. <text:span text:style-name="T2">個人的な体験</text:span>. É.</text:p>"#,
        );
        assert_eq!(document.paragraphs[0].italic_runs, [(7, 13)]);
        assert_eq!(
            document.paragraphs[0].italic(0).as_deref(),
            Some("個人的な体験")
        );
        // Markup in the text arrives as the text it stands for.
        let document = read_body("<text:p>Fish &amp; Chips &lt;b&gt; &#233;</text:p>");
        assert_eq!(document.paragraphs[0].text.as_str(), "Fish & Chips <b> é");
    }

    #[test]
    fn the_same_file_has_the_same_hash_and_another_a_different_one() {
        let a = read(&odt("<text:p>One.</text:p>")).unwrap();
        let again = read(&odt("<text:p>One.</text:p>")).unwrap();
        let b = read(&odt("<text:p>Two.</text:p>")).unwrap();
        assert_eq!(a.hash, again.hash);
        assert_ne!(a.hash, b.hash);
        assert!(
            a.hash
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
    }

    #[test]
    fn a_description_the_export_wrote_is_left_out_however_it_was_saved_again() {
        // As the app writes it; as a word processor saves it again,
        // under a style of its own making that takes after the app's;
        // and at a further remove. A text style of the same name, and
        // a paragraph style that loops, mark nothing.
        let content = OPEN.replace(
            "</office:automatic-styles>",
            r#"<style:style style:name="P7" style:family="paragraph" style:parent-style-name="Works_20_Read_20_Description"/>
<style:style style:name="P8" style:family="paragraph" style:parent-style-name="P7"/>
<style:style style:name="P9" style:family="paragraph" style:parent-style-name="P9"/>
<style:style style:name="Works_20_Read_20_Description" style:family="text"/>
</office:automatic-styles>"#,
        ) + r#"<text:p text:style-name="P1">Okafor, Ada. <text:span text:style-name="T2">The Salt Road</text:span>. Print.</text:p>
<text:p text:style-name="Works_20_Read_20_Description">One.</text:p>
<text:p text:style-name="P7">Two.</text:p>
<text:p text:style-name="P8">Three.</text:p>
<text:p text:style-name="Works_20_Read_20_Description"> </text:p>
<text:p text:style-name="P9">Kept.</text:p>
<text:p text:style-name="Unknown">Kept <text:span text:style-name="Works_20_Read_20_Description">too</text:span>.</text:p>"#
            + CLOSE;
        let bytes = archive(&[
            ("mimetype", MIMETYPE.as_bytes()),
            ("content.xml", content.as_bytes()),
        ]);
        let document = read(&bytes).unwrap();
        assert_eq!(
            marked(&document),
            ["Okafor, Ada. *The Salt Road*. Print.", "Kept.", "Kept too."]
        );
        assert_eq!(document.description_paragraphs, 3);
        assert_eq!(document.empty_paragraphs, 1);
    }

    #[test]
    fn a_document_without_shared_styles_is_read() {
        let content = format!("{OPEN}<text:p>Only content.</text:p>{CLOSE}");
        let bytes = archive(&[
            ("mimetype", MIMETYPE.as_bytes()),
            ("content.xml", content.as_bytes()),
        ]);
        assert_eq!(read(&bytes).unwrap().paragraphs.len(), 1);
    }

    #[test]
    fn files_that_are_not_text_documents_are_refused() {
        assert_eq!(problem(b""), DocumentProblem::NotAnArchive);
        assert_eq!(
            problem(b"Okafor, Ada. The Salt Road."),
            DocumentProblem::NotAnArchive
        );
        let content = format!("{OPEN}<text:p>x</text:p>{CLOSE}");
        // No mimetype, the wrong one, and no content.
        let bytes = archive(&[("content.xml", content.as_bytes())]);
        assert_eq!(problem(&bytes), DocumentProblem::NotATextDocument);
        let bytes = archive(&[
            (
                "mimetype",
                b"application/vnd.oasis.opendocument.spreadsheet",
            ),
            ("content.xml", content.as_bytes()),
        ]);
        assert_eq!(problem(&bytes), DocumentProblem::NotATextDocument);
        let bytes = archive(&[("mimetype", MIMETYPE.as_bytes())]);
        assert_eq!(problem(&bytes), DocumentProblem::NotATextDocument);
        // XML, but not a document's.
        let bytes = archive(&[
            ("mimetype", MIMETYPE.as_bytes()),
            ("content.xml", b"<html><body><p>x</p></body></html>"),
        ]);
        assert_eq!(problem(&bytes), DocumentProblem::NotATextDocument);
    }

    #[test]
    fn a_cut_or_damaged_file_is_refused() {
        let whole = odt("<text:p>Okafor, Ada. The Salt Road.</text:p>");
        for end in (0..whole.len()).step_by(37) {
            assert!(read(&whole[..end]).is_err(), "cut at {end}");
        }
        let bytes = archive(&[
            ("mimetype", MIMETYPE.as_bytes()),
            ("content.xml", b"<office:document-content><unclosed>"),
        ]);
        assert_eq!(problem(&bytes), DocumentProblem::BadXml);
        let bytes = archive(&[
            ("mimetype", MIMETYPE.as_bytes()),
            ("content.xml", &[0xff, 0xfe, 0x00, 0x41]),
        ]);
        assert_eq!(problem(&bytes), DocumentProblem::BadXml);
    }

    #[test]
    fn a_document_type_declaration_is_refused_in_either_part() {
        // The billion-laughs shape: entities that expand into each other.
        let bomb = format!(
            "<?xml version=\"1.0\"?><!DOCTYPE d [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;&a;&a;&a;\">]>{}",
            &format!("{OPEN}<text:p>&b;</text:p>{CLOSE}")[39..]
        );
        let bytes = archive(&[
            ("mimetype", MIMETYPE.as_bytes()),
            ("content.xml", bomb.as_bytes()),
        ]);
        assert_eq!(problem(&bytes), DocumentProblem::DeclaresDocumentType);
        // An entity that names a file to read.
        let external = "<?xml version=\"1.0\"?><!DOCTYPE d [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><d>&x;</d>";
        let content = format!("{OPEN}<text:p>x</text:p>{CLOSE}");
        let bytes = archive(&[
            ("mimetype", MIMETYPE.as_bytes()),
            ("styles.xml", external.as_bytes()),
            ("content.xml", content.as_bytes()),
        ]);
        assert_eq!(problem(&bytes), DocumentProblem::DeclaresDocumentType);
    }

    #[test]
    fn a_part_that_unpacks_to_too_much_is_refused_without_unpacking_it_all() {
        // Tens of megabytes of spaces pack down to a few thousand bytes.
        let filler = vec![b' '; usize::try_from(MAX_MEMBER_BYTES).unwrap() + 4096];
        let bytes = archive(&[("mimetype", MIMETYPE.as_bytes()), ("content.xml", &filler)]);
        assert!(
            bytes.len() < 200_000,
            "the test file is {} bytes",
            bytes.len()
        );
        assert_eq!(problem(&bytes), DocumentProblem::PartTooLarge);
    }

    #[test]
    fn an_archive_of_too_many_members_is_refused() {
        let names: Vec<String> = (0..=MAX_MEMBERS).map(|n| format!("part{n}")).collect();
        let members: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
        assert_eq!(problem(&archive(&members)), DocumentProblem::TooManyMembers);
    }

    #[test]
    fn a_paragraph_longer_than_is_kept_is_refused() {
        let long = "x".repeat(Verbatim::MAX_CHARS + 1);
        assert_eq!(
            problem(&odt(&format!("<text:p>{long}</text:p>"))),
            DocumentProblem::ParagraphTooLong
        );
        // The same length reached through a count of spaces.
        assert_eq!(
            problem(&odt("<text:p>a<text:s text:c=\"4000000000\"/>b</text:p>")),
            DocumentProblem::ParagraphTooLong
        );
        let fits = "x".repeat(Verbatim::MAX_CHARS);
        assert!(read(&odt(&format!("<text:p>{fits}</text:p>"))).is_ok());
    }

    #[test]
    fn names_inside_the_archive_are_never_paths() {
        // Members named to climb out of a folder are only names here:
        // nothing is unpacked to disk, so there is nowhere to climb.
        let content = format!("{OPEN}<text:p>Safe.</text:p>{CLOSE}");
        let bytes = archive(&[
            ("mimetype", MIMETYPE.as_bytes()),
            ("../../escape.txt", b"x"),
            ("/etc/cron.d/job", b"x"),
            ("content.xml", content.as_bytes()),
        ]);
        assert_eq!(read(&bytes).unwrap().paragraphs.len(), 1);
    }

    #[test]
    fn a_refusal_says_nothing_of_what_the_document_holds() {
        let bytes = archive(&[
            ("mimetype", MIMETYPE.as_bytes()),
            ("content.xml", b"<a>my private reading</b>"),
        ]);
        let message = read(&bytes).unwrap_err().to_string();
        assert!(!message.contains("private"), "{message}");
    }

    #[test]
    fn a_missing_file_is_reported_as_such() {
        let missing = Path::new("/no/such/list.odt");
        assert!(matches!(read_file(missing), Err(Error::File { .. })));
    }
}
