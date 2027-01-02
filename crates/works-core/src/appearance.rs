//! Whether the window is light or dark.
//!
//! The owner's choice is the app's one setting, and it is about the
//! window, not the reading list. It is kept in a file of its own that
//! holds a single word, outside the list's folder, so that backups and
//! data files stay about the list alone.

use std::fmt;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::str::FromStr;

use crate::Error;

/// How the window should look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    /// As the desktop is set, and changing when it changes.
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: &'static [Self] = &[Self::System, Self::Light, Self::Dark];

    /// The word kept in the file.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    /// What the choice is called in the window.
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

impl fmt::Display for Appearance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Appearance {
    type Err = ();

    fn from_str(word: &str) -> Result<Self, ()> {
        (Self::ALL.iter().copied())
            .find(|choice| choice.as_str() == word)
            .ok_or(())
    }
}

/// More than any of the words, with room for a line ending.
const MAX_BYTES: u64 = 16;

/// The choice kept at `path`. A file that is missing, unreadable, too
/// long, or holds anything but one of the words means no choice has
/// been made, and the window follows the desktop: how the window looks
/// is never a reason to stop the app.
pub fn read(path: &Path) -> Appearance {
    let mut text = String::new();
    let read = std::fs::File::open(path)
        // One byte past the limit is enough to know it was passed.
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_string(&mut text));
    match read {
        Ok(_) => text.trim().parse().unwrap_or_default(),
        Err(_) => Appearance::default(),
    }
}

/// Keeps the choice at `path`, making its folder if need be. The word
/// is written beside the file and moved into its place, so the file
/// never holds half a word.
pub fn write(path: &Path, choice: Appearance) -> Result<(), Error> {
    use std::io::Write;
    let doing = "remember how the window should look";
    if let Some(folder) = path.parent() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)
            .map_err(|e| Error::file(doing, folder, e))?;
    }
    let beside = path.with_extension("new");
    let write = || -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&beside)?;
        file.write_all(choice.as_str().as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        std::fs::rename(&beside, path)
    };
    write().map_err(|e| Error::file(doing, path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::tests::temp_dir;

    #[test]
    fn a_choice_is_kept_and_read_back() {
        let root = temp_dir("appearance-kept");
        let path = root.join("made/here/appearance");
        assert_eq!(read(&path), Appearance::System);
        for choice in Appearance::ALL {
            write(&path, *choice).unwrap();
            assert_eq!(read(&path), *choice);
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!("{choice}\n")
            );
        }
        // Nothing is left beside it.
        assert_eq!(
            std::fs::read_dir(root.join("made/here")).unwrap().count(),
            1
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn anything_but_one_of_the_words_means_no_choice() {
        let root = temp_dir("appearance-odd");
        let path = root.join("appearance");
        let long = "dark".repeat(1000);
        for text in ["", "Dark", "dark mode", "purple", "\u{0}", long.as_str()] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(read(&path), Appearance::System, "{text:?}");
        }
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert_eq!(read(&path), Appearance::System);
        std::fs::write(&path, "  light \n").unwrap();
        assert_eq!(read(&path), Appearance::Light);
        // A folder where the file should be.
        assert_eq!(read(&root), Appearance::System);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn every_choice_has_its_own_word_and_name() {
        for choice in Appearance::ALL {
            assert_eq!(choice.as_str().parse(), Ok(*choice));
            assert!(!choice.label().is_empty());
        }
        assert_eq!("".parse::<Appearance>(), Err(()));
    }
}
