//! The schema's history, applied in order.

use rusqlite::{Connection, TransactionBehavior};

use super::APPLICATION_ID;
use crate::Error;

/// One numbered step in the schema's history.
pub(crate) struct Migration {
    pub version: u32,
    pub sql: &'static str,
}

/// Every schema change, in order. A step is never edited, reordered,
/// or removed once real data has entered a database built with it,
/// only followed by a new one. Steps 1 to 6 are in use on a real
/// reading list, and a test holds each to its text.
pub(crate) const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        sql: include_str!("migrations/0001_initial.sql"),
    },
    Migration {
        version: 2,
        sql: include_str!("migrations/0002_model_use.sql"),
    },
    Migration {
        version: 3,
        sql: include_str!("migrations/0003_more_roles.sql"),
    },
    Migration {
        version: 4,
        sql: include_str!("migrations/0004_book_author.sql"),
    },
    Migration {
        version: 5,
        sql: include_str!("migrations/0005_description.sql"),
    },
    Migration {
        version: 6,
        sql: include_str!("migrations/0006_describe_task.sql"),
    },
];

/// The newest schema version this build knows.
pub(crate) fn latest(migrations: &[Migration]) -> u32 {
    migrations.last().map_or(0, |m| m.version)
}

/// The schema version a database records in its header; 0 for a new
/// file.
pub(crate) fn version(conn: &Connection) -> Result<u32, Error> {
    let stored: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    u32::try_from(stored).map_err(|_| Error::Damaged)
}

/// Brings the schema up to the newest step in `migrations`.
///
/// Each step runs in a transaction of its own together with the change
/// of version number, so a failure leaves the database at the last step
/// that finished, never between two. A database newer than this build
/// knows is refused untouched.
pub(crate) fn run(conn: &mut Connection, migrations: &[Migration]) -> Result<(), Error> {
    debug_assert!(
        migrations
            .iter()
            .enumerate()
            .all(|(i, m)| usize::try_from(m.version) == Ok(i + 1)),
        "migrations must be numbered 1, 2, 3, ... with no gaps"
    );
    let current = version(conn)?;
    if current > latest(migrations) {
        return Err(Error::NewerDatabase {
            found: current,
            supported: latest(migrations),
        });
    }
    for migration in migrations.iter().filter(|m| m.version > current) {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if migration.version == 1 {
            tx.pragma_update(None, "application_id", APPLICATION_ID)?;
        }
        tx.execute_batch(migration.sql)?;
        tx.pragma_update(None, "user_version", migration.version)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::harden;

    fn fresh() -> Connection {
        harden(Connection::open_in_memory().unwrap()).unwrap()
    }

    const TWO: &[Migration] = &[
        Migration {
            version: 1,
            sql: "CREATE TABLE a (n INTEGER) STRICT;",
        },
        Migration {
            version: 2,
            sql: "CREATE TABLE b (n INTEGER) STRICT;",
        },
    ];

    fn tables(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
            .unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn an_empty_file_is_brought_to_the_newest_version() {
        let mut conn = fresh();
        assert_eq!(version(&conn).unwrap(), 0);
        run(&mut conn, MIGRATIONS).unwrap();
        assert_eq!(version(&conn).unwrap(), latest(MIGRATIONS));
        let app_id: i32 = conn
            .pragma_query_value(None, "application_id", |r| r.get(0))
            .unwrap();
        assert_eq!(app_id, APPLICATION_ID);
        crate::storage::check(&conn).unwrap();
    }

    #[test]
    fn running_again_changes_nothing() {
        let mut conn = fresh();
        run(&mut conn, MIGRATIONS).unwrap();
        let before = tables(&conn);
        run(&mut conn, MIGRATIONS).unwrap();
        assert_eq!(tables(&conn), before);
    }

    #[test]
    fn an_older_database_gains_only_the_later_steps() {
        let mut conn = fresh();
        run(&mut conn, &TWO[..1]).unwrap();
        conn.execute("INSERT INTO a (n) VALUES (7)", []).unwrap();
        run(&mut conn, TWO).unwrap();
        assert_eq!(version(&conn).unwrap(), 2);
        assert_eq!(tables(&conn), ["a", "b"]);
        let kept: i64 = conn.query_row("SELECT n FROM a", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 7);
    }

    #[test]
    fn a_newer_database_is_refused_untouched() {
        let mut conn = fresh();
        run(&mut conn, TWO).unwrap();
        let refused = run(&mut conn, &TWO[..1]);
        assert!(matches!(
            refused,
            Err(Error::NewerDatabase {
                found: 2,
                supported: 1
            })
        ));
        assert_eq!(tables(&conn), ["a", "b"]);
    }

    #[test]
    fn a_step_that_fails_leaves_the_last_good_version() {
        const BROKEN: &[Migration] = &[
            Migration {
                version: 1,
                sql: "CREATE TABLE a (n INTEGER) STRICT;",
            },
            Migration {
                version: 2,
                sql: "CREATE TABLE b (n INTEGER) STRICT; CREATE TABLE a (again INTEGER);",
            },
        ];
        let mut conn = fresh();
        assert!(run(&mut conn, BROKEN).is_err());
        assert_eq!(version(&conn).unwrap(), 1);
        assert_eq!(tables(&conn), ["a"]);
    }

    #[test]
    fn released_steps_are_exactly_as_released() {
        use sha2::{Digest, Sha256};
        // The SHA-256 of each step's text as it was when real data
        // first entered a database built with it. A change to a
        // released step fails here: write a new step instead.
        const RELEASED: &[(u32, &str)] = &[
            (
                1,
                "0313b89a99c882918a5b4c19ea1cf2b722ee0a7a3dafbcf54396e812baec2c71",
            ),
            (
                2,
                "48a235f28078b8858c8ba3d65b5991a07b1bd7feef557a99fe60abc5cad9a16f",
            ),
            (
                3,
                "ad782d46e3d9cf14b18569ff3b486855bc00e4ac4cc66969ddc9135ad1401a6e",
            ),
            (
                4,
                "0be1e9738760b5c39fad31b1000b3499abb3cba6f584528a9d300b20accf5880",
            ),
            (
                5,
                "c6cf99f019f42b5ff21701d5795a9276b2dc8e721c9eec4159a18fa39c33ec8e",
            ),
            (
                6,
                "e6100e0d56157830576b8cce5908a7224a18d2f5b64cb9fc20f9be8265158da3",
            ),
        ];
        for (version, expected) in RELEASED {
            let step = MIGRATIONS.iter().find(|m| m.version == *version).unwrap();
            let found: String = Sha256::digest(step.sql.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(&found, expected, "schema step {version} has been edited");
        }
    }
}
