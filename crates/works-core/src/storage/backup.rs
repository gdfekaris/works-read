//! Copies of the reading list, made by SQLite itself so that each is a
//! whole, consistent database, and checked before it is trusted.
//!
//! Three kinds are kept in the backups folder:
//!
//! - `before-upgrade-v<N>-<time>.sqlite`: the database as it was before
//!   the app changed its schema from version N. Never removed by the
//!   app.
//! - `daily-<date>.sqlite`: at most one a day, and only when the data
//!   differs from the newest daily copy. The newest seven are kept.
//! - `monthly-<year>-<month>.sqlite`: the first daily copy of each
//!   month. The newest twelve are kept.

use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};

use super::Database;
use crate::paths::DataDir;
use crate::{Date, Error, Timestamp};

const DAILY_KEPT: usize = 7;
const MONTHLY_KEPT: usize = 12;

/// One statement per table of the list, counting its rows. Fixed text
/// rather than built from the table names, like all the app's SQL.
pub(crate) const ROW_COUNTS: &[&str] = &[
    "SELECT count(*) FROM person",
    "SELECT count(*) FROM work",
    "SELECT count(*) FROM work_contributor",
    "SELECT count(*) FROM reading",
    "SELECT count(*) FROM category",
    "SELECT count(*) FROM work_category",
    "SELECT count(*) FROM work_attribute",
    "SELECT count(*) FROM legacy_entry",
];

/// The same for the tables beside the list, which a database has from
/// schema version 2.
const OTHER_ROW_COUNTS: &[&str] = &[
    "SELECT count(*) FROM model_usage",
    "SELECT count(*) FROM catalog_cache",
    "SELECT count(*) FROM setting",
];

/// How many rows each table holds. A database about to be upgraded has
/// only the tables of the version it is at.
fn row_counts(conn: &Connection) -> Result<Vec<i64>, Error> {
    let others: &[&str] = if super::migrate::version(conn)? >= 2 {
        OTHER_ROW_COUNTS
    } else {
        &[]
    };
    ROW_COUNTS
        .iter()
        .chain(others)
        .map(|sql| Ok(conn.query_row(sql, [], |row| row.get(0))?))
        .collect()
}

/// What a request for the day's backup came to.
#[derive(Debug, PartialEq, Eq)]
pub enum BackupOutcome {
    /// A new copy was written here.
    Written(PathBuf),
    /// Nothing has changed since the newest copy, so none was needed.
    Unchanged,
    /// Today's copy was already made.
    AlreadyToday,
    /// The reading list holds nothing yet.
    NothingToKeep,
}

impl Database {
    /// Writes a checked copy of the reading list to `dest`, which must
    /// not exist yet.
    pub fn backup_to(&self, dest: &Path) -> Result<(), Error> {
        let part = write_part(&self.conn, dest)?;
        publish(&part, dest)
    }

    /// Makes today's copy in the backups folder if one is due, and
    /// removes copies older than the app keeps.
    pub fn rolling_backup(&self, dir: &DataDir, now: Timestamp) -> Result<BackupOutcome, Error> {
        let folder = backups_folder(dir)?;
        let today = now.date();
        let daily = folder.join(format!("daily-{today}.sqlite"));
        if daily.symlink_metadata().is_ok() {
            return Ok(BackupOutcome::AlreadyToday);
        }
        if row_counts(&self.conn)?.iter().all(|n| *n == 0) {
            return Ok(BackupOutcome::NothingToKeep);
        }
        let part = write_part(&self.conn, &daily)?;
        if let Some(newest) = kept(&folder, Kind::Daily)?.last()
            && same_bytes(&part, newest)?
        {
            remove(&part)?;
            return Ok(BackupOutcome::Unchanged);
        }
        publish(&part, &daily)?;

        let month = &today.to_string()[..7];
        let monthly = folder.join(format!("monthly-{month}.sqlite"));
        if monthly.symlink_metadata().is_err() {
            copy_new(&daily, &monthly)?;
        }
        prune(&folder, Kind::Daily, DAILY_KEPT)?;
        prune(&folder, Kind::Monthly, MONTHLY_KEPT)?;
        Ok(BackupOutcome::Written(daily))
    }
}

