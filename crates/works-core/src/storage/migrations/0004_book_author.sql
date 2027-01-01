-- Schema version 4: one more thing a person may have done, writing
-- the book that a piece by someone else is printed in. SQLite cannot
-- change a table's checks in place, so the table is made again with
-- the longer list and its rows are carried over as they are.
CREATE TABLE work_contributor_v4 (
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

INSERT INTO work_contributor_v4 (work_id, position, person_id, role)
    SELECT work_id, position, person_id, role FROM work_contributor;

DROP TABLE work_contributor;

ALTER TABLE work_contributor_v4 RENAME TO work_contributor;

CREATE INDEX work_contributor_person ON work_contributor (person_id);
