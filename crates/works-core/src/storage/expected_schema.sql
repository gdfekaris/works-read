CREATE INDEX legacy_entry_reading ON legacy_entry (reading_id);

CREATE INDEX person_sort_key ON person (sort_key);

CREATE INDEX reading_work ON reading (work_id);

CREATE INDEX reading_year ON reading (year_read);

CREATE INDEX work_category_category ON work_category (category_id);

CREATE INDEX work_contributor_person ON work_contributor (person_id);

CREATE INDEX work_isbn13 ON work (isbn13);

CREATE TABLE catalog_cache (
    key        TEXT PRIMARY KEY CHECK (length(key) BETWEEN 1 AND 200),
    fetched_at TEXT NOT NULL CHECK (length(fetched_at) = 20),
    record     TEXT CHECK (length(record) BETWEEN 2 AND 20000)
) STRICT, WITHOUT ROWID;

CREATE TABLE category (
    id   INTEGER PRIMARY KEY,
    uuid TEXT NOT NULL UNIQUE CHECK (length(uuid) = 36),
    name TEXT NOT NULL UNIQUE COLLATE NOCASE CHECK (name <> '')
) STRICT;

CREATE TABLE legacy_entry (
    id            INTEGER PRIMARY KEY,
    uuid          TEXT NOT NULL UNIQUE CHECK (length(uuid) = 36),
    -- The file's name, without its folder, and a hash of its contents.
    source_file   TEXT NOT NULL CHECK (source_file <> ''),
    source_hash   TEXT NOT NULL CHECK (source_hash <> ''),
    -- Order in the document.
    position      INTEGER NOT NULL CHECK (position >= 0),
    -- The year the document files the entry under, if it could be told.
    year_read     INTEGER CHECK (year_read BETWEEN 1 AND 9999),
    original_text TEXT NOT NULL,
    -- The italic stretches of original_text: a JSON list of
    -- [start, end] pairs, counted in characters.
    italic_runs   TEXT NOT NULL,
    status        TEXT NOT NULL CHECK (status IN ('parsed', 'needs_review', 'skipped')),
    skip_reason   TEXT CHECK (skip_reason <> ''),
    reading_id    INTEGER REFERENCES reading (id) ON DELETE SET NULL,
    UNIQUE (source_hash, position)
) STRICT;

