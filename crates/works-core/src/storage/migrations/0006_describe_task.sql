-- Schema version 6: one more thing a request to the model may be for,
-- writing a description and categories for a work. SQLite cannot
-- change a table's checks in place, so the table is made again with
-- the longer list and its rows are carried over as they are.
CREATE TABLE model_usage_v6 (
    id                 INTEGER PRIMARY KEY,
    at                 TEXT NOT NULL CHECK (length(at) = 20),
    task               TEXT NOT NULL CHECK (task IN ('test', 'extract', 'compare', 'describe')),
    -- The model asked for, then the model that answered, as the reply
    -- names it.
    model              TEXT NOT NULL CHECK (length(model) BETWEEN 1 AND 100),
    input_tokens       INTEGER NOT NULL CHECK (input_tokens >= 0),
    output_tokens      INTEGER NOT NULL CHECK (output_tokens >= 0),
    cache_read_tokens  INTEGER NOT NULL CHECK (cache_read_tokens >= 0),
    cache_write_tokens INTEGER NOT NULL CHECK (cache_write_tokens >= 0),
    -- The cost at the prices known when the request was made, in
    -- millionths of a US dollar. Kept, not recomputed, so a later change
    -- of prices does not rewrite what was spent.
    cost_micros        INTEGER NOT NULL CHECK (cost_micros >= 0),
    settled            INTEGER NOT NULL CHECK (settled IN (0, 1))
) STRICT;

INSERT INTO model_usage_v6
    SELECT id, at, task, model, input_tokens, output_tokens,
           cache_read_tokens, cache_write_tokens, cost_micros, settled
    FROM model_usage;

DROP TABLE model_usage;

ALTER TABLE model_usage_v6 RENAME TO model_usage;
