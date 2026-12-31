//! Text the owner types or a file supplies, checked once on the way in
//! so that nothing stored is empty, enormous, or able to disguise itself
//! on screen.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Why a value was refused. Reads as the end of a sentence that starts
/// with the name of the field: "The title is empty."
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Empty,
    TooLong {
        max: usize,
    },
    /// A control character, or one that reorders the text around it.
    HiddenCharacter,
    OutOfRange {
        min: i64,
        max: i64,
    },
    /// Not one of a fixed set of words, such as the kinds of work.
    UnknownWord,
    DateFormat,
    PartialDateFormat,
    FirstPublishedFormat,
    NoSuchDate,
    TimeFormat,
    NotAnIsbn,
    IsbnCheckDigit,
    IdentityFormat,
    /// The same thing listed twice where once is all that makes sense.
    Repeated,
    OutsideYearRead,
    BadRuns,
    /// Neither a date nor a year, where either would do.
    FinishedFormat,
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("is empty"),
            Self::TooLong { max } => write!(f, "is longer than {max} characters"),
            Self::HiddenCharacter => f.write_str("holds a character that cannot be shown"),
            Self::OutOfRange { min, max } => write!(f, "must be from {min} to {max}"),
            Self::UnknownWord => f.write_str("is not one of the known choices"),
            Self::DateFormat => f.write_str("must be written as YYYY-MM-DD"),
            Self::PartialDateFormat => {
                f.write_str("must be written as YYYY, YYYY-MM, or YYYY-MM-DD")
            }
            Self::FirstPublishedFormat => {
                f.write_str("must be a year, or years such as 1964-66 or 1943, 1963")
            }
            Self::NoSuchDate => f.write_str("is a date that does not exist"),
            Self::TimeFormat => f.write_str("must be written as YYYY-MM-DDTHH:MM:SSZ"),
            Self::NotAnIsbn => f.write_str("is not an ISBN of 10 or 13 digits"),
            Self::IsbnCheckDigit => f.write_str("has a wrong check digit, so it was mistyped"),
            Self::IdentityFormat => f.write_str("is not a record identity"),
            Self::Repeated => f.write_str("names the same thing twice"),
            Self::OutsideYearRead => f.write_str("is not in the year the work was read"),
            Self::FinishedFormat => f.write_str("must be a date, YYYY-MM-DD, or a year alone"),
            Self::BadRuns => f.write_str("is marked outside the text or out of order"),
        }
    }
}

impl std::error::Error for Why {}

/// A refused value and the field it was meant for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid {
    /// The field as the owner knows it: "title", "year read".
    pub field: &'static str,
    pub why: Why,
}

impl Invalid {
    pub fn new(field: &'static str, why: Why) -> Self {
        Self { field, why }
    }
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "The {} {}.", self.field, self.why)
    }
}

impl std::error::Error for Invalid {}

/// Characters that change the direction or order of the text around
/// them. In a title they could make one name display as another.
fn reorders(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}')
}

/// One line of text: a title, a name, a publisher. Never empty, never
/// longer than [`Line::MAX_CHARS`], no line breaks or other control
/// characters, no space at either end.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Line(String);

impl Line {
    pub const MAX_CHARS: usize = 1000;

