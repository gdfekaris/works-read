//! A citation as data: stretches of text, each italic or not.
//!
//! Italics are part of what a citation says (they mark the title), so
//! a citation is not a plain string. Each way of showing one, as plain
//! text, Markdown, or HTML, is a renderer here, and every renderer
//! treats the text as text: nothing a title contains can become markup.

/// One stretch of a citation in a single style.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub italic: bool,
}

/// A finished citation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Citation {
    spans: Vec<Span>,
}

impl Citation {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds text in the upright style.
    pub fn push(&mut self, text: &str) {
        self.add(text, false);
    }

    /// Adds text in italics.
    pub fn push_italic(&mut self, text: &str) {
        self.add(text, true);
    }

    /// Adds another citation's spans to the end of this one.
    pub fn append(&mut self, other: &Citation) {
        for span in &other.spans {
            self.add(&span.text, span.italic);
        }
    }

    fn add(&mut self, text: &str, italic: bool) {
        if text.is_empty() {
            return;
        }
        // Neighbours in one style are one span, so that two citations
        // that read the same are equal.
        match self.spans.last_mut() {
            Some(last) if last.italic == italic => last.text.push_str(text),
            _ => self.spans.push(Span {
                text: text.to_owned(),
                italic,
            }),
        }
    }

