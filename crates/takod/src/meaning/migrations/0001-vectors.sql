CREATE TABLE vectors (
    chunk_id BLOB NOT NULL,
    model TEXT NOT NULL,
    vector BLOB NOT NULL,
    UNIQUE (chunk_id, model)
);
