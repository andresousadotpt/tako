CREATE TABLE repos (
    id        TEXT PRIMARY KEY,
    remote    TEXT
);

CREATE TABLE folders (
    path      TEXT PRIMARY KEY,
    repo_id   TEXT NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
    seen_at   INTEGER NOT NULL
);

CREATE TABLE roots (
    id        INTEGER PRIMARY KEY,
    path      TEXT NOT NULL UNIQUE,
    kind      TEXT NOT NULL,
    repo_id   TEXT REFERENCES repos(id),
    state     TEXT NOT NULL,
    error     TEXT
);

CREATE TABLE files (
    id        INTEGER PRIMARY KEY,
    root_id   INTEGER NOT NULL REFERENCES roots(id) ON DELETE CASCADE,
    path      TEXT NOT NULL,
    size      INTEGER NOT NULL,
    mtime_ns  INTEGER NOT NULL,
    hash      BLOB NOT NULL,
    UNIQUE (root_id, path)
);

CREATE TABLE docs (
    id        INTEGER PRIMARY KEY,
    file_id   INTEGER NOT NULL UNIQUE REFERENCES files(id) ON DELETE CASCADE,
    kind      TEXT NOT NULL,
    bot       TEXT,
    repo_id   TEXT,
    author    TEXT,
    created   TEXT,
    title     TEXT NOT NULL,
    body      TEXT NOT NULL
);

CREATE VIRTUAL TABLE docs_fts USING fts5(
    title, body,
    content = 'docs', content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '2 3'
);

CREATE TRIGGER docs_after_insert AFTER INSERT ON docs BEGIN
    INSERT INTO docs_fts (rowid, title, body) VALUES (new.id, new.title, new.body);
END;

CREATE TRIGGER docs_after_delete AFTER DELETE ON docs BEGIN
    INSERT INTO docs_fts (docs_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
END;

CREATE TRIGGER docs_after_update AFTER UPDATE ON docs BEGIN
    INSERT INTO docs_fts (docs_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
    INSERT INTO docs_fts (rowid, title, body) VALUES (new.id, new.title, new.body);
END;

CREATE TABLE chunks (
    id         BLOB PRIMARY KEY,
    file_id    INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    start_line INTEGER NOT NULL,
    end_line   INTEGER NOT NULL,
    symbol     TEXT,
    lang       TEXT
);

CREATE INDEX chunks_by_file ON chunks (file_id);
