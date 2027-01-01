-- Schema version 5: a work may carry a short description of what it
-- is and what it is about, kept apart from the owner's own notes.
-- Adding a column changes no existing row.
ALTER TABLE work ADD COLUMN description TEXT CHECK (description <> '');
