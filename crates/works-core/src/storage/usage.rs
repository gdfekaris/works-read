//! What has been spent on the model, the owner's ceiling on it, and the
//! check that stands between every request and the network.

use rusqlite::{OptionalExtension, TransactionBehavior, params};

use super::Database;
use crate::spend::{
    DEFAULT_CEILING_CENTS, DEFAULT_MODEL, MAX_CEILING_CENTS, MODELS, Micros, Price, Task, Usage,
};
use crate::{Error, Timestamp};

/// A request the ceiling has let through, to be settled when its answer
/// arrives or released if it was never sent.
#[derive(Debug, PartialEq, Eq)]
pub struct Reserved(i64);

/// One month's spending, for the owner to see.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonthSpending {
    pub spent: Micros,
    pub ceiling: Micros,
    /// Requests made, counting any still waiting for their answer.
    pub requests: u64,
}

const CEILING: &str = "spending_ceiling_cents";
const MODEL: &str = "model";

fn stored(count: u64) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

fn read(count: i64, column: &'static str) -> Result<u64, Error> {
    u64::try_from(count).map_err(|_| Error::BadStoredValue { column })
}

/// The first seven characters of a moment: its year and month.
fn month(now: Timestamp) -> String {
    now.to_string().chars().take(7).collect()
}

fn ceiling(conn: &rusqlite::Connection) -> Result<Micros, Error> {
    let text: Option<String> = conn
        .query_row(
            "SELECT value FROM setting WHERE name = ?1",
            [CEILING],
            |r| r.get(0),
        )
        .optional()?;
    let cents = match text {
        None => DEFAULT_CEILING_CENTS,
        Some(text) => text
            .parse::<u32>()
            .ok()
            .filter(|cents| *cents <= MAX_CEILING_CENTS)
            .ok_or(Error::BadStoredValue {
                column: "setting.value",
            })?,
    };
    Ok(Micros::from_cents(u64::from(cents)))
}

