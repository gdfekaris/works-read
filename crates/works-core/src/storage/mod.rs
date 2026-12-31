//! The reading list on disk: one SQLite file, opened with settings that
//! assume nothing about what the file holds.

use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use rusqlite::config::DbConfig;
use rusqlite::limits::Limit;
use rusqlite::{Connection, OpenFlags};

use crate::paths::DataDir;
use crate::{Error, Timestamp};
use migrate::{MIGRATIONS, Migration};

mod backup;
mod catalog;
#[cfg(test)]
mod crash_tests;
pub mod datafile;
#[cfg(test)]
mod datafile_tests;
mod migrate;
mod records;
#[cfg(test)]
pub(crate) mod records_tests;
mod usage;

pub use backup::BackupOutcome;
pub use datafile::{DataFile, DataFileProblem, Imported};
pub use usage::{MonthSpending, Reserved};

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
    ///
    /// If the file was written by an older version of the app, a copy
    /// of it as it stands goes to the backups folder before anything is
    /// changed.
    pub fn open(dir: &DataDir, now: Timestamp) -> Result<Self, Error> {
        Self::open_with(dir, now, MIGRATIONS)
    }

    /// [`Database::open`] with a schema history of the caller's, so
    /// that an upgrade can be tested before a second step exists.
    pub(crate) fn open_with(
        dir: &DataDir,
        now: Timestamp,
        migrations: &[Migration],
    ) -> Result<Self, Error> {
        let conn = open_file(&dir.database())?;
        let stored = migrate::version(&conn)?;
        if stored > 0 && stored < migrate::latest(migrations) {
            backup::before_upgrade(&conn, dir, stored, now)?;
        }
        Self::prepare(conn, migrations)
    }

    /// A new, empty reading list held only in memory.
    pub fn open_in_memory() -> Result<Self, Error> {
        Self::prepare(harden(Connection::open_in_memory()?)?, MIGRATIONS)
    }

    /// Checks the schema is what this build expects for the version the
    /// file records, upgrades it, and checks again.
    fn prepare(mut conn: Connection, migrations: &[Migration]) -> Result<Self, Error> {
        // Before any upgrade: a trigger slipped into the file would
        // otherwise fire on the upgrade's own statements.
        let stored = migrate::version(&conn)?;
        if let Some(known) = usize::try_from(stored)
            .ok()
            .and_then(|n| migrations.get(..n))
        {
            verify_schema(&conn, known)?;
        }
        migrate::run(&mut conn, migrations)?;
        verify_schema(&conn, migrations)?;
        Ok(Self { conn })
    }

    /// The schema version the reading list is at.
    pub fn schema_version(&self) -> Result<u32, Error> {
        migrate::version(&self.conn)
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

/// One entry of the schema: its type, name, table, and defining SQL.
type SchemaEntry = (String, String, String, Option<String>);

fn read_schema(conn: &Connection) -> Result<Vec<SchemaEntry>, Error> {
    // The sqlite_stat tables hold only the query planner's statistics.
    let mut stmt = conn.prepare(
        "SELECT type, name, tbl_name, sql FROM sqlite_schema
         WHERE name NOT LIKE 'sqlite_stat%'
         ORDER BY type, name",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Refuses a database whose schema differs in any way from the one
/// `migrations` build: an added trigger or view, a loosened rule. Such
/// a file was changed outside the app, and the app's guarantees about
/// what it holds no longer stand.
fn verify_schema(conn: &Connection, migrations: &[Migration]) -> Result<(), Error> {
    let mut reference = harden(Connection::open_in_memory()?)?;
    migrate::run(&mut reference, migrations)?;
    if read_schema(conn)? == read_schema(&reference)? {
        Ok(())
    } else {
        Err(Error::UnexpectedSchema)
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

    /// 30 December 2026, 14:05:09 UTC.
    pub(crate) fn now() -> Timestamp {
        Timestamp::from_unix(1_798_639_509).unwrap()
    }

    fn setting<T: rusqlite::types::FromSql>(db: &Database, name: &str) -> T {
        db.conn
            .pragma_query_value(None, name, |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn a_new_database_is_the_owners_alone() {
        let dir = temp_data("db-new");
        let db = Database::open(&dir, now()).unwrap();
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
        drop(Database::open(&dir, now()).unwrap());
        std::fs::set_permissions(dir.database(), std::fs::Permissions::from_mode(0o644)).unwrap();
        drop(Database::open(&dir, now()).unwrap());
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
        let db = Database::open(&dir, now()).unwrap();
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
    fn a_new_database_has_the_expected_schema() {
        // The schema as one text, kept beside the migrations so that a
        // change to it is seen in review as a change to this file.
        let db = Database::open_in_memory().unwrap();
        let mut text = String::new();
        for (_, _, _, sql) in read_schema(&db.conn).unwrap() {
            if let Some(sql) = sql {
                text.push_str(&sql);
                text.push_str(";\n\n");
            }
        }
        if std::env::var_os("WORKS_WRITE_EXPECTED_SCHEMA").is_some() {
            let path = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/src/storage/expected_schema.sql"
            );
            std::fs::write(path, &text).unwrap();
        }
        assert_eq!(text, include_str!("expected_schema.sql"));
        assert_eq!(db.schema_version().unwrap(), 3);
    }

    #[test]
    fn every_table_is_strict() {
        let db = Database::open_in_memory().unwrap();
        let loose: i64 = db
            .conn
            .query_row(
                "SELECT count(*) FROM pragma_table_list
                 WHERE schema = 'main' AND type = 'table' AND strict = 0
                   AND name NOT LIKE 'sqlite_%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(loose, 0);
    }

    #[test]
    fn the_schema_refuses_what_the_types_refuse() {
        let db = Database::open_in_memory().unwrap();
        let refused = |sql: &str| assert!(db.conn.execute_batch(sql).is_err(), "{sql}");
        db.conn
            .execute_batch(
                "INSERT INTO work (id, uuid, title, created_at, updated_at) VALUES
                 (1, '00000000-0000-4000-8000-000000000001', 'T', 'now', 'now')",
            )
            .unwrap();
        refused("UPDATE work SET work_type = 'scroll'");
        refused("UPDATE work SET format = 'tablet'");
        refused("UPDATE work SET title = ''");
        refused("UPDATE work SET isbn13 = '97803064061'");
        refused("UPDATE work SET isbn13 = '978030640615X'");
        refused("UPDATE work SET original_publication = 'c. 1600'");
        refused("UPDATE work SET publication_date = '5 May 2016'");
        refused("UPDATE work SET publication_date = '2016-5'");
        refused("UPDATE work SET accessed_on = '2016-05'");
        db.conn
            .execute_batch(
                "UPDATE work SET publication_date = '2016-05', accessed_on = '2016-05-06'",
            )
            .unwrap();
        refused("UPDATE work SET page_count = 0");
        refused("UPDATE work SET needs_review = 2");
        refused("UPDATE work SET page_count = 'many'");
        let reading = "INSERT INTO reading (uuid, work_id, year_read, finished_on, rating, created_at, updated_at) VALUES ('00000000-0000-4000-8000-000000000002', ";
        refused(&format!(
            "{reading} 1, 2026, '2025-12-31', NULL, 'now', 'now')"
        ));
        refused(&format!(
            "{reading} 1, 2026, '2026-1-5', NULL, 'now', 'now')"
        ));
        refused(&format!("{reading} 1, 2026, NULL, 6, 'now', 'now')"));
        refused(&format!("{reading} 9, 2026, NULL, NULL, 'now', 'now')"));
        db.conn
            .execute_batch(&format!(
                "{reading} 1, 2026, '2026-12-30', 5, 'now', 'now')"
            ))
            .unwrap();
        refused(
            "INSERT INTO person (uuid, sort_key) VALUES ('00000000-0000-4000-8000-000000000003', 'x')",
        );
        refused(
            "INSERT INTO person (uuid, family_name, literal_name, sort_key) VALUES ('00000000-0000-4000-8000-000000000003', 'A', 'B', 'x')",
        );
        refused(
            "INSERT INTO person (uuid, literal_name, given_names, sort_key) VALUES ('00000000-0000-4000-8000-000000000003', 'A', 'B', 'x')",
        );
    }

    #[test]
    fn a_database_changed_outside_the_app_is_refused() {
        let dir = temp_data("db-tampered");
        drop(Database::open(&dir, now()).unwrap());
        {
            let conn = Connection::open(dir.database()).unwrap();
            conn.execute_batch(
                "CREATE TRIGGER quiet AFTER INSERT ON reading BEGIN
                     DELETE FROM legacy_entry;
                 END",
            )
            .unwrap();
        }
        assert!(matches!(
            Database::open(&dir, now()),
            Err(Error::UnexpectedSchema)
        ));
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn a_database_from_a_newer_app_is_refused() {
        let dir = temp_data("db-newer");
        drop(Database::open(&dir, now()).unwrap());
        {
            let conn = Connection::open(dir.database()).unwrap();
            conn.pragma_update(None, "user_version", 99).unwrap();
        }
        assert!(matches!(
            Database::open(&dir, now()),
            Err(Error::NewerDatabase { found: 99, .. })
        ));
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn a_second_opening_is_refused_while_the_first_is_open() {
        let dir = temp_data("db-twice");
        let first = Database::open(&dir, now()).unwrap();
        assert!(matches!(Database::open(&dir, now()), Err(Error::InUse)));
        drop(first);
        Database::open(&dir, now()).unwrap();
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn a_file_that_is_not_a_database_is_refused() {
        let dir = temp_data("db-text");
        std::fs::write(dir.database(), "this is a letter, not a database, and long enough to be read as a header at all, which takes one hundred bytes.").unwrap();
        assert!(matches!(Database::open(&dir, now()), Err(Error::NotOurs)));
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
        assert!(matches!(Database::open(&dir, now()), Err(Error::NotOurs)));
        {
            let conn = Connection::open(dir.database()).unwrap();
            conn.execute_batch("DROP TABLE recipes; PRAGMA application_id = 12345")
                .unwrap();
        }
        assert!(matches!(Database::open(&dir, now()), Err(Error::NotOurs)));
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn a_link_in_the_databases_place_is_not_followed() {
        let dir = temp_data("db-link");
        let elsewhere = dir.path().join("elsewhere.sqlite");
        drop(Connection::open(&elsewhere).unwrap());
        std::os::unix::fs::symlink(&elsewhere, dir.database()).unwrap();
        assert!(Database::open(&dir, now()).is_err());
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn every_statement_is_fixed_text() {
        // No SQL is ever assembled from values: each call that runs a
        // statement is given a literal, or a name that the compiler
        // holds to fixed text. Values travel only as bound parameters.
        const SOURCES: &[(&str, &str)] = &[
            ("mod.rs", include_str!("mod.rs")),
            ("migrate.rs", include_str!("migrate.rs")),
            ("backup.rs", include_str!("backup.rs")),
            ("records.rs", include_str!("records.rs")),
            ("datafile.rs", include_str!("datafile.rs")),
            ("usage.rs", include_str!("usage.rs")),
            ("catalog.rs", include_str!("catalog.rs")),
        ];
        // Each is a `&'static str` parameter or constant where it is used.
        const FIXED_NAMES: &[&str] = &["sql", "count", "migration.sql"];
        let mut calls = 0;
        for (file, source) in SOURCES {
            // Tests may build statements; they run on made-up data.
            let source = source.split("mod tests {").next().unwrap();
            for call in [".execute(", ".execute_batch(", ".prepare(", ".query_row("] {
                for (at, _) in source.match_indices(call) {
                    let argument = source[at + call.len()..].trim_start();
                    // A prepared statement's own query takes only values.
                    let fixed = argument.starts_with('"')
                        || argument.starts_with('[')
                        || FIXED_NAMES.iter().any(|name| {
                            argument
                                .strip_prefix(name)
                                .is_some_and(|rest| rest.starts_with([',', ')']))
                        });
                    let line = source[..at].lines().count();
                    assert!(
                        fixed,
                        "{file}:{line} runs a statement that is not fixed text"
                    );
                    calls += 1;
                }
            }
            assert!(!source.contains("format!(\"SELECT"), "{file}");
        }
        assert!(calls > 50, "only {calls} statements were found to check");
    }
}