CREATE TABLE "model_usage" (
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

CREATE TABLE person (
    id           INTEGER PRIMARY KEY,
    uuid         TEXT NOT NULL UNIQUE CHECK (length(uuid) = 36),
    family_name  TEXT CHECK (family_name <> ''),
    given_names  TEXT CHECK (given_names <> ''),
    suffix       TEXT CHECK (suffix <> ''),
    -- An organisation or a single name, printed as it stands.
    literal_name TEXT CHECK (literal_name <> ''),
    -- What the person sorts by: lower case, family name first.
    sort_key     TEXT NOT NULL,
    -- Either a literal name or a family name, never both or neither.
    CHECK ((literal_name IS NULL) <> (family_name IS NULL)),
    CHECK (literal_name IS NULL OR (given_names IS NULL AND suffix IS NULL))
) STRICT;

CREATE TABLE reading (
    id               INTEGER PRIMARY KEY,
    uuid             TEXT NOT NULL UNIQUE CHECK (length(uuid) = 36),
    work_id          INTEGER NOT NULL REFERENCES work (id) ON DELETE CASCADE,
    year_read        INTEGER NOT NULL CHECK (year_read BETWEEN 1 AND 9999),
    -- The day it was finished, when known; always within year_read.
    finished_on      TEXT CHECK (
        finished_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'
        AND CAST(substr(finished_on, 1, 4) AS INTEGER) = year_read),
    -- Order within the year for readings with no date.
    position_in_year INTEGER CHECK (position_in_year >= 0),
    rating           INTEGER CHECK (rating BETWEEN 1 AND 5),
    notes            TEXT CHECK (notes <> ''),
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    deleted_at       TEXT
) STRICT;

CREATE TABLE setting (
    name  TEXT PRIMARY KEY CHECK (length(name) BETWEEN 1 AND 50),
    value TEXT NOT NULL CHECK (length(value) <= 200)
) STRICT, WITHOUT ROWID;

CREATE TABLE work (
    id                        INTEGER PRIMARY KEY,
    uuid                      TEXT NOT NULL UNIQUE CHECK (length(uuid) = 36),
    work_type                 TEXT NOT NULL DEFAULT 'book' CHECK (work_type IN (
        'book', 'article', 'essay', 'story', 'poem', 'film', 'performance',
        'television', 'recording', 'web', 'other')),
    title                     TEXT NOT NULL CHECK (title <> ''),
    subtitle                  TEXT CHECK (subtitle <> ''),
    -- The journal, anthology, or site the work appeared in.
    container_title           TEXT CHECK (container_title <> ''),
    container_number          TEXT CHECK (container_number <> ''),
    -- Pages, or the venue of a performance.
    location                  TEXT CHECK (location <> ''),
    -- When it was published, as exactly as is known: YYYY, YYYY-MM,
    -- or YYYY-MM-DD.
    publication_date          TEXT CHECK (
        publication_date GLOB '[0-9][0-9][0-9][0-9]'
        OR publication_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]'
        OR publication_date GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- The day a web page was read.
    accessed_on               TEXT CHECK (
        accessed_on GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    -- The publisher as printed, and the shortened form a citation shows.
    publisher                 TEXT CHECK (publisher <> ''),
    publisher_short           TEXT CHECK (publisher_short <> ''),
    publication_city          TEXT CHECK (publication_city <> ''),
    -- When it first appeared, for a later publication of it: a year,
    -- or years such as '1964-66' or '1943, 1963'.
    original_publication      TEXT CHECK (
        original_publication GLOB '[0-9][0-9][0-9][0-9]*'),
    edition_statement         TEXT CHECK (edition_statement <> ''),
    volume                    TEXT CHECK (volume <> ''),
    series                    TEXT CHECK (series <> ''),
    format                    TEXT NOT NULL DEFAULT 'print' CHECK (format IN (
        'print', 'ebook', 'audiobook')),
    -- The medium a citation names, when it is not the usual one for
    -- the format.
    medium                    TEXT CHECK (medium <> ''),
    isbn13                    TEXT CHECK (
        length(isbn13) = 13 AND isbn13 NOT GLOB '*[^0-9]*'),
    language                  TEXT CHECK (language <> ''),
    page_count                INTEGER CHECK (page_count > 0),
    notes                     TEXT CHECK (notes <> ''),
    -- A citation typed by hand, for a work the formatter cannot express.
    citation_override         TEXT CHECK (citation_override <> ''),
    needs_review              INTEGER NOT NULL DEFAULT 0 CHECK (needs_review IN (0, 1)),
    created_at                TEXT NOT NULL,
    updated_at                TEXT NOT NULL,
    -- Set while the work is in the trash.
    deleted_at                TEXT
, description TEXT CHECK (description <> '')) STRICT;

CREATE TABLE work_attribute (
    work_id   INTEGER NOT NULL REFERENCES work (id) ON DELETE CASCADE,
    key       TEXT NOT NULL CHECK (key <> ''),
    value     TEXT NOT NULL CHECK (value <> ''),
    source    TEXT NOT NULL CHECK (source IN ('owner', 'catalog', 'model')),
    -- Whether the owner has confirmed a fact that came from elsewhere.
    confirmed INTEGER NOT NULL DEFAULT 0 CHECK (confirmed IN (0, 1)),
    PRIMARY KEY (work_id, key, value)
) STRICT;

CREATE TABLE work_category (
    work_id     INTEGER NOT NULL REFERENCES work (id) ON DELETE CASCADE,
    category_id INTEGER NOT NULL REFERENCES category (id) ON DELETE CASCADE,
    PRIMARY KEY (work_id, category_id)
) STRICT;

CREATE TABLE "work_contributor" (
    work_id   INTEGER NOT NULL REFERENCES work (id) ON DELETE CASCADE,
    position  INTEGER NOT NULL CHECK (position >= 0),
    person_id INTEGER NOT NULL REFERENCES person (id),
    role      TEXT NOT NULL CHECK (role IN (
        'author', 'book_author', 'editor', 'translator', 'illustrator',
        'narrator', 'introduction', 'foreword', 'afterword', 'director',
        'performer', 'writer', 'artist', 'penciller', 'inker', 'colorist',
        'letterer')),
    PRIMARY KEY (work_id, position),
    UNIQUE (work_id, person_id, role)
) STRICT;

