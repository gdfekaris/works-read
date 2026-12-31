//! What is on disk if the app stops in the middle of a write.

use super::records_tests::{full_reading, full_work, year};
use super::tests::{now, temp_data};
use crate::model::tests::line;
use crate::{Database, ReadingDetails, WorkDetails};

/// A reading list of a full entry and 150 more with long notes, enough
/// to fill a few hundred pages of the file.
fn seeded(name: &str) -> (crate::paths::DataDir, Database) {
    let dir = temp_data(name);
    let db = Database::open(&dir, now()).unwrap();
    db.add_entry(&full_work(), &full_reading(), now()).unwrap();
    let (work, _) = db
        .add_entry(
            &WorkDetails::new(line("Made-Up Title")),
            &ReadingDetails::in_year(year(2020)),
            now(),
        )
        .unwrap();
    // The rest in one transaction, since each one alone waits for the
    // disk.
    let tx = db.conn.unchecked_transaction().unwrap();
    for n in 0..150 {
        tx.execute(
            "INSERT INTO work (uuid, title, notes, created_at, updated_at)
             SELECT printf('00000000-0000-4000-9000-%012d', ?1), title || ' ' || ?1, ?2,
                    created_at, updated_at
             FROM work WHERE id = ?3",
            rusqlite::params![n, "x".repeat(3000), work.0],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO reading (uuid, work_id, year_read, created_at, updated_at)
             SELECT printf('00000000-0000-4000-a000-%012d', ?1), last_insert_rowid(), 2020,
                    created_at, updated_at
             FROM work WHERE id = ?2",
            rusqlite::params![n, work.0],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    assert_eq!(db.entries().unwrap().len(), 152);
    (dir, db)
}

/// Starts a large change and leaves it unfinished: every existing work
/// rewritten and hundreds of new ones added, none of it committed.
fn half_done_change(db: &Database) -> rusqlite::Transaction<'_> {
    // A cache of a few pages, so the change cannot stay in memory and
    // must reach the database file before it is committed.
    db.conn.pragma_update(None, "cache_size", 4).unwrap();
    let tx = db.conn.unchecked_transaction().unwrap();
    tx.execute(
        "UPDATE work SET title = 'Overwritten', notes = replace(notes, 'x', 'y')",
        [],
    )
    .unwrap();
    for n in 0..400 {
        tx.execute(
            "INSERT INTO work (uuid, title, notes, created_at, updated_at)
             VALUES (printf('00000000-0000-4000-8000-%012d', ?1), 'Half Written', ?2, 't', 't')",
            rusqlite::params![n, "x".repeat(3000)],
        )
        .unwrap();
    }
    tx
}

#[test]
fn a_change_that_never_finished_is_not_there_afterwards() {
    let (dir, db) = seeded("crash-uncommitted");
    let before = db.entries().unwrap();
    drop(half_done_change(&db));
    drop(db);
    let db = Database::open(&dir, now()).unwrap();
    db.check().unwrap();
    assert_eq!(db.entries().unwrap(), before);
    drop(db);
    std::fs::remove_dir_all(dir.path()).unwrap();
}

#[test]
fn the_files_a_crash_leaves_open_as_the_last_finished_state() {
    let (dir, db) = seeded("crash-files");
    let before = db.entries().unwrap();
    let file_before = std::fs::read(dir.database()).unwrap();
    let journal = dir.path().join("works-read.sqlite-journal");

    let unfinished = half_done_change(&db);
    // The disk as a power cut at this moment would leave it: a database
    // file already holding part of the change, and beside it the
    // journal SQLite needs to undo that part.
    let crashed = temp_data("crash-files-after");
    std::fs::copy(dir.database(), crashed.database()).unwrap();
    std::fs::copy(&journal, crashed.path().join("works-read.sqlite-journal")).unwrap();
    drop(unfinished);
    drop(db);

    let file_at_crash = std::fs::read(crashed.database()).unwrap();
    assert_ne!(
        file_at_crash, file_before,
        "the change never reached the file"
    );
    let db = Database::open(&crashed, now()).unwrap();
    db.check().unwrap();
    assert_eq!(db.entries().unwrap(), before);
    let half_written: i64 = db
        .conn
        .query_row(
            "SELECT count(*) FROM work WHERE title IN ('Half Written', 'Overwritten')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(half_written, 0);
    drop(db);
    // Undone, the file is byte for byte what it was before the change.
    assert_eq!(std::fs::read(crashed.database()).unwrap(), file_before);
    std::fs::remove_dir_all(crashed.path()).unwrap();
    std::fs::remove_dir_all(dir.path()).unwrap();
}

#[test]
fn it_is_the_journal_that_undoes_the_half_written_change() {
    // The test above would pass emptily if the copied file never held
    // any of the unfinished change. Opened without its journal, the
    // same file shows that it did: the list is not what it was.
    let (dir, db) = seeded("crash-no-journal");
    let before = db.entries().unwrap();
    let unfinished = half_done_change(&db);
    let crashed = temp_data("crash-no-journal-after");
    std::fs::copy(dir.database(), crashed.database()).unwrap();
    drop(unfinished);
    drop(db);
    let after = Database::open(&crashed, now()).and_then(|db| {
        db.check()?;
        db.entries()
    });
    assert!(after.map_or(true, |entries| entries != before));
    std::fs::remove_dir_all(crashed.path()).unwrap();
    std::fs::remove_dir_all(dir.path()).unwrap();
}
