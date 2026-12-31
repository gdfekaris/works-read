//! Where the app keeps its files. The folder is handed in by whoever
//! starts the core, the app or the command line, so that nothing here
//! asks the system where things live and tests can use a folder of
//! their own.

use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::Error;

/// The app's data folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataDir(PathBuf);

impl DataDir {
    /// The data folder at `path`, made if it is missing and closed to
    /// every account but the owner's, since the reading list is private.
    pub fn open(path: &Path) -> Result<Self, Error> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
            .map_err(|e| Error::file("make its data folder", path, e))?;
        // The folder may already have been there with wider access.
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| Error::file("protect its data folder", path, e))?;
        Ok(Self(path.to_owned()))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// The reading list itself.
    pub fn database(&self) -> PathBuf {
        self.0.join("works-read.sqlite")
    }

    /// The folder of automatic backups.
    pub fn backups(&self) -> PathBuf {
        self.0.join("backups")
    }

    /// The API key, encrypted under the owner's passphrase, if they
    /// chose to save it.
    pub fn key_file(&self) -> PathBuf {
        self.0.join("api-key")
    }

    /// The folder the log and its older parts are kept in.
    pub fn logs(&self) -> PathBuf {
        self.0.join("logs")
    }
}

/// Writes a file of the owner's that must not exist yet, readable by
/// the owner alone. Nothing already at `path` is ever replaced, not
/// even through a link put there.
pub fn write_new(path: &Path, contents: &[u8]) -> Result<(), Error> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let write = || -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        file.write_all(contents)?;
        file.sync_all()
    };
    write().map_err(|e| Error::file("write the file", path, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::tests::temp_dir;

    #[test]
    fn makes_the_folder_for_the_owner_only() {
        let root = temp_dir("paths-new");
        let dir = DataDir::open(&root.join("a/b")).unwrap();
        let mode = std::fs::metadata(dir.path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        assert_eq!(dir.database(), root.join("a/b/works-read.sqlite"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn closes_a_folder_that_was_open_to_others() {
        let root = temp_dir("paths-existing");
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        DataDir::open(&root).unwrap();
        let mode = std::fs::metadata(&root).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_new_file_is_the_owners_alone_and_replaces_nothing() {
        let root = temp_dir("paths-write-new");
        let path = root.join("report.html");
        write_new(&path, b"first").unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(write_new(&path, b"second").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        // A link in the file's place is not written through.
        let link = root.join("link.html");
        std::os::unix::fs::symlink(root.join("elsewhere.html"), &link).unwrap();
        assert!(write_new(&link, b"x").is_err());
        assert!(!root.join("elsewhere.html").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
