//! The identities records keep for life.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::text::Why;

/// A record's permanent identity: a random UUID, given once when the
/// record is made. It is what ties a record in an exported file to the
/// same record after import, where the database's own row numbers may
/// differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Uid(uuid::Uuid);

impl Uid {
    /// A new identity, from the system's random source.
    pub fn random() -> Self {
        Self(uuid::Uuid::new_v4())
    }
}

impl FromStr for Uid {
    type Err = Why;

    fn from_str(s: &str) -> Result<Self, Why> {
        let parsed = uuid::Uuid::try_parse(s).map_err(|_| Why::IdentityFormat)?;
        // The parser also takes braces, upper case, and no hyphens. One
        // identity must have one spelling, or two spellings of it could
        // sit in a file as if they were two records.
        if parsed.is_nil() || parsed.hyphenated().to_string() != s {
            return Err(Why::IdentityFormat);
        }
        Ok(Self(parsed))
    }
}

impl TryFrom<String> for Uid {
    type Error = Why;

    fn try_from(text: String) -> Result<Self, Why> {
        text.parse()
    }
}

impl From<Uid> for String {
    fn from(uid: Uid) -> String {
        uid.to_string()
    }
}

impl fmt::Display for Uid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.hyphenated())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_identities_differ_and_read_back() {
        let (a, b) = (Uid::random(), Uid::random());
        assert_ne!(a, b);
        assert_eq!(a.to_string().len(), 36);
        assert_eq!(a.to_string().parse::<Uid>(), Ok(a));
    }

    #[test]
    fn an_identity_has_one_spelling() {
        assert!(
            "3f2b8c1e-5a4d-4e6f-8a9b-0c1d2e3f4a5b"
                .parse::<Uid>()
                .is_ok()
        );
        for s in [
            "",
            "3F2B8C1E-5A4D-4E6F-8A9B-0C1D2E3F4A5B",
            "3f2b8c1e5a4d4e6f8a9b0c1d2e3f4a5b",
            "{3f2b8c1e-5a4d-4e6f-8a9b-0c1d2e3f4a5b}",
            "3f2b8c1e-5a4d-4e6f-8a9b-0c1d2e3f4a5",
            "00000000-0000-0000-0000-000000000000",
            "not-an-identity",
        ] {
            assert_eq!(s.parse::<Uid>(), Err(Why::IdentityFormat), "{s:?}");
        }
    }
}
