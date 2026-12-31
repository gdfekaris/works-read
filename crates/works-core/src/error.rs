//! What can go wrong, said in words the owner can act on.

use std::fmt;
use std::path::{Path, PathBuf};

/// A failure anywhere in the core. Its `Display` text is written for the
/// owner, not for a developer, and never holds a key or a passphrase.
#[derive(Debug)]
pub enum Error {
    /// A file or folder could not be read, made, or changed.
    File {
        /// What the app was doing, completing "The app could not ...".
        doing: &'static str,
        path: PathBuf,
        source: std::io::Error,
    },
}

impl Error {
    pub(crate) fn file(doing: &'static str, path: &Path, source: std::io::Error) -> Self {
        Self::File {
            doing,
            path: path.to_owned(),
            source,
        }
    }

    /// What the owner can try, when there is something to try.
    pub fn next_step(&self) -> Option<&'static str> {
        use std::io::ErrorKind;
        match self {
            Self::File { source, .. } => match source.kind() {
                ErrorKind::PermissionDenied => {
                    Some("Check that your user account may read and change that folder.")
                }
                ErrorKind::StorageFull => Some("Free some disk space and try again."),
                _ => None,
            },
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File {
                doing,
                path,
                source,
            } => write!(
                f,
                "The app could not {doing} at {}: {source}.",
                path.display()
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File { source, .. } => Some(source),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;

    #[test]
    fn message_names_the_task_and_the_place() {
        let e = Error::file(
            "open the log",
            Path::new("/data/works-read.log"),
            std::io::Error::from(ErrorKind::PermissionDenied),
        );
        let text = e.to_string();
        assert!(text.starts_with("The app could not open the log at /data/works-read.log"));
        assert!(e.next_step().is_some());
    }

    #[test]
    fn no_advice_when_there_is_none_to_give() {
        let e = Error::file(
            "open the log",
            Path::new("/x"),
            std::io::Error::from(ErrorKind::InvalidData),
        );
        assert!(e.next_step().is_none());
    }
}