/// Copies the database as it stands to the backups folder, before its
/// schema is upgraded from `version`.
pub(crate) fn before_upgrade(
    conn: &Connection,
    dir: &DataDir,
    version: u32,
    now: Timestamp,
) -> Result<PathBuf, Error> {
    let folder = backups_folder(dir)?;
    // Colons are awkward in file names on other systems the folder
    // might one day be copied to.
    let stamp = now.to_string().replace(':', "-");
    let dest = folder.join(format!("before-upgrade-v{version}-{stamp}.sqlite"));
    let part = write_part(conn, &dest)?;
    publish(&part, &dest)?;
    Ok(dest)
}

fn backups_folder(dir: &DataDir) -> Result<PathBuf, Error> {
    let folder = dir.backups();
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)
        .map_err(|e| Error::file("make the backups folder", &folder, e))?;
    Ok(folder)
}

/// Writes a copy of `conn`'s database beside `dest` under a temporary
/// name, checks it, and returns where it is. Nothing ever sees a
/// half-written file under a backup's real name.
fn write_part(conn: &Connection, dest: &Path) -> Result<PathBuf, Error> {
    let mut name = dest.file_name().unwrap_or_default().to_owned();
    name.push(".part");
    let part = dest.with_file_name(name);
    // One left behind by a copy that was interrupted.
    match std::fs::remove_file(&part) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(Error::file("clear an unfinished backup", &part, e)),
    }
    // Created in one step that fails if anything is there, even a
    // link, and closed to other accounts from the start.
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&part)
        .map_err(|e| Error::file("write a backup", &part, e))?;
    let written = copy_into(conn, &part).and_then(|()| verify(conn, &part));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written.map(|()| part)
}

fn copy_into(conn: &Connection, part: &Path) -> Result<(), Error> {
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let mut copy = Connection::open_with_flags(part, flags)?;
    Backup::new(conn, &mut copy)?.run_to_completion(100, Duration::ZERO, None)?;
    copy.close().map_err(|(_, e)| Error::from(e))
}

/// Opens the copy afresh and confirms it is a sound database holding as
/// many rows in every table as the original.
fn verify(conn: &Connection, part: &Path) -> Result<(), Error> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_NO_MUTEX
        | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    let copy = Connection::open_with_flags(part, flags)?;
    let sound = super::check(&copy).is_ok();
    // A database with no schema yet has no tables to count.
    let same = super::migrate::version(conn)? == 0 || row_counts(&copy)? == row_counts(conn)?;
    if sound && same {
        Ok(())
    } else {
        Err(Error::BackupFailed)
    }
}

/// Gives a finished copy its real name. A hard link, unlike a rename,
/// refuses to replace a file that is already there.
fn publish(part: &Path, dest: &Path) -> Result<(), Error> {
    let linked = std::fs::hard_link(part, dest);
    remove(part)?;
    linked.map_err(|e| Error::file("name a backup", dest, e))?;
    // The new name is itself only safely on disk once the folder is.
    if let Some(folder) = dest.parent() {
        std::fs::File::open(folder)
            .and_then(|f| f.sync_all())
            .map_err(|e| Error::file("finish a backup", folder, e))?;
    }
    Ok(())
}

fn remove(path: &Path) -> Result<(), Error> {
    std::fs::remove_file(path).map_err(|e| Error::file("remove an old backup", path, e))
}

/// Copies a closed backup file to a name that must not exist yet.
fn copy_new(from: &Path, to: &Path) -> Result<(), Error> {
    let copy = || -> std::io::Result<()> {
        let mut source = std::fs::File::open(from)?;
        let mut dest = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(to)?;
        std::io::copy(&mut source, &mut dest)?;
        dest.sync_all()
    };
    copy().map_err(|e| Error::file("write a backup", to, e))
}

