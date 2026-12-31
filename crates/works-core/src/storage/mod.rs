//! The reading list on disk: one SQLite file, opened with settings that
//! assume nothing about what the file holds.

use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use rusqlite::config::DbConfig;
use rusqlite::limits::Limit;
use rusqlite::{Connection, OpenFlags};

use crate::Error;
use crate::paths::DataDir;

/// Marks a SQLite file as a works-read reading list ("WKRD"), so the
/// app never touches a database that belongs to something else.
pub const APPLICATION_ID: i32 = 0x574B_5244;

/// The largest single value. The longest text the app stores is a note
/// of a few thousand characters; this stops a damaged or hostile file
/// from making the app allocate huge values.
const MAX_VALUE_BYTES: i32 = 1024 * 1024;
const MAX_SQL_BYTES: i32 = 1024 * 1024;

/// An open reading list.
#[derive(Debug)]
pub struct Database {
    pub(crate) conn: Connection,
}

impl Database {
    /// Opens the reading list in `dir`, making it if it is not there.
    pub fn open(dir: &DataDir) -> Result<Self, Error> {
        let conn = open_file(&dir.database())?;
        Ok(Self { conn })
    }

    /// A new, empty reading list held only in memory.
    pub fn open_in_memory() -> Result<Self, Error> {
        let conn = harden(Connection::open_in_memory()?)?;
        Ok(Self { conn })
    }

    /// Runs SQLite's full check of the file and of every reference
    /// between rows.
    pub fn check(&self) -> Result<(), Error> {
        check(&self.conn)
    }
}

pub(crate) fn check(conn: &Connection) -> Result<(), Error> {
    let verdict: String = conn.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
    let broken_references = conn
        .prepare("PRAGMA foreign_key_check")?
        .query([])?
        .next()?
        .is_some();
    if verdict == "ok" && !broken_references {
        Ok(())
    } else {
        Err(Error::Damaged)
    }
}

/// Opens the database file at `path` for this process alone.
pub(crate) fn open_file(path: &Path) -> Result<Connection, Error> {
    // The bundled SQLite takes any name starting with "file:" as a URI
    // whose query string can change how the file is opened. An absolute
    // path starts with "/" and is always taken literally.
    let path = std::path::absolute(path).map_err(|e| Error::file("find the database", path, e))?;
    // SQLite would create the file readable by other accounts. Made
    // here first, it is the owner's alone from its first byte. Creating
    // fails if anything is already at the path, which is the usual case.
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
    {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(Error::file("make the database", &path, e)),
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let conn = Connection::open_with_flags(&path, flags)?;
    // SQLite has now refused a symbolic link, so this changes the file
    // itself. It closes a database made before this rule, or restored
    // from elsewhere with wider access.
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))
        .map_err(|e| Error::file("protect the database", &path, e))?;
    // rusqlite waits five seconds for a lock by default. Only another
    // copy of the app or the command line can hold one, so say so at
    // once.
    conn.busy_timeout(std::time::Duration::ZERO)?;
    // Hold the file's lock for as long as it is open, so nothing else
    // can write to it meanwhile.
    conn.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
    let conn = harden(conn)?;
    // Takes the lock now rather than at the first write.
    conn.execute_batch("BEGIN EXCLUSIVE; COMMIT;")?;
    Ok(conn)
}

/// Sets up a fresh connection and confirms the file is ours to use.
///
/// The settings follow SQLite's guidance for files that may not be what
/// they seem: <https://sqlite.org/security.html>.
pub(crate) fn harden(conn: Connection) -> Result<Connection, Error> {
    // Defensive mode blocks writes to the schema tables and other
    // features that can corrupt a database from ordinary SQL.
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    // Functions and virtual tables named in a file's own schema may not
    // run with side effects.
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_FTS3_TOKENIZER, false)?;
    // A double-quoted word is a column or table, never a string, so a
    // misspelled name is an error rather than silently a literal.
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DML, false)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DQS_DDL, false)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_ENABLE_FKEY, true)?;

    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, MAX_VALUE_BYTES)?;
    conn.set_limit(Limit::SQLITE_LIMIT_SQL_LENGTH, MAX_SQL_BYTES)?;
    // No other database file can be attached to this connection.
    conn.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;

    conn.pragma_update(None, "cell_size_check", true)?;
    // Temporary tables and sorts stay in memory: files beside the
    // database would be one more copy of the owner's data to protect.
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    conn.pragma_update(None, "mmap_size", 0)?;
    // One file and its journal, each change on disk before it counts.
    // Write-ahead logging gains one user and one process nothing.
    let mode: String = conn.query_row("PRAGMA journal_mode = DELETE", [], |row| row.get(0))?;
    if mode != "delete" && mode != "memory" {
        return Err(Error::Damaged);
    }
    conn.pragma_update(None, "synchronous", "FULL")?;
    // What the owner deletes for good is overwritten, not left in the
    // file's free pages.
    conn.pragma_update(None, "secure_delete", true)?;

    check_ownership(&conn)?;
    Ok(conn)
}