    pub fn spans(&self) -> &[Span] {
        &self.spans
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// The last character, whatever its style.
    pub fn last_char(&self) -> Option<char> {
        self.spans.last().and_then(|span| span.text.chars().last())
    }

    /// Reads text in which asterisks mark italics, `*Like This*`. It is
    /// the one notation the app reads from stored text, for a citation
    /// the owner types by hand, and there is nothing more to it: no
    /// nesting, no escapes, no other marks. An asterisk with no partner
    /// is an asterisk.
    pub fn from_marked(text: &str) -> Self {
        let mut citation = Self::new();
        let mut rest = text;
        while let Some(open) = rest.find('*') {
            let after = &rest[open + 1..];
            match after.find('*') {
                // Two in a row mark nothing.
                Some(0) => {
                    citation.push(&rest[..open + 2]);
                    rest = &after[1..];
                }
                Some(close) => {
                    citation.push(&rest[..open]);
                    citation.push_italic(&after[..close]);
                    rest = &after[close + 1..];
                }
                None => break,
            }
        }
        citation.push(rest);
        citation
    }

    /// The citation in the notation [`Citation::from_marked`] reads.
    pub fn marked(&self) -> String {
        self.render(|text| text.to_owned(), "*", "*")
    }

    /// The words alone, with no sign of the italics.
    pub fn plain(&self) -> String {
        self.spans.iter().map(|span| span.text.as_str()).collect()
    }

    /// Markdown, with italics between asterisks. Every character that
    /// Markdown gives a meaning to is escaped.
    pub fn markdown(&self) -> String {
        let text = self.render(escape_markdown, "*", "*");
        // At the very start of a line a few more characters have a
        // meaning: a heading, a quotation, a list.
        let mut chars = text.chars();
        match chars.next() {
            Some(first @ ('#' | '>' | '+' | '-' | '=')) => format!("\\{first}{}", chars.as_str()),
            Some(first) if first.is_ascii_digit() => {
                let digits = text.chars().take_while(char::is_ascii_digit).count();
                match text[digits..].chars().next() {
                    Some(mark @ ('.' | ')')) => {
                        format!("{}\\{mark}{}", &text[..digits], &text[digits + 1..])
                    }
                    _ => text,
                }
            }
            _ => text,
        }
    }

    /// HTML, with italics in `<i>` elements and everything else as
    /// text.
    pub fn html(&self) -> String {
        self.render(escape_html, "<i>", "</i>")
    }

    /// Pango markup, for a label in the window: italics in `<i>`, and
    /// every character Pango's markup gives a meaning to written as
    /// an entity. This is the only place the app makes markup from
    /// data.
    pub fn pango(&self) -> String {
        // Pango's markup reads the same five characters as HTML does.
        self.render(escape_html, "<i>", "</i>")
    }

    fn render(&self, escape: impl Fn(&str) -> String, open: &str, close: &str) -> String {
        let mut out = String::new();
        for span in &self.spans {
            if !span.italic {
                out.push_str(&escape(&span.text));
                continue;
            }
            // Marks of emphasis must touch the words they hold, so any
            // space at an edge of an italic stretch goes outside them.
            let inner = span.text.trim();
            if inner.is_empty() {
                out.push_str(&escape(&span.text));
                continue;
            }
            let start = span.text.len() - span.text.trim_start().len();
            out.push_str(&span.text[..start]);
            out.push_str(open);
            out.push_str(&escape(inner));
            out.push_str(close);
            out.push_str(&span.text[start + inner.len()..]);
        }
        out
    }
}

/// Several citations as the clipboard holds them for a word processor:
/// HTML, one paragraph each, with a hanging indent and real italics.
pub fn clipboard_html(citations: &[Citation]) -> String {
    let mut out = String::from("<meta charset=\"utf-8\">");
    for citation in citations {
        out.push_str("<p style=\"margin-left:0.5in;text-indent:-0.5in\">");
        out.push_str(&citation.html());
        out.push_str("</p>");
    }
    out
}

/// Several citations as plain text, one to a line.
pub fn clipboard_text(citations: &[Citation]) -> String {
    citations
        .iter()
        .map(Citation::plain)
        .collect::<Vec<_>>()
        .join("\n")
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn escape_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '&' | '~' | '|' | '!' | '#'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(text: &str) -> Citation {
        Citation::from_marked(text)
    }

    #[test]
    fn neighbours_in_one_style_are_one_span() {
        let mut built = Citation::new();
        built.push("Okafor, ");
        built.push("Ada. ");
        built.push("");
        built.push_italic("The Salt ");
        built.push_italic("Road");
        built.push(".");
        assert_eq!(built.spans().len(), 3);
        assert_eq!(built, marked("Okafor, Ada. *The Salt Road*."));
        assert_eq!(built.last_char(), Some('.'));
        assert_eq!(Citation::new().last_char(), None);
        assert!(Citation::new().is_empty());
    }

    #[test]
    fn asterisks_mark_italics_and_nothing_else_does() {
        let c = marked("Varga, Ilse. *Winter Arithmetic*. Trans. Tom Hale. Print.");
        assert_eq!(c.spans().len(), 3);
        assert!(c.spans()[1].italic);
        assert_eq!(c.spans()[1].text, "Winter Arithmetic");
        assert_eq!(
            c.plain(),
            "Varga, Ilse. Winter Arithmetic. Trans. Tom Hale. Print."
        );
        // Two titles.
        let c = marked("*One*. Rev. of *Two*.");
        assert_eq!(c.spans().iter().filter(|s| s.italic).count(), 2);
        // Other notations are only text.
        let c = marked("_Not_ <i>italic</i> **nor** \\*this\\*");
        assert_eq!(c.plain(), "_Not_ <i>italic</i> **nor** \\this\\");
    }

    #[test]
    fn an_asterisk_without_a_partner_is_an_asterisk() {
        for text in ["5 * 3", "*", "a*", "*a", "**", "a ** b", ""] {
            let c = marked(text);
            assert!(c.spans().iter().all(|s| !s.italic), "{text:?}");
            assert_eq!(c.plain(), text, "{text:?}");
        }
        let c = marked("*One* and a stray * mark");
        assert_eq!(c.plain(), "One and a stray * mark");
        assert_eq!(c.spans().iter().filter(|s| s.italic).count(), 1);
    }

    #[test]
    fn marked_text_reads_back_as_the_same_citation() {
        for text in [
            "Okafor, Ada. *The Salt Road: A Novel*. Boston: Harbor, 2019. Print.",
            "*Low Tide*. Dir. Ben Reyes. Harbor, 2010. Film.",
            "No italics at all.",
            "",
        ] {
            assert_eq!(marked(text).marked(), text);
            assert_eq!(marked(&marked(text).marked()), marked(text));
        }
    }

    #[test]
    fn html_shows_data_as_text() {
        let mut c = Citation::new();
        c.push("Okafor & Reyes <ed>. ");
        c.push_italic("</i><script>alert('x')</script> \"Tide\"");
        c.push(". <b>Print</b>.");
        assert_eq!(
            c.html(),
            "Okafor &amp; Reyes &lt;ed&gt;. <i>&lt;/i&gt;&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt; &quot;Tide&quot;</i>. &lt;b&gt;Print&lt;/b&gt;."
        );
        // The only elements are the ones the renderer wrote itself.
        let stripped = c.html().replace("<i>", "").replace("</i>", "");
        assert!(!stripped.contains('<') && !stripped.contains('>'));
        // An entity in the data stays what was typed.
        assert_eq!(marked("AT&amp;T").html(), "AT&amp;amp;T");
    }

    #[test]
    fn markdown_shows_data_as_text() {
        let mut c = Citation::new();
        c.push("Okafor_Ada [x](http://e.x) `code` ");
        c.push_italic("5 * 3 <b> ~~no~~");
        c.push(" & more \\ ![img](u) #tag | end");
        assert_eq!(
            c.markdown(),
            "Okafor\\_Ada \\[x\\](http://e.x) \\`code\\` *5 \\* 3 \\<b\\> \\~\\~no\\~\\~* \\& more \\\\ \\!\\[img\\](u) \\#tag \\| end"
        );
    }

    #[test]
    fn markdown_at_the_start_of_a_line_is_not_a_heading_or_a_list() {
        assert_eq!(marked("---. *Low Tide*.").markdown(), "\\---. *Low Tide*.");
        assert_eq!(marked("1984. Print.").markdown(), "1984\\. Print.");
        assert_eq!(marked("12) twelve").markdown(), "12\\) twelve");
        assert_eq!(marked("1984 was a year").markdown(), "1984 was a year");
        assert_eq!(marked("> quoted").markdown(), "\\> quoted");
        assert_eq!(marked("+ plus").markdown(), "\\+ plus");
        assert_eq!(marked("*1984*. Print.").markdown(), "*1984*. Print.");
    }

    #[test]
    fn emphasis_marks_touch_the_words_they_hold() {
        let mut c = Citation::new();
        c.push("A.");
        c.push_italic(" Title ");
        c.push("B.");
        assert_eq!(c.markdown(), "A. *Title* B.");
        assert_eq!(c.html(), "A. <i>Title</i> B.");
        assert_eq!(c.plain(), "A. Title B.");
        // A stretch of nothing but space is left unmarked.
        let mut c = Citation::new();
        c.push("A");
        c.push_italic(" ");
        c.push("B");
        assert_eq!(c.markdown(), "A B");
        assert_eq!(c.html(), "A B");
    }

    #[test]
    fn text_in_any_script_passes_through_whole() {
        let c = marked("Ōe, Kenzaburō. *個人的な体験*. Œuvres — “quoted” café.");
        assert_eq!(
            c.plain(),
            "Ōe, Kenzaburō. 個人的な体験. Œuvres — “quoted” café."
        );
        assert_eq!(
            c.html(),
            "Ōe, Kenzaburō. <i>個人的な体験</i>. Œuvres — “quoted” café."
        );
        assert_eq!(
            c.markdown(),
            "Ōe, Kenzaburō. *個人的な体験*. Œuvres — “quoted” café."
        );
    }

    #[test]
    fn pango_markup_shows_data_as_text() {
        let mut c = Citation::new();
        c.push("Okafor & Reyes <span foreground=\"red\">. ");
        c.push_italic("</i><b>Tide</b> 'n' \"Time\"");
        c.push(". <tt>Print</tt>. &amp; &#x41;");
        let markup = c.pango();
        assert_eq!(
            markup,
            "Okafor &amp; Reyes &lt;span foreground=&quot;red&quot;&gt;. <i>&lt;/i&gt;&lt;b&gt;Tide&lt;/b&gt; &#39;n&#39; &quot;Time&quot;</i>. &lt;tt&gt;Print&lt;/tt&gt;. &amp;amp; &amp;#x41;"
        );
        // Taking away the two tags the renderer writes leaves no tag
        // and no bare ampersand: nothing in the data is markup.
        let rest = markup.replace("<i>", "").replace("</i>", "");
        assert!(!rest.contains('<') && !rest.contains('>'));
        for (at, _) in rest.match_indices('&') {
            let entity = &rest[at..];
            assert!(
                ["&amp;", "&lt;", "&gt;", "&quot;", "&#39;"]
                    .iter()
                    .any(|known| entity.starts_with(known)),
                "{entity}"
            );
        }
        assert_eq!(marked("Plain. *Title*.").pango(), "Plain. <i>Title</i>.");
    }

    #[test]
    fn the_clipboard_gets_a_paragraph_for_each_citation() {
        let citations = [
            marked("Okafor, Ada. *The Salt Road*. Print."),
            marked("Reyes, Ben. *<b>Low</b> & Tide*. Print."),
        ];
        assert_eq!(
            clipboard_text(&citations),
            "Okafor, Ada. The Salt Road. Print.\nReyes, Ben. <b>Low</b> & Tide. Print."
        );
        let html = clipboard_html(&citations);
        assert_eq!(html.matches("<p style=").count(), 2);
        assert!(html.contains("<i>The Salt Road</i>"));
        assert!(html.contains("<i>&lt;b&gt;Low&lt;/b&gt; &amp; Tide</i>"));
        assert!(!html.contains("<b>"));
        assert_eq!(clipboard_text(&[]), "");
    }
}