fn same_bytes(a: &Path, b: &Path) -> Result<bool, Error> {
    let read = |path: &Path| -> Result<Vec<u8>, Error> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|mut f| f.read_to_end(&mut bytes))
            .map_err(|e| Error::file("read a backup", path, e))?;
        Ok(bytes)
    };
    Ok(read(a)? == read(b)?)
}

#[derive(Clone, Copy)]
enum Kind {
    Daily,
    Monthly,
}

/// The date a backup's file name carries, if the name is exactly one
/// the app would have given. Anything else in the folder is not the
/// app's to remove.
fn dated(name: &str, kind: Kind) -> Option<Date> {
    let stem = name.strip_suffix(".sqlite")?;
    match kind {
        Kind::Daily => stem.strip_prefix("daily-")?.parse().ok(),
        Kind::Monthly => {
            let month = stem.strip_prefix("monthly-")?;
            (month.len() == 7)
                .then(|| format!("{month}-01").parse().ok())
                .flatten()
        }
    }
}

/// The backups of one kind in `folder`, oldest first.
fn kept(folder: &Path, kind: Kind) -> Result<Vec<PathBuf>, Error> {
    let entries =
        std::fs::read_dir(folder).map_err(|e| Error::file("list the backups", folder, e))?;
    let mut found: Vec<(Date, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Error::file("list the backups", folder, e))?;
        if let Some(date) = entry.file_name().to_str().and_then(|n| dated(n, kind)) {
            found.push((date, entry.path()));
        }
    }
    found.sort();
    Ok(found.into_iter().map(|(_, path)| path).collect())
}