/// Accepts a file that is ours or completely empty; refuses the rest.
fn check_ownership(conn: &Connection) -> Result<(), Error> {
    let app_id: i32 = conn.pragma_query_value(None, "application_id", |row| row.get(0))?;
    if app_id == APPLICATION_ID {
        return Ok(());
    }
    let objects: i64 =
        conn.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))?;
    if app_id == 0 && objects == 0 {
        Ok(())
    } else {
        Err(Error::NotOurs)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::log::tests::temp_dir;

    /// A data folder of the test's own, removed by the test at its end.
    pub(crate) fn temp_data(name: &str) -> DataDir {
        DataDir::open(&temp_dir(name)).unwrap()
    }

    fn setting<T: rusqlite::types::FromSql>(db: &Database, name: &str) -> T {
        db.conn
            .pragma_query_value(None, name, |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn a_new_database_is_the_owners_alone() {
        let dir = temp_data("db-new");
        let db = Database::open(&dir).unwrap();
        db.check().unwrap();
        let mode = std::fs::metadata(dir.database())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        drop(db);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn a_database_open_to_others_is_closed_to_them() {
        let dir = temp_data("db-wide");
        drop(Database::open(&dir).unwrap());
        std::fs::set_permissions(dir.database(), std::fs::Permissions::from_mode(0o644)).unwrap();
        drop(Database::open(&dir).unwrap());
        let mode = std::fs::metadata(dir.database())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn the_safe_settings_are_on() {
        let dir = temp_data("db-settings");
        let db = Database::open(&dir).unwrap();
        assert_eq!(setting::<i64>(&db, "foreign_keys"), 1);
        assert_eq!(setting::<i64>(&db, "trusted_schema"), 0);
        assert_eq!(setting::<String>(&db, "journal_mode"), "delete");
        assert_eq!(setting::<String>(&db, "locking_mode"), "exclusive");
        assert_eq!(setting::<i64>(&db, "synchronous"), 2);
        assert_eq!(setting::<i64>(&db, "secure_delete"), 1);
        assert_eq!(setting::<i64>(&db, "cell_size_check"), 1);
        // Defensive mode: the schema table cannot be written directly.
        db.conn
            .pragma_update(None, "writable_schema", true)
            .unwrap();
        assert!(db.conn.execute("DELETE FROM sqlite_schema", []).is_err());
        // No other file can be attached, and no extension loaded.
        assert!(
            db.conn
                .execute("ATTACH DATABASE ':memory:' AS other", [])
                .is_err()
        );
        assert!(
            db.conn
                .query_row("SELECT load_extension('x')", [], |_| Ok(()))
                .is_err()
        );
        // Double quotes never make a string.
        assert!(
            db.conn
                .query_row("SELECT \"no such column\"", [], |_| Ok(()))
                .is_err()
        );
        drop(db);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn a_second_opening_is_refused_while_the_first_is_open() {
        let dir = temp_data("db-twice");
        let first = Database::open(&dir).unwrap();
        assert!(matches!(Database::open(&dir), Err(Error::InUse)));
        drop(first);
        Database::open(&dir).unwrap();
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn a_file_that_is_not_a_database_is_refused() {
        let dir = temp_data("db-text");
        std::fs::write(dir.database(), "this is a letter, not a database, and long enough to be read as a header at all, which takes one hundred bytes.").unwrap();
        assert!(matches!(Database::open(&dir), Err(Error::NotOurs)));
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn another_applications_database_is_refused() {
        let dir = temp_data("db-foreign");
        {
            let conn = Connection::open(dir.database()).unwrap();
            conn.execute_batch("CREATE TABLE recipes (name TEXT)")
                .unwrap();
        }
        assert!(matches!(Database::open(&dir), Err(Error::NotOurs)));
        {
            let conn = Connection::open(dir.database()).unwrap();
            conn.execute_batch("DROP TABLE recipes; PRAGMA application_id = 12345")
                .unwrap();
        }
        assert!(matches!(Database::open(&dir), Err(Error::NotOurs)));
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn a_link_in_the_databases_place_is_not_followed() {
        let dir = temp_data("db-link");
        let elsewhere = dir.path().join("elsewhere.sqlite");
        drop(Connection::open(&elsewhere).unwrap());
        std::os::unix::fs::symlink(&elsewhere, dir.database()).unwrap();
        assert!(Database::open(&dir).is_err());
        std::fs::remove_dir_all(dir.path()).unwrap();
    }
}
