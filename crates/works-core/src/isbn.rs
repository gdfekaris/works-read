//! International Standard Book Numbers.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::text::Why;

/// A book's ISBN in its 13-digit form, check digit verified.
///
/// The older 10-digit form is accepted and converted, so the same
/// edition is always stored the same way and duplicates can be found.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Isbn13(String);

impl Isbn13 {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The check digit that completes twelve ISBN-13 digits.
fn check_digit_13(first_twelve: &[u8]) -> u8 {
    let sum: u32 = first_twelve
        .iter()
        .enumerate()
        .map(|(i, d)| u32::from(*d) * if i % 2 == 0 { 1 } else { 3 })
        .sum();
    // Always 0 to 9, so the conversion cannot fail.
    u8::try_from((10 - sum % 10) % 10).unwrap_or(0)
}

impl FromStr for Isbn13 {
    type Err = Why;

    /// Reads an ISBN as printed: 10 or 13 digits, with or without
    /// hyphens or spaces between the groups.
    fn from_str(s: &str) -> Result<Self, Why> {
        let mut digits: Vec<u8> = Vec::with_capacity(13);
        for c in s.trim().chars() {
            match c {
                '-' | ' ' => {}
                '0'..='9' => digits.push(c as u8 - b'0'),
                // Ten stands in as the last character of an ISBN-10.
                'X' | 'x' => digits.push(10),
                _ => return Err(Why::NotAnIsbn),
            }
            if digits.len() > 13 {
                return Err(Why::NotAnIsbn);
            }
        }
        let thirteen = match digits.len() {
            10 => {
                if digits[..9].contains(&10) {
                    return Err(Why::NotAnIsbn);
                }
                let sum: u32 = digits
                    .iter()
                    .zip((1..=10u32).rev())
                    .map(|(d, weight)| u32::from(*d) * weight)
                    .sum();
                if !sum.is_multiple_of(11) {
                    return Err(Why::IsbnCheckDigit);
                }
                let mut long = vec![9, 7, 8];
                long.extend_from_slice(&digits[..9]);
                long.push(check_digit_13(&long));
                long
            }
            13 => {
                if digits.contains(&10) || digits[..2] != [9, 7] || !matches!(digits[2], 8 | 9) {
                    return Err(Why::NotAnIsbn);
                }
                if check_digit_13(&digits[..12]) != digits[12] {
                    return Err(Why::IsbnCheckDigit);
                }
                digits
            }
            _ => return Err(Why::NotAnIsbn),
        };
        Ok(Self(
            thirteen.iter().map(|d| char::from(b'0' + d)).collect(),
        ))
    }
}

impl TryFrom<String> for Isbn13 {
    type Error = Why;

    /// A stored ISBN must already be in its stored form: 13 digits and
    /// nothing else.
    fn try_from(text: String) -> Result<Self, Why> {
        let isbn: Self = text.parse()?;
        if isbn.0 == text {
            Ok(isbn)
        } else {
            Err(Why::NotAnIsbn)
        }
    }
}

impl From<Isbn13> for String {
    fn from(isbn: Isbn13) -> String {
        isbn.0
    }
}

impl fmt::Display for Isbn13 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isbn(s: &str) -> Result<String, Why> {
        s.parse::<Isbn13>().map(String::from)
    }

    #[test]
    fn reads_thirteen_digits_however_they_are_grouped() {
        // 978-0-306-40615-7 is the standard's own worked example.
        for s in ["9780306406157", "978-0-306-40615-7", " 978 0 306 40615 7 "] {
            assert_eq!(isbn(s).as_deref(), Ok("9780306406157"), "{s:?}");
        }
        assert_eq!(isbn("979-10-90636-07-1").as_deref(), Ok("9791090636071"));
    }

    #[test]
    fn converts_the_ten_digit_form() {
        assert_eq!(isbn("0-306-40615-2").as_deref(), Ok("9780306406157"));
        // An X check digit, in either case.
        assert_eq!(isbn("080442957X").as_deref(), Ok("9780804429573"));
        assert_eq!(isbn("0-8044-2957-x").as_deref(), Ok("9780804429573"));
    }

    #[test]
    fn a_mistyped_digit_is_caught() {
        assert_eq!(isbn("9780306406158"), Err(Why::IsbnCheckDigit));
        assert_eq!(isbn("9780306406517"), Err(Why::IsbnCheckDigit));
        assert_eq!(isbn("0306406153"), Err(Why::IsbnCheckDigit));
    }

    #[test]
    fn other_text_is_not_an_isbn() {
        for s in [
            "",
            "12345",
            "97803064061570",
            "978030640615X",
            "0X06406152",
            "9770306406150",
            "1230306406157",
            "978-0-306-40615-７",
            "ISBN 9780306406157",
        ] {
            assert_eq!(isbn(s), Err(Why::NotAnIsbn), "{s:?}");
        }
    }

    #[test]
    fn a_file_must_hold_the_stored_form() {
        assert!(serde_json::from_str::<Isbn13>("\"9780306406157\"").is_ok());
        assert!(serde_json::from_str::<Isbn13>("\"978-0-306-40615-7\"").is_err());
        assert!(serde_json::from_str::<Isbn13>("\"0306406152\"").is_err());
    }
}