fn spent(conn: &rusqlite::Connection, now: Timestamp) -> Result<(Micros, u64), Error> {
    let (total, requests): (i64, i64) = conn.query_row(
        "SELECT coalesce(sum(cost_micros), 0), count(*) FROM model_usage
         WHERE substr(at, 1, 7) = ?1",
        [month(now)],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok((
        Micros(read(total, "model_usage.cost_micros")?),
        read(requests, "model_usage.id")?,
    ))
}

impl Database {
    /// The most the owner lets the model cost in one calendar month.
    pub fn spending_ceiling(&self) -> Result<Micros, Error> {
        ceiling(&self.conn)
    }

    /// Sets the monthly ceiling, in US cents. Zero stops every request.
    pub fn set_spending_ceiling(&self, cents: u32) -> Result<(), Error> {
        if cents > MAX_CEILING_CENTS {
            return Err(Error::CeilingTooHigh);
        }
        self.conn.execute(
            "INSERT INTO setting (name, value) VALUES (?1, ?2)
             ON CONFLICT (name) DO UPDATE SET value = excluded.value",
            params![CEILING, cents.to_string()],
        )?;
        Ok(())
    }

    /// The model the owner has picked for reading photos. A stored
    /// name that is not one the app offers counts as no choice.
    pub fn model(&self) -> Result<&'static str, Error> {
        let stored: Option<String> = self
            .conn
            .query_row("SELECT value FROM setting WHERE name = ?1", [MODEL], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(MODELS
            .iter()
            .map(|(id, _)| *id)
            .find(|id| stored.as_deref() == Some(id))
            .unwrap_or(DEFAULT_MODEL))
    }

    /// Picks the model for reading photos, one of [`MODELS`].
    pub fn set_model(&self, model: &str) -> Result<(), Error> {
        if !MODELS.iter().any(|(id, _)| *id == model) {
            return Err(Error::NotFound("model"));
        }
        self.conn.execute(
            "INSERT INTO setting (name, value) VALUES (?1, ?2)
             ON CONFLICT (name) DO UPDATE SET value = excluded.value",
            params![MODEL, model],
        )?;
        Ok(())
    }

    /// What the month `now` falls in has cost so far, by UTC date.
    pub fn month_spending(&self, now: Timestamp) -> Result<MonthSpending, Error> {
        let (spent, requests) = spent(&self.conn, now)?;
        Ok(MonthSpending {
            spent,
            ceiling: ceiling(&self.conn)?,
            requests,
        })
    }

    /// Asks leave to send one request, which at worst uses `most`.
    ///
    /// If the month's spending and this request's worst cost would pass
    /// the ceiling, the request is refused and nothing is recorded.
    /// Otherwise the worst cost is recorded at once, so that a request
    /// whose answer is lost still counts.
    pub fn reserve_call(
        &self,
        now: Timestamp,
        task: Task,
        model: &str,
        most: Usage,
    ) -> Result<Reserved, Error> {
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let (spent, _) = spent(&tx, now)?;
        let ceiling = ceiling(&tx)?;
        let cost = Price::of(model).cost(most);
        if spent.plus(cost) > ceiling {
            return Err(Error::OverCeiling { spent, ceiling });
        }
        tx.execute(
            "INSERT INTO model_usage (at, task, model, input_tokens, output_tokens,
                 cache_read_tokens, cache_write_tokens, cost_micros, settled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)",
            params![
                now.to_string(),
                task.as_str(),
                model,
                stored(most.input_tokens),
                stored(most.output_tokens),
                stored(most.cache_read_tokens),
                stored(most.cache_write_tokens),
                stored(cost.0),
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(Reserved(id))
    }

    /// Records what an answered request did use, in place of the worst
    /// that was reserved for it, and returns its cost. `attempts` names
    /// each model that worked on the request and what it used, the one
    /// that answered last: a request one model declines may be answered
    /// by another, and both are billed.
    pub fn settle_call(
        &self,
        reserved: Reserved,
        attempts: &[(&str, Usage)],
    ) -> Result<Micros, Error> {
        let Some((model, _)) = attempts.last() else {
            return Err(Error::NotFound("request"));
        };
        let mut cost = Micros(0);
        let mut used = Usage::default();
        for (model, usage) in attempts {
            cost = cost.plus(Price::of(model).cost(*usage));
            used.input_tokens = used.input_tokens.saturating_add(usage.input_tokens);
            used.output_tokens = used.output_tokens.saturating_add(usage.output_tokens);
            used.cache_read_tokens = used
                .cache_read_tokens
                .saturating_add(usage.cache_read_tokens);
            used.cache_write_tokens = used
                .cache_write_tokens
                .saturating_add(usage.cache_write_tokens);
        }
        let changed = self.conn.execute(
            "UPDATE model_usage SET model = ?2, input_tokens = ?3, output_tokens = ?4,
                 cache_read_tokens = ?5, cache_write_tokens = ?6, cost_micros = ?7,
                 settled = 1
             WHERE id = ?1 AND settled = 0",
            params![
                reserved.0,
                model,
                stored(used.input_tokens),
                stored(used.output_tokens),
                stored(used.cache_read_tokens),
                stored(used.cache_write_tokens),
                stored(cost.0),
            ],
        )?;
        if changed == 0 {
            return Err(Error::NotFound("request"));
        }
        Ok(cost)
    }

    /// Forgets a reserved request that is known to have cost nothing:
    /// one never sent, or one the service answered with an error.
    pub fn release_call(&self, reserved: Reserved) -> Result<(), Error> {
        self.conn.execute(
            "DELETE FROM model_usage WHERE id = ?1 AND settled = 0",
            [reserved.0],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "claude-opus-5-6";

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn now() -> Timestamp {
        at("2026-12-30T14:05:09Z")
    }

    /// A request costing `cents` on [`MODEL`] at worst.
    fn costing(cents: u64) -> Usage {
        Usage {
            input_tokens: cents * 2_500,
            ..Usage::default()
        }
    }

    fn spent_now(db: &Database) -> Micros {
        db.month_spending(now()).unwrap().spent
    }

    #[test]
    fn a_new_list_has_the_default_ceiling_and_nothing_spent() {
        let db = Database::open_in_memory().unwrap();
        let month = db.month_spending(now()).unwrap();
        assert_eq!(month.ceiling, Micros::from_cents(3000));
        assert_eq!(month.spent, Micros(0));
        assert_eq!(month.requests, 0);
    }

    #[test]
    fn the_ceiling_stops_a_request_that_would_pass_it() {
        let db = Database::open_in_memory().unwrap();
        db.set_spending_ceiling(100).unwrap();
        let first = db.reserve_call(now(), Task::Extract, MODEL, costing(60));
        assert!(first.is_ok());
        let refused = db.reserve_call(now(), Task::Extract, MODEL, costing(41));
        match refused {
            Err(Error::OverCeiling { spent, ceiling }) => {
                assert_eq!(spent, Micros::from_cents(60));
                assert_eq!(ceiling, Micros::from_cents(100));
            }
            other => panic!("{other:?}"),
        }
        // Nothing was recorded for the refused request.
        assert_eq!(db.month_spending(now()).unwrap().requests, 1);
        // Exactly reaching the ceiling is allowed; a cent more is not.
        assert!(
            db.reserve_call(now(), Task::Extract, MODEL, costing(40))
                .is_ok()
        );
        assert!(
            db.reserve_call(now(), Task::Test, MODEL, costing(1))
                .is_err()
        );
        assert_eq!(spent_now(&db), Micros::from_cents(100));
    }

    #[test]
    fn a_ceiling_of_nothing_stops_everything() {
        let db = Database::open_in_memory().unwrap();
        db.set_spending_ceiling(0).unwrap();
        let refused = db.reserve_call(now(), Task::Test, MODEL, costing(1));
        assert!(matches!(refused, Err(Error::OverCeiling { .. })));
    }

    #[test]
    fn an_answer_replaces_the_worst_with_what_was_used() {
        let db = Database::open_in_memory().unwrap();
        let reserved = db
            .reserve_call(now(), Task::Extract, MODEL, costing(50))
            .unwrap();
        assert_eq!(spent_now(&db), Micros::from_cents(50));
        let used = Usage {
            input_tokens: 6_000,
            output_tokens: 1_500,
            ..Usage::default()
        };
        let cost = db.settle_call(reserved, &[(MODEL, used)]).unwrap();
        assert_eq!(cost, Micros(54_000));
        assert_eq!(spent_now(&db), Micros(54_000));
    }

    #[test]
    fn a_request_answered_by_another_model_is_priced_as_that_model() {
        let db = Database::open_in_memory().unwrap();
        let reserved = db
            .reserve_call(now(), Task::Extract, MODEL, costing(50))
            .unwrap();
        let used = Usage {
            input_tokens: 1_000_000,
            ..Usage::default()
        };
        // The first model declined after reading the request; both
        // are paid for.
        let cost = db
            .settle_call(reserved, &[(MODEL, used), ("claude-opus-4-8", used)])
            .unwrap();
        assert_eq!(cost, Micros::from_cents(900));
        let tokens: i64 = db
            .conn
            .query_row("SELECT input_tokens FROM model_usage", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tokens, 2_000_000);
        let model: String = db
            .conn
            .query_row("SELECT model FROM model_usage", [], |r| r.get(0))
            .unwrap();
        assert_eq!(model, "claude-opus-4-8");
    }

    #[test]
    fn a_lost_answer_still_counts_at_its_worst() {
        let db = Database::open_in_memory().unwrap();
        db.set_spending_ceiling(100).unwrap();
        // Reserved and never settled, as when the connection drops.
        db.reserve_call(now(), Task::Extract, MODEL, costing(70))
            .unwrap();
        assert_eq!(spent_now(&db), Micros::from_cents(70));
        assert!(
            db.reserve_call(now(), Task::Extract, MODEL, costing(70))
                .is_err()
        );
    }

    #[test]
    fn a_request_never_sent_costs_nothing() {
        let db = Database::open_in_memory().unwrap();
        let reserved = db
            .reserve_call(now(), Task::Extract, MODEL, costing(70))
            .unwrap();
        db.release_call(reserved).unwrap();
        let month = db.month_spending(now()).unwrap();
        assert_eq!((month.spent, month.requests), (Micros(0), 0));
    }

    #[test]
    fn a_settled_request_cannot_be_settled_or_released_again() {
        let db = Database::open_in_memory().unwrap();
        let reserved = db
            .reserve_call(now(), Task::Extract, MODEL, costing(70))
            .unwrap();
        let id = reserved.0;
        db.settle_call(reserved, &[(MODEL, costing(3))]).unwrap();
        assert!(matches!(
            db.settle_call(Reserved(id), &[(MODEL, costing(0))]),
            Err(Error::NotFound("request"))
        ));
        db.release_call(Reserved(id)).unwrap();
        assert_eq!(spent_now(&db), Micros::from_cents(3));
    }

    #[test]
    fn each_month_starts_from_nothing() {
        let db = Database::open_in_memory().unwrap();
        db.set_spending_ceiling(100).unwrap();
        let end_of_month = at("2026-12-31T23:59:59Z");
        db.reserve_call(end_of_month, Task::Extract, MODEL, costing(100))
            .unwrap();
        assert!(
            db.reserve_call(end_of_month, Task::Test, MODEL, costing(1))
                .is_err()
        );
        let next = at("2027-01-01T00:00:00Z");
        assert_eq!(db.month_spending(next).unwrap().spent, Micros(0));
        assert!(db.reserve_call(next, Task::Test, MODEL, costing(1)).is_ok());
        // The same month a year on is a different month.
        let year_on = at("2027-12-31T23:59:59Z");
        assert_eq!(db.month_spending(year_on).unwrap().spent, Micros(0));
    }

    #[test]
    fn an_unknown_model_is_reserved_at_the_dearest_price() {
        let db = Database::open_in_memory().unwrap();
        let most = Usage {
            output_tokens: 1_000_000,
            ..Usage::default()
        };
        // Fifty dollars, over the thirty-dollar ceiling.
        assert!(
            db.reserve_call(now(), Task::Extract, "new-model", most)
                .is_err()
        );
        assert!(db.reserve_call(now(), Task::Extract, MODEL, most).is_ok());
    }

    #[test]
    fn the_ceiling_is_kept_and_bounded() {
        let db = Database::open_in_memory().unwrap();
        db.set_spending_ceiling(500).unwrap();
        db.set_spending_ceiling(1250).unwrap();
        assert_eq!(db.spending_ceiling().unwrap(), Micros::from_cents(1250));
        assert!(matches!(
            db.set_spending_ceiling(MAX_CEILING_CENTS + 1),
            Err(Error::CeilingTooHigh)
        ));
        assert_eq!(db.spending_ceiling().unwrap(), Micros::from_cents(1250));
    }

    #[test]
    fn a_ceiling_the_app_did_not_write_is_refused_not_trusted() {
        let db = Database::open_in_memory().unwrap();
        for value in ["", "-1", "30.00", "999999999", "lots"] {
            db.conn
                .execute(
                    "INSERT INTO setting (name, value) VALUES (?1, ?2)
                     ON CONFLICT (name) DO UPDATE SET value = excluded.value",
                    params![CEILING, value],
                )
                .unwrap();
            assert!(db.spending_ceiling().is_err(), "{value:?}");
            assert!(
                db.reserve_call(now(), Task::Test, MODEL, costing(1))
                    .is_err()
            );
        }
    }

    #[test]
    fn the_model_is_one_the_app_offers_or_the_default() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.model().unwrap(), "claude-opus-5-6");
        db.set_model("claude-haiku-5-5").unwrap();
        assert_eq!(db.model().unwrap(), "claude-haiku-5-5");
        assert!(db.set_model("some-other-model").is_err());
        assert!(db.set_model("").is_err());
        assert_eq!(db.model().unwrap(), "claude-haiku-5-5");
        // A name written by something else is not used.
        db.conn
            .execute(
                "UPDATE setting SET value = 'evil\r\nmodel' WHERE name = 'model'",
                [],
            )
            .unwrap();
        assert_eq!(db.model().unwrap(), "claude-opus-5-6");
        // The ceiling is untouched by any of it.
        assert_eq!(db.spending_ceiling().unwrap(), Micros::from_cents(3000));
    }

    #[test]
    fn only_counts_are_stored() {
        let db = Database::open_in_memory().unwrap();
        let columns: Vec<String> = db
            .conn
            .prepare("SELECT name FROM pragma_table_info('model_usage')")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            columns,
            [
                "id",
                "at",
                "task",
                "model",
                "input_tokens",
                "output_tokens",
                "cache_read_tokens",
                "cache_write_tokens",
                "cost_micros",
                "settled"
            ]
        );
    }
}
