CREATE TABLE files (
    name TEXT PRIMARY KEY,
    bytes INTEGER NOT NULL
) STRICT;

CREATE TABLE turns (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    session TEXT NOT NULL,
    arm TEXT NOT NULL,
    agent TEXT NOT NULL,
    bot TEXT,
    tokens INTEGER,
    used INTEGER,
    size INTEGER
) STRICT;

CREATE INDEX turns_by_time ON turns (at);
