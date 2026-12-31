use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use tako_protocol::index::RootKind;

use crate::index::cache::{CacheFolder, create_private_folder};
use crate::index::chunks::{Chunk, ChunkId, chunk_id_text};
use crate::index::code::{ChunkPlace, CodeIndex, CodeWriter};
use crate::index::database::{self, OpenError};
use crate::index::docs::Doc;
use crate::index::notes;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    pub id: i64,
    pub path: PathBuf,
    pub kind: RootKind,
    pub repo: Option<String>,
}

impl Root {
    pub fn repo_key(&self) -> String {
        repo_key(self.repo.as_deref(), &self.path)
    }
}

pub fn repo_key(repo: Option<&str>, folder: &Path) -> String {
    match repo {
        Some(repo) => repo.to_string(),
        None => folder.to_string_lossy().into_owned(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    pub size: i64,
    pub mtime_ns: i64,
}

pub struct KnownFile {
    pub id: i64,
    pub stamp: FileStamp,
    pub hash: Vec<u8>,
}

pub struct Store {
    pub cache: CacheFolder,
    db: Connection,
    code: CodeIndex,
    code_writer: Option<CodeWriter>,
    notes_changed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Committed {
    pub code_changed: bool,
    pub notes_changed: bool,
}

#[derive(Debug)]
pub enum StoreError {
    Open(OpenError),
    Sqlite(rusqlite::Error),
    Code(tantivy::TantivyError),
    Io(std::io::Error),
}

impl StoreError {
    fn is_a_full_disk(&self) -> bool {
        match self {
            StoreError::Sqlite(error) => {
                error.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull)
            }
            StoreError::Code(tantivy::TantivyError::IoError(error)) => {
                error.kind() == ErrorKind::StorageFull
            }
            StoreError::Io(error) => error.kind() == ErrorKind::StorageFull,
            StoreError::Open(_) | StoreError::Code(_) => false,
        }
    }
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_a_full_disk() {
            return formatter.write_str("No space left on the disk.");
        }
        match self {
            StoreError::Open(error) => write!(formatter, "can't open the index: {error}"),
            StoreError::Sqlite(error) => write!(formatter, "SQLite: {error}"),
            StoreError::Code(error) => write!(formatter, "tantivy: {error}"),
            StoreError::Io(error) => write!(formatter, "{error}"),
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> StoreError {
        StoreError::Sqlite(error)
    }
}

impl From<tantivy::TantivyError> for StoreError {
    fn from(error: tantivy::TantivyError) -> StoreError {
        StoreError::Code(error)
    }
}

impl From<std::io::Error> for StoreError {
    fn from(error: std::io::Error) -> StoreError {
        StoreError::Io(error)
    }
}

pub type StoreResult<T> = Result<T, StoreError>;

impl Store {
    pub fn open(cache: CacheFolder) -> StoreResult<Store> {
        create_private_folder(&cache.code())?;
        let db = database::open_writer(&cache.database(), &database::migrations())
            .map_err(StoreError::Open)?;
        let code = CodeIndex::open_or_create(&cache.code())?;
        db.execute_batch("BEGIN")?;
        Ok(Store {
            cache,
            db,
            code,
            code_writer: None,
            notes_changed: false,
        })
    }

    pub fn code_index(&self) -> &CodeIndex {
        &self.code
    }

    pub fn commit(&mut self) -> StoreResult<Committed> {
        let code_changed = match &mut self.code_writer {
            Some(writer) => {
                writer.commit()?;
                true
            }
            None => false,
        };
        self.db.execute_batch("COMMIT; BEGIN")?;
        Ok(Committed {
            code_changed,
            notes_changed: std::mem::take(&mut self.notes_changed),
        })
    }

    pub fn close_code_writer(&mut self) -> StoreResult<()> {
        if let Some(writer) = self.code_writer.take() {
            writer.close()?;
        }
        Ok(())
    }

    pub fn close(mut self) -> StoreResult<()> {
        self.commit()?;
        self.close_code_writer()?;
        self.db.execute_batch("COMMIT")?;
        self.db
            .close()
            .map_err(|(_, error)| StoreError::Sqlite(error))
    }

    fn code_writer(&mut self) -> StoreResult<&CodeWriter> {
        if self.code_writer.is_none() {
            self.code_writer = Some(self.code.writer()?);
        }
        Ok(self.code_writer.as_ref().expect("the code writer is open"))
    }

    pub fn roots(&self) -> StoreResult<Vec<Root>> {
        let mut statement = self
            .db
            .prepare("SELECT id, path, kind, repo_id FROM roots ORDER BY id")?;
        let roots = statement
            .query_map([], |row| {
                Ok(Root {
                    id: row.get(0)?,
                    path: PathBuf::from(row.get::<_, String>(1)?),
                    kind: root_kind(&row.get::<_, String>(2)?),
                    repo: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(roots)
    }

    pub fn add_root(&self, path: &Path, kind: RootKind, repo: Option<&str>) -> StoreResult<Root> {
        if let Some(repo) = repo {
            self.add_repo(repo)?;
        }
        self.db.execute(
            "INSERT INTO roots (path, kind, repo_id, state) VALUES (?1, ?2, ?3, 'indexing')
             ON CONFLICT (path) DO UPDATE SET kind = excluded.kind, repo_id = excluded.repo_id",
            params![path_text(path), root_kind_name(kind), repo],
        )?;
        let id = self.db.query_row(
            "SELECT id FROM roots WHERE path = ?1",
            [path_text(path)],
            |row| row.get(0),
        )?;
        Ok(Root {
            id,
            path: path.to_path_buf(),
            kind,
            repo: repo.map(str::to_string),
        })
    }

    pub fn set_root_state(&self, root: &Root, state: &str, error: Option<&str>) -> StoreResult<()> {
        self.db.execute(
            "UPDATE roots SET state = ?1, error = ?2 WHERE id = ?3",
            params![state, error, root.id],
        )?;
        Ok(())
    }

    pub fn remove_root(&mut self, root: &Root) -> StoreResult<()> {
        let chunk_ids = self.chunk_ids_where("f.root_id = ?1", params![root.id])?;
        self.delete_code_chunks(&chunk_ids)?;
        self.db
            .execute("DELETE FROM roots WHERE id = ?1", [root.id])?;
        Ok(())
    }

    pub fn add_repo(&self, repo: &str) -> StoreResult<()> {
        self.db
            .execute("INSERT OR IGNORE INTO repos (id) VALUES (?1)", [repo])?;
        Ok(())
    }

    pub fn known_file(&self, root: &Root, relative: &str) -> StoreResult<Option<KnownFile>> {
        let known = self
            .db
            .query_row(
                "SELECT id, size, mtime_ns, hash FROM files WHERE root_id = ?1 AND path = ?2",
                params![root.id, relative],
                |row| {
                    Ok(KnownFile {
                        id: row.get(0)?,
                        stamp: FileStamp {
                            size: row.get(1)?,
                            mtime_ns: row.get(2)?,
                        },
                        hash: row.get(3)?,
                    })
                },
            )
            .optional()?;
        Ok(known)
    }

    pub fn file_paths(&self, root: &Root) -> StoreResult<HashSet<String>> {
        let mut statement = self
            .db
            .prepare("SELECT path FROM files WHERE root_id = ?1")?;
        let paths = statement
            .query_map([root.id], |row| row.get(0))?
            .collect::<Result<HashSet<String>, _>>()?;
        Ok(paths)
    }

    pub fn update_stamp(&self, file_id: i64, stamp: FileStamp) -> StoreResult<()> {
        self.db.execute(
            "UPDATE files SET size = ?1, mtime_ns = ?2 WHERE id = ?3",
            params![stamp.size, stamp.mtime_ns, file_id],
        )?;
        Ok(())
    }

    pub fn note_changed(&mut self) {
        self.notes_changed = true;
    }

    pub fn save_file(
        &self,
        root: &Root,
        relative: &str,
        stamp: FileStamp,
        hash: &[u8],
    ) -> StoreResult<i64> {
        let id = self.db.query_row(
            "INSERT INTO files (root_id, path, size, mtime_ns, hash) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (root_id, path) DO UPDATE
             SET size = excluded.size, mtime_ns = excluded.mtime_ns, hash = excluded.hash
             RETURNING id",
            params![root.id, relative, stamp.size, stamp.mtime_ns, hash],
            |row| row.get(0),
        )?;
        Ok(id)
    }

    pub fn save_doc(&mut self, file_id: i64, doc: &Doc) -> StoreResult<()> {
        let doc_id = self.db.query_row(
            "INSERT INTO docs (file_id, kind, bot, repo_id, author, created, title, body)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (file_id) DO UPDATE
             SET kind = excluded.kind, bot = excluded.bot, repo_id = excluded.repo_id,
                 author = excluded.author, created = excluded.created,
                 title = excluded.title, body = excluded.body
             RETURNING id",
            params![
                file_id,
                doc.place.kind.as_str(),
                doc.place.bot,
                doc.place.repo,
                doc.author,
                doc.created,
                doc.title,
                doc.body
            ],
            |row| row.get(0),
        )?;
        if let Some(note) = &doc.note {
            notes::save(&self.db, doc_id, note)?;
            self.note_changed();
        }
        Ok(())
    }

    pub fn save_chunks(
        &mut self,
        file_id: i64,
        place: &ChunkPlace,
        chunks: &[Chunk],
    ) -> StoreResult<()> {
        let old = self.chunk_ids_where("c.file_id = ?1", params![file_id])?;
        let new_ids: HashSet<ChunkId> = chunks.iter().map(|chunk| chunk.id).collect();
        for chunk in chunks {
            if old.contains(&chunk.id) {
                self.move_chunk(chunk)?;
            } else {
                self.add_chunk(file_id, place, chunk)?;
            }
        }
        let gone: Vec<ChunkId> = old.difference(&new_ids).copied().collect();
        self.delete_chunks(&gone)
    }

    fn move_chunk(&self, chunk: &Chunk) -> StoreResult<()> {
        self.db.execute(
            "UPDATE chunks SET start_line = ?1, end_line = ?2 WHERE id = ?3",
            params![chunk.start_line, chunk.end_line, chunk.id.as_slice()],
        )?;
        Ok(())
    }

    fn add_chunk(&mut self, file_id: i64, place: &ChunkPlace, chunk: &Chunk) -> StoreResult<()> {
        let added = self.db.execute(
            "INSERT OR IGNORE INTO chunks (id, file_id, start_line, end_line, symbol, lang)
             VALUES (?1, ?2, ?3, ?4, NULL, ?5)",
            params![
                chunk.id.as_slice(),
                file_id,
                chunk.start_line,
                chunk.end_line,
                place.lang
            ],
        )?;
        if added > 0 {
            self.code_writer()?.add(place, chunk)?;
        }
        Ok(())
    }

    fn delete_chunks(&mut self, chunk_ids: &[ChunkId]) -> StoreResult<()> {
        for chunk_id in chunk_ids {
            self.db
                .execute("DELETE FROM chunks WHERE id = ?1", [chunk_id.as_slice()])?;
        }
        self.delete_code_chunks(chunk_ids)
    }

    fn delete_code_chunks<'a>(
        &mut self,
        chunk_ids: impl IntoIterator<Item = &'a ChunkId>,
    ) -> StoreResult<()> {
        let mut chunk_ids = chunk_ids.into_iter().peekable();
        if chunk_ids.peek().is_none() {
            return Ok(());
        }
        let writer = self.code_writer()?;
        for chunk_id in chunk_ids {
            writer.delete(&chunk_id_text(chunk_id));
        }
        Ok(())
    }

    pub fn remove_files(&mut self, root: &Root, relative: &str) -> StoreResult<()> {
        let under = format!("{relative}/");
        let chunk_ids = self.chunk_ids_where(
            "f.root_id = ?1 AND (f.path = ?2 OR substr(f.path, 1, length(?3)) = ?3)",
            params![root.id, relative, under],
        )?;
        self.delete_code_chunks(&chunk_ids)?;
        if root.kind == RootKind::Tako && self.has_a_note_in(root, relative, &under)? {
            self.note_changed();
        }
        self.db.execute(
            "DELETE FROM files WHERE root_id = ?1 AND (path = ?2 OR substr(path, 1, length(?3)) = ?3)",
            params![root.id, relative, under],
        )?;
        Ok(())
    }

    fn has_a_note_in(&self, root: &Root, relative: &str, under: &str) -> StoreResult<bool> {
        let has_one = self.db.query_row(
            "SELECT EXISTS (
                 SELECT 1 FROM notes n
                 JOIN docs d ON d.id = n.doc_id
                 JOIN files f ON f.id = d.file_id
                 WHERE f.root_id = ?1 AND (f.path = ?2 OR substr(f.path, 1, length(?3)) = ?3)
             )",
            params![root.id, relative, under],
            |row| row.get(0),
        )?;
        Ok(has_one)
    }

    fn chunk_ids_where(
        &self,
        condition: &str,
        values: impl rusqlite::Params,
    ) -> StoreResult<HashSet<ChunkId>> {
        let sql =
            format!("SELECT c.id FROM chunks c JOIN files f ON f.id = c.file_id WHERE {condition}");
        let mut statement = self.db.prepare(&sql)?;
        let ids = statement
            .query_map(values, |row| row.get::<_, [u8; 32]>(0))?
            .collect::<Result<HashSet<_>, _>>()?;
        Ok(ids)
    }

    pub fn folder_repo(&self, folder: &Path) -> StoreResult<Option<String>> {
        let repo = self
            .db
            .query_row(
                "SELECT repo_id FROM folders WHERE path = ?1",
                [path_text(folder)],
                |row| row.get(0),
            )
            .optional()?;
        Ok(repo)
    }

    pub fn save_folder(&self, folder: &Path, repo: &str) -> StoreResult<()> {
        self.add_repo(repo)?;
        self.db.execute(
            "INSERT INTO folders (path, repo_id, seen_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (path) DO UPDATE SET repo_id = excluded.repo_id, seen_at = excluded.seen_at",
            params![path_text(folder), repo, unix_seconds()],
        )?;
        Ok(())
    }

    pub fn copy_folders_from(&self, other: &Path) -> StoreResult<()> {
        self.db.execute_batch("COMMIT")?;
        self.db
            .execute("ATTACH DATABASE ?1 AS other", [path_text(other)])?;
        let copied = self.db.execute_batch(
            "BEGIN;
             INSERT OR IGNORE INTO main.repos SELECT * FROM other.repos;
             INSERT OR IGNORE INTO main.folders SELECT * FROM other.folders;
             COMMIT;",
        );
        self.db.execute_batch("DETACH DATABASE other; BEGIN")?;
        copied.map_err(StoreError::Sqlite)
    }
}

#[cfg(test)]
impl Store {
    pub fn chunk_lines(&self) -> Vec<(ChunkId, u32, u32)> {
        let mut statement = self
            .db
            .prepare("SELECT id, start_line, end_line FROM chunks ORDER BY start_line")
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }
}

fn root_kind(name: &str) -> RootKind {
    if name == "library" {
        RootKind::Library
    } else {
        RootKind::Tako
    }
}

fn root_kind_name(kind: RootKind) -> &'static str {
    match kind {
        RootKind::Tako => "tako",
        RootKind::Library => "library",
    }
}

pub fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}