/// Removes all but the newest `keep` backups of one kind.
fn prune(folder: &Path, kind: Kind, keep: usize) -> Result<(), Error> {
    let all = kept(folder, kind)?;
    let surplus = all.len().saturating_sub(keep);
    all.iter().take(surplus).try_for_each(|path| remove(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::migrate::{MIGRATIONS, Migration};
    use crate::storage::tests::{now, temp_data};
    use std::os::unix::fs::PermissionsExt;

    /// Adds one made-up work, so the database has something to keep.
    fn add_work(db: &Database, n: u32) {
        db.conn
            .execute(
                "INSERT INTO work (uuid, title, created_at, updated_at)
                 VALUES (printf('00000000-0000-4000-8000-%012d', ?1), 'A Made-Up Title', 't', 't')",
                [n],
            )
            .unwrap();
    }

    fn works_in(path: &Path) -> i64 {
        let conn = Connection::open(path).unwrap();
        conn.query_row("SELECT count(*) FROM work", [], |r| r.get(0))
            .unwrap()
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn day(n: i64) -> Timestamp {
        // Day 0 is 1 January 2026, at noon.
        Timestamp::from_unix(1_767_268_800 + n * 86_400).unwrap()
    }

    #[test]
    fn every_table_is_counted() {
        let db = Database::open_in_memory().unwrap();
        let tables: i64 = db
            .conn
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type = 'table'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            usize::try_from(tables).unwrap(),
            ROW_COUNTS.len() + OTHER_ROW_COUNTS.len()
        );
        assert_eq!(row_counts(&db.conn).unwrap().len(), 11);
        row_counts(&db.conn).unwrap();
    }

    #[test]
    fn a_copy_is_whole_checked_and_the_owners_alone() {
        let dir = temp_data("backup-copy");
        let db = Database::open(&dir, now()).unwrap();
        add_work(&db, 1);
        add_work(&db, 2);
        let dest = dir.path().join("copy.sqlite");
        db.backup_to(&dest).unwrap();
        assert_eq!(works_in(&dest), 2);
        let mode = std::fs::metadata(&dest).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        // Nothing is left under the temporary name.
        assert!(!dir.path().join("copy.sqlite.part").exists());
        // The copy opens as a reading list in its own right.
        let restored = temp_data("backup-copy-restored");
        std::fs::copy(&dest, restored.database()).unwrap();
        Database::open(&restored, now()).unwrap().check().unwrap();
        std::fs::remove_dir_all(restored.path()).unwrap();
        drop(db);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn a_copy_never_replaces_a_file() {
        let dir = temp_data("backup-existing");
        let db = Database::open(&dir, now()).unwrap();
        let dest = dir.path().join("copy.sqlite");
        std::fs::write(&dest, "something of the owner's").unwrap();
        assert!(db.backup_to(&dest).is_err());
        assert_eq!(
            std::fs::read_to_string(&dest).unwrap(),
            "something of the owner's"
        );
        assert!(!dir.path().join("copy.sqlite.part").exists());
        drop(db);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn an_unfinished_copy_left_behind_is_cleared() {
        let dir = temp_data("backup-stale");
        let db = Database::open(&dir, now()).unwrap();
        add_work(&db, 1);
        std::fs::write(dir.path().join("copy.sqlite.part"), "half").unwrap();
        db.backup_to(&dir.path().join("copy.sqlite")).unwrap();
        assert_eq!(works_in(&dir.path().join("copy.sqlite")), 1);
        drop(db);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn the_database_is_copied_before_an_upgrade() {
        let later: &[Migration] = &[
            Migration {
                version: 1,
                sql: MIGRATIONS[0].sql,
            },
            Migration {
                version: 2,
                sql: MIGRATIONS[1].sql,
            },
            Migration {
                version: 3,
                sql: MIGRATIONS[2].sql,
            },
            Migration {
                version: 4,
                sql: MIGRATIONS[3].sql,
            },
            Migration {
                version: 5,
                sql: MIGRATIONS[4].sql,
            },
            Migration {
                version: 6,
                sql: MIGRATIONS[5].sql,
            },
            Migration {
                version: 7,
                sql: "ALTER TABLE category ADD COLUMN colour TEXT;",
            },
        ];
        let dir = temp_data("backup-upgrade");
        let db = Database::open(&dir, now()).unwrap();
        add_work(&db, 1);
        drop(db);
        // Nothing was copied for a new database or an unchanged one.
        assert!(!dir.backups().exists());

        let db = Database::open_with(&dir, now(), later).unwrap();
        assert_eq!(db.schema_version().unwrap(), 7);
        drop(db);
        let name = "before-upgrade-v6-2026-12-30T14-05-09Z.sqlite";
        assert_eq!(names(&dir.backups()), [name]);
        let copy = Connection::open(dir.backups().join(name)).unwrap();
        assert_eq!(crate::storage::migrate::version(&copy).unwrap(), 6);
        drop(copy);
        assert_eq!(works_in(&dir.backups().join(name)), 1);
        let mode = std::fs::metadata(dir.backups())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    /// The upgrade the owner's real list goes through: a database made
    /// at version 1, with entries in it, opened by this build.
    #[test]
    fn a_version_1_list_is_copied_then_upgraded_with_nothing_lost() {
        let dir = temp_data("backup-upgrade-v1");
        let db = Database::open_with(&dir, now(), &MIGRATIONS[..1]).unwrap();
        assert_eq!(db.schema_version().unwrap(), 1);
        add_work(&db, 1);
        add_work(&db, 2);
        drop(db);

        let db = Database::open(&dir, now()).unwrap();
        assert_eq!(
            db.schema_version().unwrap(),
            crate::storage::migrate::latest(MIGRATIONS)
        );
        db.check().unwrap();
        let works: i64 = db
            .conn
            .query_row("SELECT count(*) FROM work", [], |r| r.get(0))
            .unwrap();
        assert_eq!(works, 2);
        assert!(row_counts(&db.conn).unwrap().ends_with(&[0, 0, 0]));
        drop(db);

        let name = "before-upgrade-v1-2026-12-30T14-05-09Z.sqlite";
        assert_eq!(names(&dir.backups()), [name]);
        let copy = dir.backups().join(name);
        assert_eq!(works_in(&copy), 2);
        let copy = Connection::open(copy).unwrap();
        assert_eq!(crate::storage::migrate::version(&copy).unwrap(), 1);
        drop(copy);

        // Opening it again copies nothing more.
        drop(Database::open(&dir, now()).unwrap());
        assert_eq!(names(&dir.backups()), [name]);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    /// Fills a list at an older schema version with one entry that has
    /// notes and two credits. This build's own writing and reading
    /// name columns an older schema lacks, so the rows go in as SQL.
    fn add_older_entry(db: &Database) {
        let at = now().to_string();
        db.conn
            .execute_batch(&format!(
                "INSERT INTO work (uuid, title, notes, created_at, updated_at)
                 VALUES ('00000000-0000-4000-8000-000000000001', 'Winter Arithmetic',
                         'Borrowed.', '{at}', '{at}');
                 INSERT INTO person (uuid, family_name, given_names, sort_key)
                 VALUES ('00000000-0000-4000-8000-000000000002', 'Varga', 'Ilse', 'varga ilse'),
                        ('00000000-0000-4000-8000-000000000003', 'Hale', 'Tom', 'hale tom');
                 INSERT INTO work_contributor (work_id, position, person_id, role)
                 VALUES (1, 0, 1, 'author'), (1, 1, 2, 'translator');
                 INSERT INTO reading (uuid, work_id, year_read, created_at, updated_at)
                 VALUES ('00000000-0000-4000-8000-000000000004', 1, 2020, '{at}', '{at}');"
            ))
            .unwrap();
    }

    /// Whether the schema takes a credit with this role.
    fn takes_role(db: &Database, role: crate::Role) -> bool {
        let tx = db.conn.unchecked_transaction().unwrap();
        tx.execute(
            "INSERT INTO work_contributor (work_id, position, person_id, role)
             VALUES (1, 2, 1, ?1)",
            [role.as_str()],
        )
        .is_ok()
        // Dropped without a commit, so nothing is kept.
    }

    /// The older entry as this build reads it: title, notes, and who
    /// is credited with what, in order.
    fn older_entry(db: &Database) -> (String, Option<String>, Vec<(String, crate::Role)>) {
        let entries = db.entries().unwrap();
        assert_eq!(entries.len(), 1);
        let details = &entries[0].work.details;
        (
            details.title.to_string(),
            details.notes.as_ref().map(ToString::to_string),
            details
                .contributors
                .iter()
                .map(|c| (c.name.sort_key(), c.role))
                .collect(),
        )
    }

    fn as_it_was() -> (String, Option<String>, Vec<(String, crate::Role)>) {
        use crate::Role;
        use crate::model::tests::author;
        (
            "Winter Arithmetic".to_owned(),
            Some("Borrowed.".to_owned()),
            vec![
                (author("Varga", "Ilse").name.sort_key(), Role::Author),
                (author("Hale", "Tom").name.sort_key(), Role::Translator),
            ],
        )
    }

    /// The upgrades that widen the list of roles make the table of
    /// credits again; every credit must come through as it was.
    #[test]
    fn credits_survive_the_upgrades_that_add_roles() {
        use crate::Role;

        for (from, role) in [(2, Role::Afterword), (3, Role::BookAuthor)] {
            let dir = temp_data(&format!("backup-upgrade-roles-{from}"));
            let db = Database::open_with(&dir, now(), &MIGRATIONS[..from]).unwrap();
            add_older_entry(&db);
            // The older list of roles does not know this one.
            assert!(!takes_role(&db, role));
            drop(db);

            let db = Database::open(&dir, now()).unwrap();
            db.check().unwrap();
            assert_eq!(older_entry(&db), as_it_was());
            assert!(takes_role(&db, role));
            drop(db);
            std::fs::remove_dir_all(dir.path()).unwrap();
        }
    }

    /// The upgrade that adds a description to each work leaves every
    /// entry as it was, with no description yet.
    #[test]
    fn entries_survive_the_upgrade_that_adds_a_description() {
        use crate::Prose;

        let dir = temp_data("backup-upgrade-description");
        let db = Database::open_with(&dir, now(), &MIGRATIONS[..4]).unwrap();
        add_older_entry(&db);
        drop(db);

        let db = Database::open(&dir, now()).unwrap();
        assert_eq!(db.schema_version().unwrap(), 6);
        db.check().unwrap();
        assert_eq!(older_entry(&db), as_it_was());
        let entry = db.entries().unwrap().remove(0);
        assert_eq!(entry.work.details.description, None);

        let mut details = entry.work.details.clone();
        details.description = Some(Prose::new("Essays on a northern winter.").unwrap());
        db.update_work(entry.work.id, &details, now()).unwrap();
        let entry = db.entries().unwrap().remove(0);
        assert_eq!(entry.work.details.description, details.description);
        assert_eq!(older_entry(&db), as_it_was());
        drop(db);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    /// The upgrade that lets a request be for a description carries the
    /// spending record over as it was.
    #[test]
    fn the_spending_record_survives_the_upgrade_that_adds_a_task() {
        use crate::{Task, Usage};

        const MODEL: &str = "claude-opus-5-6";
        let used = Usage {
            input_tokens: 2_000,
            output_tokens: 300,
            ..Usage::default()
        };
        let dir = temp_data("backup-upgrade-task");
        let db = Database::open_with(&dir, now(), &MIGRATIONS[..5]).unwrap();
        // The older schema has no such task.
        assert!(db.reserve_call(now(), Task::Describe, MODEL, used).is_err());
        let reserved = db.reserve_call(now(), Task::Extract, MODEL, used).unwrap();
        db.settle_call(reserved, &[(MODEL, used)]).unwrap();
        db.reserve_call(now(), Task::Test, MODEL, used).unwrap();
        let before = db.month_spending(now()).unwrap();
        drop(db);

        let db = Database::open(&dir, now()).unwrap();
        assert_eq!(db.schema_version().unwrap(), 6);
        db.check().unwrap();
        assert_eq!(db.month_spending(now()).unwrap(), before);
        assert_eq!(before.requests, 2);
        let reserved = db.reserve_call(now(), Task::Describe, MODEL, used).unwrap();
        db.settle_call(reserved, &[(MODEL, used)]).unwrap();
        assert_eq!(db.month_spending(now()).unwrap().requests, 3);
        drop(db);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn a_daily_copy_is_made_only_when_something_changed() {
        let dir = temp_data("backup-daily");
        let db = Database::open(&dir, now()).unwrap();
        assert_eq!(
            db.rolling_backup(&dir, day(0)).unwrap(),
            BackupOutcome::NothingToKeep
        );
        add_work(&db, 1);
        let first = dir.backups().join("daily-2026-01-01.sqlite");
        assert_eq!(
            db.rolling_backup(&dir, day(0)).unwrap(),
            BackupOutcome::Written(first)
        );
        add_work(&db, 2);
        assert_eq!(
            db.rolling_backup(&dir, day(0)).unwrap(),
            BackupOutcome::AlreadyToday
        );
        assert_eq!(
            db.rolling_backup(&dir, day(1)).unwrap(),
            BackupOutcome::Written(dir.backups().join("daily-2026-01-02.sqlite"))
        );
        assert_eq!(
            db.rolling_backup(&dir, day(2)).unwrap(),
            BackupOutcome::Unchanged
        );
        assert_eq!(
            db.rolling_backup(&dir, day(3)).unwrap(),
            BackupOutcome::Unchanged
        );
        assert_eq!(
            names(&dir.backups()),
            [
                "daily-2026-01-01.sqlite",
                "daily-2026-01-02.sqlite",
                "monthly-2026-01.sqlite"
            ]
        );
        assert_eq!(works_in(&dir.backups().join("daily-2026-01-02.sqlite")), 2);
        // The month's copy is the first of the month.
        assert_eq!(works_in(&dir.backups().join("monthly-2026-01.sqlite")), 1);
        drop(db);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn nine_changed_days_leave_seven_copies() {
        let dir = temp_data("backup-nine");
        let db = Database::open(&dir, now()).unwrap();
        // The last days of January and the first of February.
        for n in 0..9 {
            add_work(&db, n);
            let outcome = db.rolling_backup(&dir, day(26 + i64::from(n))).unwrap();
            assert!(matches!(outcome, BackupOutcome::Written(_)));
        }
        let mut expected: Vec<String> = (29..=31)
            .map(|d| format!("daily-2026-01-{d}.sqlite"))
            .chain((1..=4).map(|d| format!("daily-2026-02-0{d}.sqlite")))
            .collect();
        expected.push("monthly-2026-01.sqlite".into());
        expected.push("monthly-2026-02.sqlite".into());
        assert_eq!(names(&dir.backups()), expected);
        assert_eq!(works_in(&dir.backups().join("daily-2026-02-04.sqlite")), 9);
        assert_eq!(works_in(&dir.backups().join("monthly-2026-02.sqlite")), 6);
        drop(db);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn over_two_years_the_newest_seven_days_and_twelve_months_are_kept() {
        // The removal rule alone, on empty files, so that two years
        // pass in a moment.
        let dir = temp_data("backup-years");
        let folder = backups_folder(&dir).unwrap();
        // Files the app did not name are never its to remove.
        let others = [
            "before-upgrade-v1-2020-01-01T00-00-00Z.sqlite",
            "daily-2020-13-01.sqlite",
            "daily-notes.txt",
            "monthly-2020-1.sqlite",
        ];
        for other in others {
            std::fs::write(folder.join(other), "kept").unwrap();
        }
        for n in 0..730 {
            let today = day(n).date().to_string();
            std::fs::write(folder.join(format!("daily-{today}.sqlite")), "").unwrap();
            let monthly = folder.join(format!("monthly-{}.sqlite", &today[..7]));
            if !monthly.exists() {
                std::fs::write(monthly, "").unwrap();
            }
            prune(&folder, Kind::Daily, DAILY_KEPT).unwrap();
            prune(&folder, Kind::Monthly, MONTHLY_KEPT).unwrap();
        }
        let mut expected: Vec<String> = others.map(String::from).to_vec();
        expected.extend((25..=31).map(|d| format!("daily-2027-12-{d}.sqlite")));
        expected.extend((1..=12).map(|m| format!("monthly-2027-{m:02}.sqlite")));
        expected.sort();
        assert_eq!(names(&folder), expected);
        std::fs::remove_dir_all(dir.path()).unwrap();
    }

    #[test]
    fn only_names_the_app_gives_are_read_as_backups() {
        assert!(dated("daily-2026-12-30.sqlite", Kind::Daily).is_some());
        assert!(dated("monthly-2026-12.sqlite", Kind::Monthly).is_some());
        for name in [
            "daily-2026-12-30.sqlite.part",
            "daily-2026-12-30",
            "daily-2026-02-30.sqlite",
            "monthly-2026-12.sqlite",
            "x-daily-2026-12-30.sqlite",
        ] {
            assert!(dated(name, Kind::Daily).is_none(), "{name}");
        }
        for name in [
            "monthly-2026-13.sqlite",
            "monthly-2026-12-01.sqlite",
            "daily-2026-12-30.sqlite",
        ] {
            assert!(dated(name, Kind::Monthly).is_none(), "{name}");
        }
    }
}
