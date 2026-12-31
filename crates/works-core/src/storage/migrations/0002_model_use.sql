-- Schema version 2: what photo intake needs beside the reading list.
-- None of it is part of the list, so none of it is in the data file.

-- One row for each request to the model that was answered, so the app
-- can total a month's spending before making another. Never a prompt, a
-- photo, or a reply: only counts.
CREATE TABLE model_usage (
    id                 INTEGER PRIMARY KEY,
    at                 TEXT NOT NULL CHECK (length(at) = 20),
    task               TEXT NOT NULL CHECK (task IN ('test', 'extract', 'compare')),
    -- The model that answered, as the reply names it.
    model              TEXT NOT NULL CHECK (length(model) BETWEEN 1 AND 100),
    input_tokens       INTEGER NOT NULL CHECK (input_tokens >= 0),
    output_tokens      INTEGER NOT NULL CHECK (output_tokens >= 0),
    cache_read_tokens  INTEGER NOT NULL CHECK (cache_read_tokens >= 0),
    cache_write_tokens INTEGER NOT NULL CHECK (cache_write_tokens >= 0),
    -- What the request cost at the prices known when it was made, in
    -- millionths of a US dollar. Kept, not recomputed, so a later change
    -- of prices does not rewrite what was spent.
    cost_micros        INTEGER NOT NULL CHECK (cost_micros >= 0)
) STRICT;

CREATE INDEX model_usage_at ON model_usage (at);

-- What the book catalog answered for a key such as 'isbn:9780000000002',
-- so the same book is not asked for twice. `record` is the app's own
-- reading of the answer as JSON, never the answer as received; NULL
-- means the catalog had nothing.
CREATE TABLE catalog_cache (
    key        TEXT PRIMARY KEY CHECK (length(key) BETWEEN 1 AND 200),
    fetched_at TEXT NOT NULL CHECK (length(fetched_at) = 20),
    record     TEXT CHECK (length(record) BETWEEN 2 AND 20000)
) STRICT, WITHOUT ROWID;

-- The owner's choices that are not part of the list, such as the
-- monthly spending ceiling. The names are fixed in the app.
CREATE TABLE setting (
    name  TEXT PRIMARY KEY CHECK (length(name) BETWEEN 1 AND 50),
    value TEXT NOT NULL CHECK (length(value) <= 200)
) STRICT, WITHOUT ROWID;
