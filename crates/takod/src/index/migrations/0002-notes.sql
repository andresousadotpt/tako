CREATE TABLE notes (
    doc_id       INTEGER PRIMARY KEY REFERENCES docs(id) ON DELETE CASCADE,
    name         TEXT,
    session      TEXT,
    first_words  TEXT NOT NULL,
    error        TEXT,
    error_line   INTEGER,
    error_column INTEGER
);

CREATE TABLE note_areas (
    id      INTEGER PRIMARY KEY,
    doc_id  INTEGER NOT NULL REFERENCES notes(doc_id) ON DELETE CASCADE,
    kind    TEXT NOT NULL,
    name    TEXT NOT NULL,
    key     TEXT NOT NULL
);

CREATE INDEX note_areas_by_note ON note_areas (doc_id);

DELETE FROM files WHERE id IN (SELECT file_id FROM docs WHERE kind = 'note');
