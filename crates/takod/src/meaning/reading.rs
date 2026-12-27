use std::collections::HashSet;
use std::fs;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use crate::index::{self, Chunk, ChunkId, MAX_CODE_FILE_BYTES};
use crate::meaning::vectors::MODEL;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub done: u64,
    pub total: u64,
}

pub fn open(index_database: &Path, vectors: &Path) -> rusqlite::Result<Connection> {
    let db = index::open_reader(index_database)?;
    db.execute("ATTACH DATABASE ?1 AS meaning", [vectors.to_string_lossy()])?;
    Ok(db)
}

pub fn counts(db: &Connection, root: &Path) -> rusqlite::Result<Counts> {
    db.query_row(
        "SELECT count(v.chunk_id), count(*)
         FROM roots r
         JOIN files f ON f.root_id = r.id
         JOIN chunks c ON c.file_id = f.id
         LEFT JOIN meaning.vectors v ON v.chunk_id = c.id AND v.model = ?2
         WHERE r.path = ?1",
        params![root.to_string_lossy(), MODEL],
        |row| {
            Ok(Counts {
                done: row.get::<_, u32>(0)?.into(),
                total: row.get::<_, u32>(1)?.into(),
            })
        },
    )
}

pub fn unread_files(db: &Connection, root: &Path) -> rusqlite::Result<Vec<String>> {
    let mut statement = db.prepare(
        "SELECT DISTINCT f.path
         FROM roots r
         JOIN files f ON f.root_id = r.id
         JOIN chunks c ON c.file_id = f.id
         LEFT JOIN meaning.vectors v ON v.chunk_id = c.id AND v.model = ?2
         WHERE r.path = ?1 AND v.chunk_id IS NULL
         ORDER BY f.path",
    )?;
    statement
        .query_map(params![root.to_string_lossy(), MODEL], |row| row.get(0))?
        .collect()
}

pub fn unread_chunks(db: &Connection, root: &Path, file: &str) -> rusqlite::Result<Vec<Chunk>> {
    let path = root.join(file);
    let is_small = fs::metadata(&path).is_ok_and(|found| found.len() <= MAX_CODE_FILE_BYTES);
    let Some(bytes) = is_small.then(|| fs::read(&path).ok()).flatten() else {
        return Ok(Vec::new());
    };
    let text = String::from_utf8_lossy(&bytes);
    let unread = unread_ids(db, root, file)?;
    let repo = repo_key(db, root)?;
    let mut chunks = index::cut(&repo, file, &text);
    chunks.retain(|chunk| unread.contains(&chunk.id));
    Ok(chunks)
}

fn unread_ids(db: &Connection, root: &Path, file: &str) -> rusqlite::Result<HashSet<ChunkId>> {
    let mut statement = db.prepare_cached(
        "SELECT c.id
         FROM roots r
         JOIN files f ON f.root_id = r.id
         JOIN chunks c ON c.file_id = f.id
         LEFT JOIN meaning.vectors v ON v.chunk_id = c.id AND v.model = ?3
         WHERE r.path = ?1 AND f.path = ?2 AND v.chunk_id IS NULL",
    )?;
    statement
        .query_map(params![root.to_string_lossy(), file, MODEL], |row| {
            row.get(0)
        })?
        .collect()
}

fn repo_key(db: &Connection, root: &Path) -> rusqlite::Result<String> {
    let repo: Option<String> = db
        .query_row(
            "SELECT repo_id FROM roots WHERE path = ?1",
            [root.to_string_lossy()],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    Ok(index::repo_key(repo.as_deref(), root))
}
