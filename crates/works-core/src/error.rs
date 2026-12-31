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
    /// SQLite refused something for a reason the app did not foresee.
    Database(rusqlite::Error),
    /// The reading list is open in the app or in another command.
    InUse,
    /// The file is not a works-read reading list.
    NotOurs,
    /// SQLite's own checks found the file damaged.
    Damaged,
    /// The reading list was last written by a newer version of the app.
    /// Opening it with this one could lose what the newer one added.
    NewerDatabase { found: u32, supported: u32 },
    /// A value was refused before anything was written.
    Invalid(crate::Invalid),
    /// The record asked for is not there. Names the kind of record.
    NotFound(&'static str),
    /// The work is in the trash, so nothing can be added to it.
    InTrash,
    /// Another category already has that name.
    NameTaken,
    /// A stored value is one the app would never have written, so the
    /// file was changed by something else. Names the column.
    BadStoredValue { column: &'static str },
    /// A document could not be put together for export.
    ExportFailed,
    /// The document has been imported into this reading list before.
    AlreadyImported,
    /// A document to import was refused. Nothing was changed.
    Document(crate::import::odt::DocumentProblem),
    /// A data file was refused. Nothing was changed.
    DataFile(crate::storage::DataFileProblem),
    /// A backup was written but did not pass its checks, and was
    /// discarded.
    BackupFailed,
    /// The file's tables, indexes, or triggers are not the ones the app
    /// makes, so something else has changed it.
    UnexpectedSchema,
    /// A request to the model was not sent, because with it the month's
    /// spending could pass the owner's ceiling.
    OverCeiling {
        spent: crate::spend::Micros,
        ceiling: crate::spend::Micros,
    },
    /// The monthly ceiling asked for is above the highest allowed.
    CeilingTooHigh,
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
            Self::InUse => {
                Some("Close the other window or wait for the other command, then try again.")
            }
            Self::Damaged => Some("Restore the newest file from the backups folder."),
            Self::NewerDatabase { .. } => {
                Some("Update works-read, then open the reading list again.")
            }
            Self::UnexpectedSchema => Some(
                "Restore the newest file from the backups folder, or export from a copy you trust.",
            ),
            Self::BackupFailed => Some("Check the disk for errors and free space, then try again."),
            Self::InTrash => Some("Take the work out of the trash first."),
            Self::NameTaken => {
                Some("Choose another name, or file the works under the existing category.")
            }
            Self::BadStoredValue { .. } => Some("Restore the newest file from the backups folder."),
            Self::OverCeiling { .. } => {
                Some("Raise the monthly ceiling, or add the entry by typing it.")
            }
            Self::CeilingTooHigh => Some("Choose a ceiling of 1,000 dollars or less."),
            Self::Database(_)
            | Self::NotOurs
            | Self::Invalid(_)
            | Self::NotFound(_)
            | Self::AlreadyImported
            | Self::ExportFailed
            | Self::Document(_)
            | Self::DataFile(_) => None,
        }
    }
}

impl From<crate::Invalid> for Error {
    fn from(refused: crate::Invalid) -> Self {
        Self::Invalid(refused)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode;
        match e.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::InUse,
            Some(ErrorCode::NotADatabase) => Self::NotOurs,
            Some(ErrorCode::DatabaseCorrupt) => Self::Damaged,
            _ => Self::Database(e),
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
            Self::Database(e) => write!(f, "The database reported a problem: {e}."),
            Self::InUse => f.write_str("The reading list is already open somewhere else."),
            Self::NotOurs => f.write_str("That file is not a works-read reading list."),
            Self::Damaged => f.write_str("The reading list's file is damaged."),
            Self::NewerDatabase { found, supported } => write!(
                f,
                "The reading list was written by a newer works-read (its format is version {found}; this app knows up to {supported})."
            ),
            Self::Invalid(refused) => refused.fmt(f),
            Self::DataFile(problem) => problem.fmt(f),
            Self::Document(problem) => problem.fmt(f),
            Self::ExportFailed => f.write_str("The document could not be put together."),
            Self::AlreadyImported => {
                f.write_str("That document has already been imported into this reading list.")
            }
            Self::NotFound(what) => write!(f, "That {what} is no longer on the reading list."),
            Self::InTrash => f.write_str("That work is in the trash."),
            Self::NameTaken => f.write_str("Another category already has that name."),
            Self::BadStoredValue { column } => write!(
                f,
                "The reading list's file holds a value the app did not write (in \"{column}\")."
            ),
            Self::BackupFailed => f.write_str(
                "A backup of the reading list did not pass its checks, so it was not kept.",
            ),
            Self::UnexpectedSchema => f.write_str(
                "The reading list's file has been changed by something other than works-read, so the app will not open it.",
            ),
            Self::OverCeiling { spent, ceiling } => write!(
                f,
                "Nothing was sent: this month's requests have cost up to {spent}, and one more could pass your ceiling of {ceiling}."
            ),
            Self::CeilingTooHigh => f.write_str("That ceiling is higher than the app allows."),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File { source, .. } => Some(source),
            Self::Database(e) => Some(e),
            Self::Invalid(refused) => Some(refused),
            Self::InUse
            | Self::NotOurs
            | Self::Damaged
            | Self::BackupFailed
            | Self::NotFound(_)
            | Self::DataFile(_)
            | Self::Document(_)
            | Self::AlreadyImported
            | Self::ExportFailed
            | Self::InTrash
            | Self::NameTaken
            | Self::BadStoredValue { .. }
            | Self::NewerDatabase { .. }
            | Self::OverCeiling { .. }
            | Self::CeilingTooHigh
            | Self::UnexpectedSchema => None,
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
