//! The fixed sets of words a record can carry: what kind of work it is,
//! what form it was read in, who did what on it.
//!
//! Each word is stored in the database and written to data files exactly
//! as spelled here, so a spelling, once real data uses it, is permanent.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::text::Why;

macro_rules! words {
    (
        $(#[$meta:meta])*
        $name:ident { $($variant:ident => $word:literal),+ $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            /// Every choice, in the order the app lists them.
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            /// The word as stored.
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $word),+
                }
            }
        }

        impl std::str::FromStr for $name {
            type Err = Why;

            fn from_str(word: &str) -> Result<Self, Why> {
                match word {
                    $($word => Ok(Self::$variant),)+
                    _ => Err(Why::UnknownWord),
                }
            }
        }

        impl TryFrom<String> for $name {
            type Error = Why;

            fn try_from(word: String) -> Result<Self, Why> {
                word.parse()
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> String {
                value.as_str().to_owned()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

words! {
    /// What kind of thing a work is. Statistics count each kind apart.
    WorkType {
        Book => "book",
        Article => "article",
        Essay => "essay",
        Story => "story",
        Poem => "poem",
        Film => "film",
        Performance => "performance",
        Television => "television",
        Recording => "recording",
        Web => "web",
        Other => "other",
    }
}

words! {
    /// The form a book was read in.
    Format {
        Print => "print",
        Ebook => "ebook",
        Audiobook => "audiobook",
    }
}

words! {
    /// What a person did on a work.
    Role {
        Author => "author",
        // Whoever wrote the book that a piece by someone else is in.
        BookAuthor => "book_author",
        Editor => "editor",
        Translator => "translator",
        Illustrator => "illustrator",
        Narrator => "narrator",
        Introduction => "introduction",
        Foreword => "foreword",
        Afterword => "afterword",
        Director => "director",
        Performer => "performer",
        // The makers of a comic, each credited for a part of it.
        Writer => "writer",
        Artist => "artist",
        Penciller => "penciller",
        Inker => "inker",
        Colorist => "colorist",
        Letterer => "letterer",
    }
}

words! {
    /// Where a soft fact about a work came from, so that a guess is
    /// never mistaken for something the owner entered.
    AttributeSource {
        Owner => "owner",
        Catalog => "catalog",
        Model => "model",
    }
}

words! {
    /// What became of one entry of the old document on import.
    LegacyStatus {
        Parsed => "parsed",
        NeedsReview => "needs_review",
        Skipped => "skipped",
    }
}

/// The owner's rating of one reading, 1 to 5.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Rating(u8);

impl Rating {
    pub fn new(stars: i64) -> Result<Self, Why> {
        match u8::try_from(stars) {
            Ok(n) if (1..=5).contains(&n) => Ok(Self(n)),
            _ => Err(Why::OutOfRange { min: 1, max: 5 }),
        }
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Rating {
    type Error = Why;

    fn try_from(stars: u8) -> Result<Self, Why> {
        Self::new(i64::from(stars))
    }
}

impl From<Rating> for u8 {
    fn from(rating: Rating) -> u8 {
        rating.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_reads_back_as_itself() {
        for kind in WorkType::ALL {
            assert_eq!(kind.as_str().parse::<WorkType>(), Ok(*kind));
        }
        for role in Role::ALL {
            assert_eq!(role.as_str().parse::<Role>(), Ok(*role));
        }
        assert_eq!(WorkType::ALL.len(), 11);
        assert_eq!(Format::ALL.len(), 3);
        assert_eq!(Role::ALL.len(), 17);
    }

    #[test]
    fn unknown_and_miscased_words_are_refused() {
        assert_eq!("Book".parse::<WorkType>(), Err(Why::UnknownWord));
        assert_eq!("".parse::<Format>(), Err(Why::UnknownWord));
        assert_eq!(
            "needs review".parse::<LegacyStatus>(),
            Err(Why::UnknownWord)
        );
        assert!(serde_json::from_str::<Role>("\"ghostwriter\"").is_err());
        assert_eq!(
            serde_json::to_string(&Role::Translator).unwrap(),
            "\"translator\""
        );
    }

    #[test]
    fn ratings_run_from_one_to_five() {
        assert!(Rating::new(0).is_err());
        assert!(Rating::new(6).is_err());
        assert!(Rating::new(-1).is_err());
        assert_eq!(Rating::new(5).unwrap().get(), 5);
        assert!(serde_json::from_str::<Rating>("9").is_err());
    }
}