    pub fn new(text: &str) -> Result<Self, Why> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Why::Empty);
        }
        if text.chars().count() > Self::MAX_CHARS {
            return Err(Why::TooLong {
                max: Self::MAX_CHARS,
            });
        }
        if text.chars().any(|c| c.is_control() || reorders(c)) {
            return Err(Why::HiddenCharacter);
        }
        Ok(Self(text.to_owned()))
    }

    /// The line, or nothing when a field that may be left out was left
    /// blank.
    pub fn optional(text: &str) -> Result<Option<Self>, Why> {
        if text.trim().is_empty() {
            Ok(None)
        } else {
            Self::new(text).map(Some)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Longer text of the owner's own, such as notes on a reading. May hold
/// line breaks and tabs, nothing else unprintable.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Prose(String);

impl Prose {
    pub const MAX_CHARS: usize = 20_000;

    pub fn new(text: &str) -> Result<Self, Why> {
        let text = text.trim().replace("\r\n", "\n");
        if text.is_empty() {
            return Err(Why::Empty);
        }
        if text.chars().count() > Self::MAX_CHARS {
            return Err(Why::TooLong {
                max: Self::MAX_CHARS,
            });
        }
        if text
            .chars()
            .any(|c| (c.is_control() && c != '\n' && c != '\t') || reorders(c))
        {
            return Err(Why::HiddenCharacter);
        }
        Ok(Self(text))
    }

    pub fn optional(text: &str) -> Result<Option<Self>, Why> {
        if text.trim().is_empty() {
            Ok(None)
        } else {
            Self::new(text).map(Some)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

macro_rules! text_conversions {
    ($name:ident) => {
        impl TryFrom<String> for $name {
            type Error = Why;

            fn try_from(text: String) -> Result<Self, Why> {
                let checked = Self::new(&text)?;
                // A data file must hold the text exactly as it would be
                // stored, or exporting it again would not give it back.
                if checked.0 == text {
                    Ok(checked)
                } else {
                    Err(Why::HiddenCharacter)
                }
            }
        }

        impl From<$name> for String {
            fn from(text: $name) -> String {
                text.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

text_conversions!(Line);
text_conversions!(Prose);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_trimmed_and_kept() {
        assert_eq!(
            Line::new("  The Salt Road ").unwrap().as_str(),
            "The Salt Road"
        );
        assert_eq!(
            Line::new("Œuvres complètes").unwrap().as_str(),
            "Œuvres complètes"
        );
    }

    #[test]
    fn a_line_is_refused_when_empty_long_or_disguised() {
        assert_eq!(Line::new("   "), Err(Why::Empty));
        assert_eq!(
            Line::new(&"x".repeat(Line::MAX_CHARS + 1)),
            Err(Why::TooLong { max: 1000 })
        );
        assert!(Line::new(&"é".repeat(Line::MAX_CHARS)).is_ok());
        for bad in [
            "a\nb",
            "a\tb",
            "a\u{0}b",
            "a\u{1b}[31mb",
            "evil\u{202E}txt.exe",
        ] {
            assert_eq!(Line::new(bad), Err(Why::HiddenCharacter), "{bad:?}");
        }
    }

    #[test]
    fn a_blank_optional_field_is_nothing() {
        assert_eq!(Line::optional(" "), Ok(None));
        assert_eq!(Line::optional("x").unwrap().unwrap().as_str(), "x");
        assert_eq!(Prose::optional(""), Ok(None));
    }

    #[test]
    fn prose_keeps_its_line_breaks() {
        let notes = Prose::new("First.\r\n\r\nSecond,\tindented.\n").unwrap();
        assert_eq!(notes.as_str(), "First.\n\nSecond,\tindented.");
        assert_eq!(Prose::new("a\u{7}b"), Err(Why::HiddenCharacter));
        assert_eq!(
            Prose::new(&"x".repeat(Prose::MAX_CHARS + 1)),
            Err(Why::TooLong { max: 20_000 })
        );
    }

    #[test]
    fn text_from_a_file_must_already_be_clean() {
        assert!(serde_json::from_str::<Line>("\"Harbor\"").is_ok());
        assert!(serde_json::from_str::<Line>("\" Harbor\"").is_err());
        assert!(serde_json::from_str::<Line>("\"\"").is_err());
        assert!(serde_json::from_str::<Line>("\"a\\nb\"").is_err());
        assert!(serde_json::from_str::<Prose>("\"a\\nb\"").is_ok());
        assert!(serde_json::from_str::<Prose>("\"a\\r\\nb\"").is_err());
        assert_eq!(
            serde_json::to_string(&Line::new("Harbor").unwrap()).unwrap(),
            "\"Harbor\""
        );
    }

    #[test]
    fn a_refusal_reads_as_a_sentence() {
        let refused = Invalid::new("title", Why::TooLong { max: 1000 });
        assert_eq!(
            refused.to_string(),
            "The title is longer than 1000 characters."
        );
    }
}
